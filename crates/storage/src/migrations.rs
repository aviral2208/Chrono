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

    let migrations = Migrations::new(vec![M::up(INITIAL_SCHEMA_SQL),
        M::up("ALTER TABLE apps ADD COLUMN icon_rgba BLOB CHECK(icon_rgba IS NULL OR (typeof(icon_rgba)='blob' AND length(icon_rgba)=4096));"),
        M::up("CREATE TABLE pending_rollup(minute_ts INTEGER PRIMARY KEY);
               INSERT INTO pending_rollup SELECT DISTINCT minute_ts FROM usage_minute;"),
        M::up("ALTER TABLE apps ADD COLUMN icon_checked INTEGER NOT NULL DEFAULT 0;
               ALTER TABLE apps ADD COLUMN icon_modified INTEGER;
               CREATE INDEX app_icon_due ON apps(icon_checked);"),
        M::up("ALTER TABLE usage_hour ADD COLUMN span_s INTEGER NOT NULL DEFAULT 3600;
               ALTER TABLE usage_day ADD COLUMN span_s INTEGER NOT NULL DEFAULT 86400;
               CREATE TABLE rollup_origin (id INTEGER PRIMARY KEY CHECK(id=1), zone TEXT NOT NULL);")]);
    migrations.to_latest(conn)?;
    Ok(())
}

#[test]
fn v1_upgrade_preserves_usage_and_adds_nullable_icon() {
    let mut db = Connection::open_in_memory().unwrap();
    Migrations::new(vec![M::up(INITIAL_SCHEMA_SQL)])
        .to_latest(&mut db)
        .unwrap();
    db.execute_batch(
        "INSERT INTO apps (exe_path,display_name) VALUES ('a','a');
 INSERT INTO usage_minute VALUES(1,0,55,0,0,0,0,0,0,0,0,0,0);",
    )
    .unwrap();
    configure_and_migrate(&mut db).unwrap();
    configure_and_migrate(&mut db).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        5
    );
    assert_eq!(
        db.query_row("SELECT icon_checked,icon_modified FROM apps", [], |r| Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, Option<i64>>(1)?
        )))
        .unwrap(),
        (0, None)
    );
    assert_eq!(
        db.query_row("SELECT minute_ts FROM pending_rollup", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        db.query_row(
            "SELECT focused_s, icon_rgba FROM apps JOIN usage_minute ON app_id=id",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<Vec<u8>>>(1)?))
        )
        .unwrap(),
        (55, None)
    );
    assert!(db.execute("UPDATE apps SET icon_rgba=x'00'", []).is_err());
}
