//! SQLite storage engine for `screentime`: WAL setup, migrations, batched writes,
//! idempotent local-time rollups, 30-day minute pruning, and period queries.

pub mod migrations;
mod owner;
pub mod queries;
pub use owner::{default_db_path, lock_tracker};
mod reader;
pub use reader::Reader;

use std::collections::HashMap;
use std::path::Path;

use chrono::{DateTime, TimeDelta, TimeZone, Utc};
use rusqlite::{Connection, Transaction};
use screentime_core::{display_name_from_path, AppId, CoreError, MinuteBucket, Period, WeekStart};
use thiserror::Error;
use tracing::debug;

pub use queries::{AppUsageSummary, QueryGranularity};

/// Erase usage and app metadata from an existing current-schema tracker only.
/// The caller supplies explicit user confirmation. Never migrate, unlink or
/// replace the file, and never compete with a running tracker.
pub fn clear_history(path: &Path) -> Result<(), StorageError> {
    let path = path.canonicalize()?;
    let _guard = lock_tracker(&path)?;
    Reader::open(&path)?;
    let mut db = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version = tx.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))?;
    if !(4..=5).contains(&version) {
        return Err(StorageError::Schema(version));
    }
    if version == 5 {
        tx.execute("DELETE FROM rollup_origin", [])?;
    }
    tx.execute_batch(
        "DELETE FROM pending_rollup;
                      DELETE FROM usage_minute;
                      DELETE FROM usage_hour;
                      DELETE FROM usage_day;
                      DELETE FROM apps;",
    )?;
    tx.commit()?;
    Ok(())
}

/// Default retention window for raw 1-minute rows before pruning.
pub const DEFAULT_MINUTE_RETENTION_DAYS: i64 = 30;

/// Checks a positive retention period and returns its UTC cutoff before local day alignment.
pub fn retention_cutoff(now_utc: DateTime<Utc>, days: i64) -> Result<DateTime<Utc>, StorageError> {
    TimeDelta::try_days(days)
        .filter(|_| days > 0)
        .and_then(|duration| now_utc.checked_sub_signed(duration))
        .ok_or(StorageError::InvalidRetention(days))
}

/// Errors returned by [`Storage`] operations.
#[derive(Debug, Error)]
pub enum StorageError {
    /// An existing tracker owns the database.
    #[error("already tracking {}",.0.display())]
    Busy(std::path::PathBuf),
    /// The requested range splits a stored interval or has reversed edges.
    #[error("range must contain whole available intervals")]
    PartialInterval,
    /// A writer must migrate the database before it can be read.
    #[error("unsupported screentime schema version {0}")]
    Schema(i64),
    /// Retention must yield a representable date in the past.
    #[error("retention days must be positive and yield a valid cutoff date (got {0})")]
    InvalidRetention(i64),

    /// SQLite driver or query failure.
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Schema migration failure.
    #[error("database migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),

    /// Calendar/timezone resolution failure during rollup or period query.
    #[error("period calculation error: {0}")]
    Core(#[from] CoreError),

    /// Filesystem error (e.g., creating parent directory for database file).
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Default, Clone, Copy)]
struct MetricAccum {
    span_s: i64,
    focused_s: i64,
    visible_s: i64,
    hidden_s: i64,
    background_s: i64,
    cpu_sum: f64,
    cpu_n: i64,
    gpu_sum: f64,
    gpu_n: i64,
    mem_sum: i64,
    mem_n: i64,
    energy_est_mwh: f64,
}

impl MetricAccum {
    fn add_row(&mut self, row: &MetricAccum) {
        self.focused_s += row.focused_s;
        self.visible_s += row.visible_s;
        self.hidden_s += row.hidden_s;
        self.background_s += row.background_s;
        self.cpu_sum += row.cpu_sum;
        self.cpu_n += row.cpu_n;
        self.gpu_sum += row.gpu_sum;
        self.gpu_n += row.gpu_n;
        self.mem_sum = self.mem_sum.saturating_add(row.mem_sum);
        self.mem_n += row.mem_n;
        self.energy_est_mwh += row.energy_est_mwh;
    }
}

/// SQLite-backed persistence store with an in-memory `AppId -> row_id` cache.
pub struct Storage {
    conn: Connection,
    app_row_cache: HashMap<AppId, i64>,
}

impl Storage {
    /// Pin the first known local writer zone. Keep raw minutes pending when
    /// local calendar boundaries are no longer comparable to existing rollups.
    pub fn local_rollups_allowed(&self) -> Result<bool, StorageError> {
        let Ok(zone) = iana_time_zone::get_timezone() else {
            tracing::warn!("Time zone unknown. Deferring rollups and pruning.");
            return Ok(false);
        };
        self.conn.execute(
            "INSERT OR IGNORE INTO rollup_origin(id,zone) VALUES(1,?1)",
            [&zone],
        )?;
        let matches: bool = self.conn.query_row(
            "SELECT zone=?1 FROM rollup_origin WHERE id=1",
            [zone],
            |r| r.get(0),
        )?;
        if !matches {
            tracing::warn!("Time zone changed. Deferring rollups and pruning.");
        }
        Ok(matches)
    }

    /// Run local tracker maintenance only in the original calendar zone.
    pub fn prune_local(&mut self, now: DateTime<Utc>, days: i64) -> Result<usize, StorageError> {
        retention_cutoff(now, days)?;
        if !self.local_rollups_allowed()? {
            return Ok(0);
        }
        self.prune_old_minutes(&chrono::Local, now, days)
    }

    /// Oldest eligible icon checks, returning a revision only when a cached icon exists.
    pub fn icon_candidates(
        &self,
        now: i64,
        limit: u32,
    ) -> Result<Vec<(AppId, Option<i64>)>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT exe_path, CASE WHEN icon_rgba IS NOT NULL THEN icon_modified END
            FROM apps WHERE icon_checked <= ?1 ORDER BY icon_checked,id LIMIT ?2",
        )?;
        let rows = stmt.query_map(rusqlite::params![now.saturating_sub(86400), limit], |r| {
            Ok((AppId::from_raw_path(&r.get::<_, String>(0)?), r.get(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    /// Record one attempt. Keep unchanged cached pixels and clear stale revisions.
    pub fn record_icon_check(
        &mut self,
        id: &AppId,
        now: i64,
        revision: Option<i64>,
        pixels: Option<&screentime_core::AppIcon>,
    ) -> Result<(), StorageError> {
        self.conn.execute(
            "UPDATE apps SET icon_checked=?2,icon_modified=?3,
        icon_rgba=CASE WHEN ?4 IS NULL AND icon_modified IS ?3 THEN icon_rgba ELSE ?4 END
        WHERE exe_path=?1",
            rusqlite::params![id.as_str(), now, revision, pixels.map(|p| p.as_slice())],
        )?;
        Ok(())
    }

    /// Number of committed identities retained in memory.
    pub fn cached_ids(&self) -> usize {
        self.app_row_cache.len()
    }
    /// Enumerate uncached executable identities outside the sampling path.
    pub fn missing_icons(&self) -> Result<Vec<AppId>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT exe_path FROM apps WHERE icon_rgba IS NULL ORDER BY exe_path")?;
        let rows = stmt.query_map([], |r| Ok(AppId::from_raw_path(&r.get::<_, String>(0)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    /// Fill one missing icon without modifying usage.
    pub fn save_icon(
        &mut self,
        id: &AppId,
        icon: &screentime_core::AppIcon,
    ) -> Result<(), StorageError> {
        self.conn.execute(
            "UPDATE apps SET icon_rgba=?1 WHERE exe_path=?2 AND icon_rgba IS NULL",
            rusqlite::params![icon.as_slice(), id.as_str()],
        )?;
        Ok(())
    }
    /// Copy this complete database into a caller-locked output, replacing its contents.
    pub fn backup_to(&self, path: &Path) -> Result<(), StorageError> {
        self.conn.backup(
            rusqlite::MAIN_DB,
            path,
            None::<fn(rusqlite::backup::Progress)>,
        )?;
        Ok(())
    }
    /// Opens (or creates) a SQLite database at `path`, enables WAL mode, applies migrations,
    /// and resolves app IDs lazily.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut conn = Connection::open(path)?;
        migrations::configure_and_migrate(&mut conn)?;
        let app_row_cache = HashMap::new();
        Ok(Self {
            conn,
            app_row_cache,
        })
    }

    /// Opens an in-memory SQLite database (primarily for tests).
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let mut conn = Connection::open_in_memory()?;
        migrations::configure_and_migrate(&mut conn)?;
        Ok(Self {
            conn,
            app_row_cache: HashMap::new(),
        })
    }

    /// Writes a batch of [`MinuteBucket`]s inside a single SQLite transaction.
    ///
    /// # Mentoring Note (Transactions & Prepared Statement Caching)
    /// Wrapping the entire batch in one `conn.transaction()?` means SQLite writes to disk
    /// once per minute instead of once per app, and `prepare_cached` avoids re-parsing SQL
    /// for every row.
    pub fn write_minute_buckets(&mut self, buckets: &[MinuteBucket]) -> Result<(), StorageError> {
        if buckets.is_empty() {
            return Ok(());
        }

        let tx = self.conn.transaction()?;
        let mut new_ids = HashMap::new();
        let mut marked = None;
        for bucket in buckets {
            if marked != Some(bucket.minute_ts) {
                tx.prepare_cached("INSERT OR IGNORE INTO pending_rollup VALUES (?1)")?
                    .execute([bucket.minute_ts])?;
                marked = Some(bucket.minute_ts);
            }
            let app_row_id = match self.app_row_cache.get(&bucket.app_id) {
                Some(&id) => id,
                None => ensure_app_row_id(&mut new_ids, &tx, bucket)?,
            };
            let mut stmt = tx.prepare_cached(
                "
                INSERT INTO usage_minute (
                    app_id, minute_ts, focused_s, visible_s, hidden_s, background_s,
                    cpu_sum, cpu_n, gpu_sum, gpu_n, mem_sum, mem_n, energy_est_mwh
                )
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                ON CONFLICT(app_id, minute_ts) DO UPDATE SET
                    focused_s = focused_s + excluded.focused_s,
                    visible_s = visible_s + excluded.visible_s,
                    hidden_s = hidden_s + excluded.hidden_s,
                    background_s = background_s + excluded.background_s,
                    cpu_sum = cpu_sum + excluded.cpu_sum,
                    cpu_n = cpu_n + excluded.cpu_n,
                    gpu_sum = gpu_sum + excluded.gpu_sum,
                    gpu_n = gpu_n + excluded.gpu_n,
                    mem_sum = mem_sum + excluded.mem_sum,
                    mem_n = mem_n + excluded.mem_n,
                    energy_est_mwh = energy_est_mwh + excluded.energy_est_mwh
                ",
            )?;

            let mem_sum_i64 = i64::try_from(bucket.mem_sum).unwrap_or(i64::MAX);
            stmt.execute(rusqlite::params![
                app_row_id,
                bucket.minute_ts,
                i64::from(bucket.focused_s),
                i64::from(bucket.visible_s),
                i64::from(bucket.hidden_s),
                i64::from(bucket.background_s),
                bucket.cpu_sum,
                i64::from(bucket.cpu_n),
                bucket.gpu_sum,
                i64::from(bucket.gpu_n),
                mem_sum_i64,
                i64::from(bucket.mem_n),
                bucket.energy_est_mwh,
            ])?;
        }

        tx.commit()?;
        if self.app_row_cache.len() + new_ids.len() > 1024 {
            self.app_row_cache.clear();
        }
        self.app_row_cache.extend(new_ids.into_iter().take(1024));
        Ok(())
    }

    /// Recompute complete affected hours and days. Markers survive rollback and restart.
    pub fn refresh_dirty<Tz: TimeZone>(&mut self, tz: &Tz) -> Result<usize, StorageError> {
        let tx = self.conn.transaction()?;
        let count = refresh(&tx, tz)?;
        tx.commit()?;
        Ok(count)
    }

    /// Idempotently rolls up all rows in `usage_minute` into local-time `usage_hour` buckets.
    pub fn rollup_minutes_to_hours<Tz: TimeZone>(
        &mut self,
        tz: &Tz,
    ) -> Result<usize, StorageError> {
        self.rollup_minutes_to_hours_internal(tz, None)
    }

    /// Idempotently rolls up `usage_minute` rows with `minute_ts >= since_ts` into `usage_hour`.
    ///
    /// Useful during live tracking to avoid re-scanning up to 30 days of minute rows when
    /// only the most recent hour(s) changed. Round the starting timestamp down to include the entire first hour.
    pub fn rollup_minutes_to_hours_since<Tz: TimeZone>(
        &mut self,
        tz: &Tz,
        since_ts: i64,
    ) -> Result<usize, StorageError> {
        let dt = DateTime::from_timestamp(since_ts, 0)
            .ok_or_else(|| CoreError::InvalidLocalTime(since_ts.to_string()))?;
        let start = Period::Hour.bounds_in_tz(tz, dt, WeekStart::Monday)?.0;
        self.rollup_minutes_to_hours_internal(tz, Some(start.timestamp()))
    }

    fn rollup_minutes_to_hours_internal<Tz: TimeZone>(
        &mut self,
        tz: &Tz,
        since_ts: Option<i64>,
    ) -> Result<usize, StorageError> {
        let tx = self.conn.transaction()?;
        let grouped = group_source_rows(
            &tx,
            "usage_minute",
            "minute_ts",
            since_ts.map(|t| t..i64::MAX),
            tz,
            Period::Hour,
        )?;
        let count = upsert_rollup_buckets(&tx, "usage_hour", "hour_ts", &grouped)?;
        tx.commit()?;
        Ok(count)
    }

    /// Idempotently rolls up all rows in `usage_hour` into local-time `usage_day` buckets.
    pub fn rollup_hours_to_days<Tz: TimeZone>(&mut self, tz: &Tz) -> Result<usize, StorageError> {
        let tx = self.conn.transaction()?;
        let grouped = group_source_rows(&tx, "usage_hour", "hour_ts", None, tz, Period::Day)?;
        let count = upsert_rollup_buckets(&tx, "usage_day", "day_ts", &grouped)?;
        tx.commit()?;
        Ok(count)
    }

    /// Runs `minute -> hour -> day` rollups and then prunes `usage_minute` rows older than
    /// `retention_days` (aligned down to a local day boundary so partial hours/days are never left).
    pub fn prune_old_minutes<Tz: TimeZone>(
        &mut self,
        tz: &Tz,
        now_utc: DateTime<Utc>,
        retention_days: i64,
    ) -> Result<usize, StorageError> {
        let raw_cutoff = retention_cutoff(now_utc, retention_days)?;
        let (day_start, _) = Period::Day.bounds_in_tz(tz, raw_cutoff, WeekStart::Monday)?;
        let cutoff_ts = day_start.timestamp();

        let tx = self.conn.transaction()?;
        refresh(&tx, tz)?;
        let deleted = tx.execute(
            "DELETE FROM usage_minute WHERE minute_ts < ?1",
            rusqlite::params![cutoff_ts],
        )?;
        tx.commit()?;
        debug!(deleted, cutoff_ts, "pruned old usage_minute rows");
        Ok(deleted)
    }

    /// Queries per-app usage totals and exact averages over `[start_ts, end_ts)` UTC seconds
    /// from the specified rollup table.
    pub fn query_range(
        &self,
        granularity: QueryGranularity,
        start_ts: i64,
        end_ts: i64,
        top_n: Option<usize>,
    ) -> Result<Vec<AppUsageSummary>, StorageError> {
        queries::query_usage_range(&self.conn, granularity, start_ts, end_ts, top_n)
    }

    /// Read a consistent calendar snapshot without writing rollups.
    pub fn query_period<Tz: TimeZone>(
        &self,
        tz: &Tz,
        period: Period,
        now_utc: DateTime<Utc>,
        week_start: WeekStart,
        top_n: Option<usize>,
    ) -> Result<Vec<AppUsageSummary>, StorageError> {
        let (start, end) = period.bounds_in_tz(tz, now_utc, week_start)?;
        let granularity = QueryGranularity::Fresh;
        self.query_range(granularity, start.timestamp(), end.timestamp(), top_n)
    }
}

fn ensure_app_row_id(
    cache: &mut HashMap<AppId, i64>,
    tx: &Transaction<'_>,
    bucket: &MinuteBucket,
) -> Result<i64, StorageError> {
    if let Some(&id) = cache.get(&bucket.app_id) {
        return Ok(id);
    }

    let exe_key = bucket.app_id.as_str();
    let display_name = display_name_from_path(&bucket.exe_path);
    {
        let mut insert_stmt = tx.prepare_cached(
            "INSERT INTO apps (exe_path, display_name) VALUES (?1, ?2) ON CONFLICT(exe_path) DO NOTHING",
        )?;
        insert_stmt.execute(rusqlite::params![exe_key, display_name])?;
    }

    let row_id: i64 = {
        let mut select_stmt = tx.prepare_cached("SELECT id FROM apps WHERE exe_path = ?1")?;
        select_stmt.query_row(rusqlite::params![exe_key], |row| row.get(0))?
    };
    cache.insert(bucket.app_id.clone(), row_id);
    Ok(row_id)
}

fn refresh<Tz: TimeZone>(tx: &Transaction<'_>, tz: &Tz) -> Result<usize, StorageError> {
    let mut hours = std::collections::BTreeMap::new();
    let mut days = std::collections::BTreeMap::new();
    {
        let mut stmt = tx.prepare("SELECT minute_ts FROM pending_rollup ORDER BY minute_ts")?;
        for ts in stmt.query_map([], |r| r.get::<_, i64>(0))? {
            let ts = ts?;
            let dt = DateTime::from_timestamp(ts, 0)
                .ok_or_else(|| CoreError::InvalidLocalTime(ts.to_string()))?;
            for (period, index) in [(Period::Hour, &mut hours), (Period::Day, &mut days)] {
                if index.last_key_value().is_some_and(|(_, end)| ts < *end) {
                    continue;
                }
                let (start, end) = period.bounds_in_tz(tz, dt, WeekStart::Monday)?;
                index.insert(start.timestamp(), end.timestamp());
            }
        }
    }
    let mut count = 0;
    for (start, end) in hours {
        let rows = group_source_rows(
            tx,
            "usage_minute",
            "minute_ts",
            Some(start..end),
            tz,
            Period::Hour,
        )?;
        count += upsert_rollup_buckets(tx, "usage_hour", "hour_ts", &rows)?;
    }
    for (start, end) in days {
        let rows = group_source_rows(
            tx,
            "usage_hour",
            "hour_ts",
            Some(start..end),
            tz,
            Period::Day,
        )?;
        count += upsert_rollup_buckets(tx, "usage_day", "day_ts", &rows)?;
    }
    tx.execute("DELETE FROM pending_rollup", [])?;
    Ok(count)
}

fn group_source_rows<Tz: TimeZone>(
    tx: &Transaction<'_>,
    source_table: &str,
    ts_col: &str,
    since_ts: Option<std::ops::Range<i64>>,
    tz: &Tz,
    target_period: Period,
) -> Result<HashMap<(i64, i64), MetricAccum>, StorageError> {
    let where_clause = if since_ts.is_some() {
        format!("WHERE {ts_col} >= ?1 AND {ts_col} < ?2")
    } else {
        String::new()
    };
    let sql = format!(
        "
        SELECT
            app_id, {ts_col}, focused_s, visible_s, hidden_s, background_s,
            cpu_sum, cpu_n, gpu_sum, gpu_n, mem_sum, mem_n, energy_est_mwh
        FROM {source_table}
        {where_clause}
        "
    );

    let mut stmt = tx.prepare(&sql)?;
    let mut rows = if let Some(ts) = since_ts {
        stmt.query([ts.start, ts.end])?
    } else {
        stmt.query([])?
    };

    let mut grouped: HashMap<(i64, i64), MetricAccum> = HashMap::new();
    let mut ts_bucket_cache: HashMap<i64, (i64, i64)> = HashMap::new();

    while let Some(row) = rows.next()? {
        let app_id: i64 = row.get(0)?;
        let src_ts: i64 = row.get(1)?;

        let (bucket_ts, span_s) = if let Some(&cached_ts) = ts_bucket_cache.get(&src_ts) {
            cached_ts
        } else {
            let dt = DateTime::<Utc>::from_timestamp(src_ts, 0)
                .ok_or_else(|| CoreError::InvalidLocalTime(src_ts.to_string()))?;
            let (start, end) = target_period.bounds_in_tz(tz, dt, WeekStart::Monday)?;
            let bucket = (start.timestamp(), (end - start).num_seconds());
            ts_bucket_cache.insert(src_ts, bucket);
            bucket
        };

        let metrics = MetricAccum {
            span_s,
            focused_s: row.get(2)?,
            visible_s: row.get(3)?,
            hidden_s: row.get(4)?,
            background_s: row.get(5)?,
            cpu_sum: row.get(6)?,
            cpu_n: row.get(7)?,
            gpu_sum: row.get(8)?,
            gpu_n: row.get(9)?,
            mem_sum: row.get(10)?,
            mem_n: row.get(11)?,
            energy_est_mwh: row.get(12)?,
        };

        grouped
            .entry((app_id, bucket_ts))
            .and_modify(|acc| acc.add_row(&metrics))
            .or_insert(metrics);
    }

    Ok(grouped)
}

fn upsert_rollup_buckets(
    tx: &Transaction<'_>,
    target_table: &str,
    ts_col: &str,
    grouped: &HashMap<(i64, i64), MetricAccum>,
) -> Result<usize, StorageError> {
    if grouped.is_empty() {
        return Ok(0);
    }

    let sql = format!(
        "
        INSERT INTO {target_table} (
            app_id, {ts_col}, focused_s, visible_s, hidden_s, background_s,
            cpu_sum, cpu_n, gpu_sum, gpu_n, mem_sum, mem_n, energy_est_mwh, span_s
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
        ON CONFLICT(app_id, {ts_col}) DO UPDATE SET
            span_s = excluded.span_s,
            focused_s = excluded.focused_s,
            visible_s = excluded.visible_s,
            hidden_s = excluded.hidden_s,
            background_s = excluded.background_s,
            cpu_sum = excluded.cpu_sum,
            cpu_n = excluded.cpu_n,
            gpu_sum = excluded.gpu_sum,
            gpu_n = excluded.gpu_n,
            mem_sum = excluded.mem_sum,
            mem_n = excluded.mem_n,
            energy_est_mwh = excluded.energy_est_mwh
        "
    );

    let mut stmt = tx.prepare_cached(&sql)?;
    for (&(app_id, bucket_ts), m) in grouped {
        stmt.execute(rusqlite::params![
            app_id,
            bucket_ts,
            m.focused_s,
            m.visible_s,
            m.hidden_s,
            m.background_s,
            m.cpu_sum,
            m.cpu_n,
            m.gpu_sum,
            m.gpu_n,
            m.mem_sum,
            m.mem_n,
            m.energy_est_mwh,
            m.span_s,
        ])?;
    }

    Ok(grouped.len())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use chrono_tz::America::New_York;
    use chrono_tz::Asia::Kolkata;

    use super::*;

    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, min, s).unwrap()
    }

    #[allow(clippy::too_many_arguments)]
    fn bucket(
        exe: &str,
        ts: DateTime<Utc>,
        focused_s: u32,
        cpu_sum: f64,
        cpu_n: u32,
        mem_sum: u64,
        mem_n: u32,
        energy_est_mwh: f64,
    ) -> MinuteBucket {
        MinuteBucket {
            app_id: AppId::from_raw_path(exe),
            exe_path: PathBuf::from(exe),
            minute_ts: ts.timestamp(),
            focused_s,
            visible_s: 0,
            hidden_s: 0,
            background_s: 0,
            cpu_sum,
            cpu_n,
            gpu_sum: 0.0,
            gpu_n: 0,
            mem_sum,
            mem_n,
            energy_est_mwh,
        }
    }

    #[test]
    fn top_rank_uses_total_secondary_time_and_breaks_name_ties_by_path() {
        let mut db = Storage::open_in_memory().unwrap();
        let t = utc(2026, 1, 1, 0, 0, 0);
        for (path, values) in [
            (r"C:\z\app.exe", [1, 60]),
            (r"C:\a\app.exe", [1, 60]),
            ("short.exe", [2, 0]),
        ] {
            for (i, visible_s) in values.into_iter().enumerate() {
                let mut row = bucket(path, t + TimeDelta::minutes(i as i64), 0, 0.0, 0, 0, 0, 0.0);
                row.visible_s = visible_s;
                db.write_minute_buckets(&[row]).unwrap();
            }
        }
        let rows = db
            .query_range(
                QueryGranularity::Minute,
                t.timestamp(),
                t.timestamp() + 120,
                Some(1),
            )
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].visible_s, 61);
        assert_eq!(rows[0].app_id, AppId::from_raw_path(r"C:\a\app.exe"));
    }

    #[test]
    fn rollups_are_idempotent_and_preserve_exact_weighted_averages() {
        let mut db = Storage::open_in_memory().unwrap();
        let exe = r"C:\Apps\editor.exe";

        // Minute 1: 1 sample at 10% CPU, 100 MB (in +05:30, 10:15 IST = 04:45 UTC)
        // Minute 2: 3 samples totaling 90% CPU (30% avg), 600 MB total (200 MB avg)
        // True weighted average across the 4 samples = (10 + 90) / 4 = 25% CPU (NOT (10+30)/2 = 20%!)
        let m1 = utc(2026, 12, 14, 4, 45, 0);
        let m2 = utc(2026, 12, 14, 4, 46, 0);
        db.write_minute_buckets(&[
            bucket(exe, m1, 60, 10.0, 1, 100, 1, 1.5),
            bucket(exe, m2, 30, 90.0, 3, 600, 3, 2.5),
        ])
        .unwrap();

        // Run rollups TWICE to verify idempotency (no double-counting)
        db.rollup_minutes_to_hours(&Kolkata).unwrap();
        db.rollup_hours_to_days(&Kolkata).unwrap();
        db.rollup_minutes_to_hours(&Kolkata).unwrap();
        db.rollup_hours_to_days(&Kolkata).unwrap();

        let day_rows = db
            .query_period(
                &Kolkata,
                Period::Week,
                utc(2026, 12, 14, 5, 0, 0),
                WeekStart::Monday,
                Some(10),
            )
            .unwrap();

        assert_eq!(day_rows.len(), 1);
        let row = &day_rows[0];
        assert_eq!(row.focused_s, 90);
        assert!((row.cpu_avg.unwrap() - 25.0).abs() < 1e-6);
        assert!((row.mem_avg_bytes.unwrap() - 175.0).abs() < 1e-6);
        assert!((row.energy_est_mwh - 4.0).abs() < 1e-6);
    }

    #[test]
    fn invalid_retention_returns_an_error_before_pruning() {
        let mut db = Storage::open_in_memory().unwrap();
        let now = utc(2026, 1, 1, 0, 0, 0);
        for days in [i64::MAX, 100_000_000, 0, -1] {
            assert!(db.prune_old_minutes(&Utc, now, days).is_err(), "{days}");
        }
        assert_eq!(db.prune_old_minutes(&Utc, now, 1).unwrap(), 0);
    }

    #[test]
    fn pruning_removes_old_minutes_while_preserving_rolled_up_days() {
        let mut db = Storage::open_in_memory().unwrap();
        let exe = r"C:\Apps\browser.exe";

        let old_ts = utc(2026, 10, 1, 12, 0, 0);
        let recent_ts = utc(2026, 12, 14, 12, 0, 0);
        db.write_minute_buckets(&[
            bucket(exe, old_ts, 60, 20.0, 2, 400, 2, 1.0), // 10% avg over 2 samples
            bucket(exe, recent_ts, 45, 180.0, 6, 800, 2, 2.0), // 30% avg over 6 samples
        ])
        .unwrap();

        let deleted = db
            .prune_old_minutes(&Kolkata, utc(2026, 12, 14, 13, 0, 0), 30)
            .unwrap();
        assert_eq!(deleted, 1);

        // Old minute is gone from usage_minute, but preserved in usage_day for Year queries
        let min_rows = db
            .query_range(
                QueryGranularity::Minute,
                utc(2026, 10, 1, 0, 0, 0).timestamp(),
                utc(2026, 10, 2, 0, 0, 0).timestamp(),
                None,
            )
            .unwrap();
        assert!(min_rows.is_empty());

        let year_rows = db
            .query_period(
                &Kolkata,
                Period::Year,
                utc(2026, 12, 14, 13, 0, 0),
                WeekStart::Monday,
                None,
            )
            .unwrap();
        assert_eq!(year_rows.len(), 1);
        assert_eq!(year_rows[0].focused_s, 105);
        // Weighted average = (20 + 180) / (2 + 6) = 25.0% (not unweighted (10 + 30)/2 = 20.0%)
        assert!((year_rows[0].cpu_avg.unwrap() - 25.0).abs() < 1e-6);
    }

    #[test]
    fn year_boundary_and_dst_queries_respect_local_boundaries() {
        let mut db = Storage::open_in_memory().unwrap();
        let exe = r"C:\Apps\notes.exe";

        // 2026-12-31 23:30 EST == 2027-01-01 04:30 UTC (still 2026 in New York!)
        let ny_2026 = utc(2027, 1, 1, 4, 30, 0);
        // 2027-01-01 00:30 EST == 2027-01-01 05:30 UTC (2027 in New York!)
        let ny_2027 = utc(2027, 1, 1, 5, 30, 0);
        // Spring-forward day in New York: 2026-03-08 03:30 EDT == 2026-03-08 07:30 UTC
        let ny_dst = utc(2026, 3, 8, 7, 30, 0);

        db.write_minute_buckets(&[
            bucket(exe, ny_dst, 20, 10.0, 1, 100, 1, 0.0),
            bucket(exe, ny_2026, 40, 20.0, 1, 200, 1, 0.0),
            bucket(exe, ny_2027, 55, 30.0, 1, 300, 1, 0.0),
        ])
        .unwrap();

        let year_2026 = db
            .query_period(
                &New_York,
                Period::Year,
                utc(2026, 12, 31, 12, 0, 0),
                WeekStart::Monday,
                None,
            )
            .unwrap();
        assert_eq!(year_2026.len(), 1);
        assert_eq!(year_2026[0].focused_s, 60); // 20 + 40, excludes ny_2027!

        let year_2027 = db
            .query_period(
                &New_York,
                Period::Year,
                utc(2027, 1, 1, 12, 0, 0),
                WeekStart::Monday,
                None,
            )
            .unwrap();
        assert_eq!(year_2027.len(), 1);
        assert_eq!(year_2027[0].focused_s, 55);
    }

    #[test]
    fn rollback_then_retry_resolves_app_ids_again() {
        let mut db = Storage::open_in_memory().unwrap();
        let t = utc(2026, 1, 1, 0, 0, 0);
        let good = bucket("editor.exe", t, 10, 1.0, 1, 100, 1, 0.0);
        // SQLite binds NaN as NULL, violating cpu_sum NOT NULL after app insertion.
        let bad = bucket("other.exe", t, 1, f64::NAN, 1, 100, 1, 0.0);
        assert!(db.write_minute_buckets(&[good.clone(), bad]).is_err());
        let query = |db: &Storage| {
            db.query_range(
                QueryGranularity::Minute,
                t.timestamp(),
                t.timestamp() + 60,
                None,
            )
            .unwrap()
        };
        assert!(query(&db).is_empty());
        db.write_minute_buckets(std::slice::from_ref(&good))
            .unwrap();
        let rows = query(&db);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].app_id, good.app_id);
        assert_eq!(rows[0].focused_s, 10);
    }
}
