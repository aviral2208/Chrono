//! CLI entrypoint for `screentime-cli`: tracking, reports and offline database tools.

mod demo;
#[cfg(windows)]
mod icons;
mod live;
mod report;
mod track;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use screentime_core::{Period, WeekStart};
use screentime_storage::default_db_path;
use screentime_storage::DEFAULT_MINUTE_RETENTION_DAYS;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(
    name = "screentime-cli",
    version,
    about = "Local-only, privacy-first Windows screen-time and resource tracker"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Populate missing icons from local executables in a trusted tracker database.
    #[cfg(windows)]
    CacheIcons {
        /// Existing tracker database.
        #[arg(long)]
        db: PathBuf,
    },
    /// Generate a separate synthetic tracker database.
    SeedDemo(demo::Options),
    /// Display a live 1-second table of window states, CPU %, and memory.
    Live {
        /// Include windowless running processes as `Background`.
        #[arg(long)]
        track_background: bool,
        /// Show only the top N rows.
        #[arg(long)]
        top: Option<usize>,
    },
    /// Run the background collector loop and persist 1-minute buckets to SQLite.
    Track {
        /// Path to the SQLite database file (defaults to user local app data).
        #[arg(long)]
        db: Option<PathBuf>,
        /// Include windowless running processes as `Background`.
        #[arg(long)]
        track_background: bool,
        /// Days of raw 1-minute rows to retain before pruning (default: 30).
        #[arg(long, default_value_t = DEFAULT_MINUTE_RETENTION_DAYS, value_parser = parse_retention_days)]
        retention_days: i64,
    },
    /// Query and display usage totals and averages from the SQLite database.
    Report {
        /// Calendar period to summarize.
        #[arg(long, value_enum)]
        period: PeriodArg,
        /// Limit output to the top N apps by focused time.
        #[arg(long)]
        top: Option<usize>,
        /// Path to the SQLite database file (defaults to user local app data).
        #[arg(long)]
        db: Option<PathBuf>,
        /// First day of the week for `--period week`.
        #[arg(long, value_enum, default_value_t = WeekStartArg::Monday)]
        week_start: WeekStartArg,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum PeriodArg {
    Hour,
    Day,
    Week,
    Month,
    Year,
}

impl From<PeriodArg> for Period {
    fn from(val: PeriodArg) -> Self {
        match val {
            PeriodArg::Hour => Period::Hour,
            PeriodArg::Day => Period::Day,
            PeriodArg::Week => Period::Week,
            PeriodArg::Month => Period::Month,
            PeriodArg::Year => Period::Year,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum WeekStartArg {
    Monday,
    Sunday,
}

impl From<WeekStartArg> for WeekStart {
    fn from(val: WeekStartArg) -> Self {
        match val {
            WeekStartArg::Monday => WeekStart::Monday,
            WeekStartArg::Sunday => WeekStart::Sunday,
        }
    }
}

fn parse_retention_days(raw: &str) -> Result<i64> {
    let days = raw.parse()?;
    screentime_storage::retention_cutoff(chrono::Utc::now(), days)?;
    Ok(days)
}

fn init_tracing(default_level: &str) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        #[cfg(windows)]
        Commands::CacheIcons { db } => icons::populate(&db),
        Commands::SeedDemo(opts) => demo::seed(opts),
        Commands::Live {
            track_background,
            top,
        } => {
            // Keep logs quiet while rendering the live terminal table.
            init_tracing("warn");
            live::run_live(track_background, top)
        }
        Commands::Track {
            db,
            track_background,
            retention_days,
        } => {
            init_tracing("info");
            let db_path = db.unwrap_or_else(default_db_path);
            track::run_track(&db_path, track_background, retention_days)
        }
        Commands::Report {
            period,
            top,
            db,
            week_start,
        } => {
            init_tracing("warn");
            let db_path = db.unwrap_or_else(default_db_path);
            report::run_report(&db_path, period.into(), top, week_start.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_validates_retention_before_opening_storage() {
        let parse = |days| {
            Cli::try_parse_from([
                "screentime-cli",
                "track",
                &format!("--retention-days={days}"),
            ])
        };
        for days in [0, -1, 100_000_000, i64::MAX] {
            assert!(parse(days).is_err(), "accepted {days}");
        }
        assert!(parse(1).is_ok());
        assert!(parse(30).is_ok());
    }
}
