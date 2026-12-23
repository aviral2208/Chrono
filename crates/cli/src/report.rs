//! `screentime-cli report` subcommand: query and display per-app totals and averages.

use std::path::Path;

use anyhow::Result;
use chrono::{Local, Utc};
use comfy_table::{presets::UTF8_FULL, Cell, CellAlignment, ContentArrangement, Table};
use screentime_core::{Period, WeekStart};
use screentime_storage::{AppUsageSummary, QueryGranularity, Reader};

/// Queries `db_path` for `period` and prints a formatted summary table to stdout.
pub fn run_report(
    db_path: &Path,
    period: Period,
    top: Option<usize>,
    week_start: WeekStart,
) -> Result<()> {
    let storage = Reader::open(db_path)?;
    if storage.zone_warning()? {
        eprintln!("Warning: local time zone differs or is unavailable. Older totals may be misaligned. Rollups and pruning are deferred.");
    }
    let now_utc = Utc::now();
    let (start_utc, end_utc) = period.bounds_in_tz(&Local, now_utc, week_start)?;
    let rows = storage.query_range(
        QueryGranularity::Fresh,
        start_utc.timestamp(),
        end_utc.timestamp(),
        top,
    )?;

    let start_local = start_utc.with_timezone(&Local).format("%Y-%m-%d %H:%M");
    let end_local = end_utc.with_timezone(&Local).format("%Y-%m-%d %H:%M");
    println!("screentime report | period: {period:?} ({start_local} .. {end_local} local)");

    if rows.is_empty() {
        println!("No recorded usage found in this period.");
        return Ok(());
    }

    println!("{}", render_report_table(&rows));
    println!(
        "Note: CPU/Mem are weighted averages across samples; GPU is not yet implemented; \
         Energy is an ESTIMATE based on battery discharge rate and CPU share."
    );
    Ok(())
}

fn render_report_table(rows: &[AppUsageSummary]) -> Table {
    let mut table = Table::new();
    table
        .load_style(UTF8_FULL)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec![
            "App",
            "Focused",
            "Visible",
            "Hidden",
            "Background",
            "Avg CPU",
            "Avg Mem",
            "Est. Energy",
        ]);

    for row in rows {
        let cpu_str = row
            .cpu_avg
            .map_or_else(|| "-".to_string(), |c| format!("{c:.1}%"));
        let mem_str = row
            .mem_avg_bytes
            .map_or_else(|| "-".to_string(), format_bytes);
        let energy_str = if row.energy_est_mwh > 0.0 {
            format!("{:.2} mWh", row.energy_est_mwh)
        } else {
            "-".to_string()
        };

        table.add_row(vec![
            Cell::new(&row.display_name),
            Cell::new(format_duration(row.focused_s)).set_alignment(CellAlignment::Right),
            Cell::new(format_duration(row.visible_s)).set_alignment(CellAlignment::Right),
            Cell::new(format_duration(row.hidden_s)).set_alignment(CellAlignment::Right),
            Cell::new(format_duration(row.background_s)).set_alignment(CellAlignment::Right),
            Cell::new(cpu_str).set_alignment(CellAlignment::Right),
            Cell::new(mem_str).set_alignment(CellAlignment::Right),
            Cell::new(energy_str).set_alignment(CellAlignment::Right),
        ]);
    }

    table
}

fn format_duration(total_secs: u64) -> String {
    if total_secs == 0 {
        return "0s".to_string();
    }
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}h {mins:02}m {secs:02}s")
    } else if mins > 0 {
        format!("{mins}m {secs:02}s")
    } else {
        format!("{secs}s")
    }
}

fn format_bytes(bytes: f64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * MB;
    if bytes >= GB {
        format!("{:.2} GB", bytes / GB)
    } else {
        format!("{:.1} MB", bytes / MB)
    }
}
