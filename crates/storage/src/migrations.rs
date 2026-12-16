//! SQLite schema and versioned migrations for `screentime`.

use rusqlite::Connection;
use rusqlite_migration::{Migrations, M};

use crate::StorageError;

const INITIAL_SCHEMA_SQL: &str = r#"
CREATE TABLE apps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    exe_path TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    category TEXT
);

CREATE TABLE usage_minute (
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    minute_ts INTEGER NOT NULL,
    focused_s INTEGER NOT NULL,
    visible_s INTEGER NOT NULL,
    hidden_s INTEGER NOT NULL,
    background_s INTEGER NOT NULL,
    cpu_sum REAL NOT NULL,
    cpu_n INTEGER NOT NULL,
    gpu_sum REAL NOT NULL,
    gpu_n INTEGER NOT NULL,
    mem_sum INTEGER NOT NULL,
    mem_n INTEGER NOT NULL,
    energy_est_mwh REAL NOT NULL,
    PRIMARY KEY (app_id, minute_ts)
);

CREATE TABLE usage_hour (
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    hour_ts INTEGER NOT NULL,
    focused_s INTEGER NOT NULL,
    visible_s INTEGER NOT NULL,
    hidden_s INTEGER NOT NULL,
    background_s INTEGER NOT NULL,
    cpu_sum REAL NOT NULL,
    cpu_n INTEGER NOT NULL,
    gpu_sum REAL NOT NULL,
    gpu_n INTEGER NOT NULL,
    mem_sum INTEGER NOT NULL,
    mem_n INTEGER NOT NULL,
    energy_est_mwh REAL NOT NULL,
    PRIMARY KEY (app_id, hour_ts)
);

CREATE TABLE usage_day (
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    day_ts INTEGER NOT NULL,
    focused_s INTEGER NOT NULL,
    visible_s INTEGER NOT NULL,
    hidden_s INTEGER NOT NULL,
    background_s INTEGER NOT NULL,
    cpu_sum REAL NOT NULL,
    cpu_n INTEGER NOT NULL,
    gpu_sum REAL NOT NULL,
    gpu_n INTEGER NOT NULL,
    mem_sum INTEGER NOT NULL,
    mem_n INTEGER NOT NULL,
    energy_est_mwh REAL NOT NULL,
    PRIMARY KEY (app_id, day_ts)
);

CREATE INDEX idx_usage_minute_ts ON usage_minute(minute_ts);
CREATE INDEX idx_usage_hour_ts ON usage_hour(hour_ts);
CREATE INDEX idx_usage_day_ts ON usage_day(day_ts);
"#;

/// Applies efficiency PRAGMAs and migrates the SQLite schema to the latest version.
pub fn configure_and_migrate(conn: &mut Connection) -> Result<(), StorageError> {
    // Efficiency PRAGMAs:
    // - WAL mode allows concurrent readers (e.g. `report`) without blocking the writer (`track`).
    // - synchronous = NORMAL is crash-safe in WAL mode and avoids excessive disk fsyncs.
    // - cache_size = -2000 caps SQLite's page cache to ~2 MB in RAM.
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA busy_timeout = 5000;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -2000;
        ",
    )?;

    let migrations = Migrations::new(vec![M::up(INITIAL_SCHEMA_SQL)]);
    migrations.to_latest(conn)?;
    Ok(())
}
