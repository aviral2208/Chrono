const FRESH: &str = "SELECT app_id, minute_ts AS ts, 60 AS width,
                       focused_s, visible_s, hidden_s, background_s, cpu_sum, cpu_n,
                       gpu_sum, gpu_n, mem_sum, mem_n, energy_est_mwh
                FROM usage_minute WHERE minute_ts >= ?1 AND minute_ts < ?2
                UNION ALL
                SELECT app_id, hour_ts, h.span_s,
                       focused_s, visible_s, hidden_s, background_s, cpu_sum, cpu_n,
                       gpu_sum, gpu_n, mem_sum, mem_n, energy_est_mwh
                FROM usage_hour h
                WHERE hour_ts > ?1 - 3600 AND hour_ts < ?2 AND h.hour_ts + h.span_s > ?1 AND NOT EXISTS (
                    SELECT 1 FROM usage_minute m
                    WHERE m.app_id = h.app_id AND m.minute_ts >= h.hour_ts
                          AND m.minute_ts < h.hour_ts + h.span_s
                )";
use crate::{queries, AppUsageSummary, QueryGranularity, StorageError};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

/// Read-only handle for an existing tracker database. No migrations or rollup writes.
///
/// ```compile_fail
/// fn cannot_write(mut reader: screentime_storage::Reader) {
///     reader.write_minute_buckets(&[]);
/// }
/// ```
pub struct Reader {
    conn: Connection,
}
pub(crate) fn fresh_sql(conn: &Connection) -> Result<std::borrow::Cow<'static, str>, StorageError> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(if version < 5 {
        FRESH.replace("h.span_s", "3600").into()
    } else {
        FRESH.into()
    })
}
impl Reader {
    /// A local writer pins its first known zone. Legacy files have no marker.
    pub fn zone_warning(&self) -> Result<bool, StorageError> {
        if self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?
            < 5
        {
            return Ok(false);
        }
        let origin: Option<String> =
            self.conn
                .query_row("SELECT MAX(zone) FROM rollup_origin", [], |r| r.get(0))?;
        Ok(match iana_time_zone::get_timezone() {
            Ok(zone) => origin.is_some_and(|old| old != zone),
            Err(_) => true,
        })
    }
    /// Connection-local change counter. Compare only on this reader, never across opens.
    pub fn data_version(&self) -> Result<i64, StorageError> {
        Ok(self
            .conn
            .query_row("PRAGMA data_version", [], |row| row.get(0))?)
    }

    /// Start of the newest retained minute, independent of the selected dashboard period.
    pub fn latest_minute(&self) -> Result<Option<i64>, StorageError> {
        Ok(self
            .conn
            .query_row("SELECT MAX(minute_ts) FROM usage_minute", [], |row| {
                row.get(0)
            })?)
    }

    /// Retrieve a single cached icon on demand.
    pub fn icon(&self, id: &AppId) -> Result<Option<screentime_core::AppIcon>, StorageError> {
        use rusqlite::OptionalExtension;
        Ok(self
            .conn
            .query_row(
                "SELECT icon_rgba FROM apps WHERE exe_path=?1 AND icon_rgba IS NOT NULL",
                [id.as_str()],
                |r| r.get(0),
            )
            .optional()?)
    }
    /// Reject missing, uninitialized and incompatible databases.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let version = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?;
        if !(2..=5).contains(&version) {
            return Err(StorageError::Schema(version));
        }
        // Validate the contract without fetching any usage or icon blobs.
        conn.prepare("SELECT id, exe_path, display_name, category, icon_rgba FROM apps LIMIT 0")?;
        for (table, ts) in [
            ("usage_minute", "minute_ts"),
            ("usage_hour", "hour_ts"),
            ("usage_day", "day_ts"),
        ] {
            conn.prepare(&format!(
                "SELECT app_id, {ts}, focused_s, visible_s, hidden_s, background_s,
                        cpu_sum, cpu_n, gpu_sum, gpu_n, mem_sum, mem_n, energy_est_mwh
                 FROM {table} LIMIT 0"
            ))?;
        }
        Ok(Self { conn })
    }
    /// Read one materialized level over a half-open UTC range without refreshing it.
    pub fn query_range(
        &self,
        level: QueryGranularity,
        start: i64,
        end: i64,
        limit: Option<usize>,
    ) -> Result<Vec<AppUsageSummary>, StorageError> {
        queries::query_usage_range(&self.conn, level, start, end, limit)
    }
}

use screentime_core::{
    usage::{Totals, UsageRow},
    AppId,
};
impl Reader {
    /// Read one consistent half-open UTC range. Pruning removes whole local days,
    /// so a retained minute supersedes its whole materialized hour for that app.
    /// Use the same rollup zone as the writer.
    pub fn snapshot(&self, range: std::ops::Range<i64>) -> Result<Vec<UsageRow>, StorageError> {
        if range.start > range.end || range.start % 60 != 0 || range.end % 60 != 0 {
            return Err(StorageError::PartialInterval);
        }
        if range.is_empty() {
            return Ok(vec![]);
        }
        let fresh = fresh_sql(&self.conn)?;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT a.exe_path, u.* FROM (
                {fresh}
             ) u JOIN apps a ON a.id = u.app_id"
        ))?;
        let mut rows = stmt.query([range.start, range.end])?;
        let mut out = Vec::new();
        let mut ids: std::collections::HashMap<i64, AppId> = std::collections::HashMap::new();
        while let Some(r) = rows.next()? {
            let start: i64 = r.get(2)?;
            let seconds: u32 = r.get(3)?;
            if start < range.start || start.saturating_add(i64::from(seconds)) > range.end {
                return Err(StorageError::PartialInterval);
            }
            let app_id = match ids.entry(r.get::<_, i64>(1)?) {
                std::collections::hash_map::Entry::Occupied(e) => e.get().clone(),
                std::collections::hash_map::Entry::Vacant(e) => e
                    .insert(AppId::from_exe_path(Path::new(&r.get::<_, String>(0)?)))
                    .clone(),
            };
            let count = |i| -> rusqlite::Result<u64> {
                let v = r.get::<_, i64>(i)?;
                u64::try_from(v).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(i, v))
            };
            out.push(UsageRow {
                app_id,
                start,
                seconds,
                totals: Totals {
                    focused_s: count(4)?,
                    visible_s: count(5)?,
                    hidden_s: count(6)?,
                    background_s: count(7)?,
                    cpu_sum: r.get(8)?,
                    cpu_n: count(9)?,
                    gpu_sum: r.get(10)?,
                    gpu_n: count(11)?,
                    mem_sum: count(12)?,
                    mem_n: count(13)?,
                    energy_est_mwh: r.get(14)?,
                },
            });
        }
        // Sort the owned rows after interning paths. SQLite would otherwise
        // carry a full executable path in every record of its temporary sort.
        drop(rows);
        out.sort_unstable_by(|a, b| a.start.cmp(&b.start).then_with(|| a.app_id.cmp(&b.app_id)));
        Ok(out)
    }
}
