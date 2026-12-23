//! Query types, granularity selection, and aggregate reporting helpers.

use std::path::PathBuf;

use rusqlite::Connection;
use screentime_core::AppId;

use crate::StorageError;

/// Which rollup table to read when querying a time range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryGranularity {
    /// Retained minutes plus non-overlapping historical hours for aligned calendar ranges.
    Fresh,
    /// Query `usage_minute` (1-minute resolution; retained for 30 days).
    Minute,
    /// Query `usage_hour` (1-hour local-time buckets).
    Hour,
    /// Query `usage_day` (1-day local-time buckets).
    Day,
}

/// Aggregated usage totals and exact resource averages for one application over a time range.
#[derive(Debug, Clone, PartialEq)]
pub struct AppUsageSummary {
    /// Normalized application identifier.
    pub app_id: AppId,
    /// Stored executable path string.
    pub exe_path: PathBuf,
    /// Human-friendly display name.
    pub display_name: String,
    /// Optional user/auto category label.
    pub category: Option<String>,
    /// Total seconds in `Focused` state.
    pub focused_s: u64,
    /// Total seconds in `Visible` state.
    pub visible_s: u64,
    /// Total seconds in `Hidden` state.
    pub hidden_s: u64,
    /// Total seconds in `Background` state.
    pub background_s: u64,
    /// True weighted average CPU% (`SUM(cpu_sum) / SUM(cpu_n)`), or `None` if `cpu_n == 0`.
    pub cpu_avg: Option<f64>,
    /// True weighted average GPU% (`SUM(gpu_sum) / SUM(gpu_n)`), or `None` if `gpu_n == 0`.
    pub gpu_avg: Option<f64>,
    /// True weighted average resident memory in bytes (`SUM(mem_sum) / SUM(mem_n)`).
    pub mem_avg_bytes: Option<f64>,
    /// **Estimated** battery energy consumed in milliwatt-hours (`mWh`).
    pub energy_est_mwh: f64,
}

/// Queries per-app totals and exact weighted averages over `[start_ts, end_ts)` UTC seconds.
pub fn query_usage_range(
    conn: &Connection,
    granularity: QueryGranularity,
    start_ts: i64,
    end_ts: i64,
    top_n: Option<usize>,
) -> Result<Vec<AppUsageSummary>, StorageError> {
    let fresh;
    let (table, ts_col) = match granularity {
        QueryGranularity::Fresh => {
            fresh = format!("({})", crate::reader::fresh_sql(conn)?);
            (fresh.as_str(), "ts")
        }
        QueryGranularity::Minute => ("usage_minute", "minute_ts"),
        QueryGranularity::Hour => ("usage_hour", "hour_ts"),
        QueryGranularity::Day => ("usage_day", "day_ts"),
    };

    let limit_clause = if top_n.is_some() { "LIMIT ?3" } else { "" };
    let sql = format!(
        "
        SELECT
            a.exe_path,
            a.display_name,
            a.category,
            SUM(u.focused_s) AS focused_s,
            SUM(u.visible_s) AS visible_s,
            SUM(u.hidden_s) AS hidden_s,
            SUM(u.background_s) AS background_s,
            SUM(u.cpu_sum) AS cpu_sum,
            SUM(u.cpu_n) AS cpu_n,
            SUM(u.gpu_sum) AS gpu_sum,
            SUM(u.gpu_n) AS gpu_n,
            SUM(u.mem_sum) AS mem_sum,
            SUM(u.mem_n) AS mem_n,
            SUM(u.energy_est_mwh) AS energy_est_mwh
        FROM {table} u
        INNER JOIN apps a ON a.id = u.app_id
        WHERE u.{ts_col} >= ?1 AND u.{ts_col} < ?2
        GROUP BY a.id
        ORDER BY SUM(u.focused_s) DESC,
                 (SUM(u.visible_s) + SUM(u.hidden_s) + SUM(u.background_s)) DESC,
                 a.display_name ASC, a.exe_path ASC
        {limit_clause}
        "
    );

    let mut stmt = conn.prepare(&sql)?;
    let mut rows = if let Some(limit) = top_n {
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        stmt.query(rusqlite::params![start_ts, end_ts, limit_i64])?
    } else {
        stmt.query(rusqlite::params![start_ts, end_ts])?
    };

    let mut summaries = Vec::new();
    while let Some(row) = rows.next()? {
        let exe_path_str: String = row.get(0)?;
        let display_name: String = row.get(1)?;
        let category: Option<String> = row.get(2)?;
        let focused_s: i64 = row.get(3)?;
        let visible_s: i64 = row.get(4)?;
        let hidden_s: i64 = row.get(5)?;
        let background_s: i64 = row.get(6)?;
        let cpu_sum: f64 = row.get(7)?;
        let cpu_n: i64 = row.get(8)?;
        let gpu_sum: f64 = row.get(9)?;
        let gpu_n: i64 = row.get(10)?;
        let mem_sum: i64 = row.get(11)?;
        let mem_n: i64 = row.get(12)?;
        let energy_est_mwh: f64 = row.get(13)?;

        summaries.push(AppUsageSummary {
            app_id: AppId::from_raw_path(&exe_path_str),
            exe_path: PathBuf::from(exe_path_str),
            display_name,
            category,
            focused_s: u64::try_from(focused_s.max(0)).unwrap_or(0),
            visible_s: u64::try_from(visible_s.max(0)).unwrap_or(0),
            hidden_s: u64::try_from(hidden_s.max(0)).unwrap_or(0),
            background_s: u64::try_from(background_s.max(0)).unwrap_or(0),
            cpu_avg: if cpu_n > 0 {
                Some(cpu_sum / (cpu_n as f64))
            } else {
                None
            },
            gpu_avg: if gpu_n > 0 {
                Some(gpu_sum / (gpu_n as f64))
            } else {
                None
            },
            mem_avg_bytes: if mem_n > 0 {
                Some((mem_sum.max(0) as f64) / (mem_n as f64))
            } else {
                None
            },
            energy_est_mwh,
        });
    }

    Ok(summaries)
}
