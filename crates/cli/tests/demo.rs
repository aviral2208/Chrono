//! Demo safety and determinism through the public executable.
use screentime_storage::Reader;
use std::{fs, process::Command};
#[test]
fn seed_respects_existing_data_and_tracker_lock() {
    let dir = std::env::temp_dir().join(format!(
        "demo-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    fs::create_dir(&dir).unwrap();
    let db = dir.join("demo.db");
    let run = |force: bool| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_screentime-cli"));
        c.args([
            "seed-demo",
            "--days",
            "3",
            "--seed",
            "42",
            "--at",
            "2025-03-15T12:00:00Z",
            "--db",
        ])
        .arg(&db);
        if force {
            c.arg("--force");
        }
        c.output().unwrap()
    };
    let out = run(false);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let read = || Reader::open(&db).unwrap().snapshot(0..1800000000).unwrap();
    let rows = read();
    let mode: String =
        rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap()
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
    assert_eq!(mode, "wal");
    assert!(!rows.is_empty());
    assert!(rows.iter().any(|r| r.totals.visible_s > 0));
    assert!(rows.iter().any(|r| r.totals.hidden_s > 0));
    assert!(rows.iter().any(|r| r.totals.background_s > 0));
    assert!(rows.iter().all(|r| r.totals.focused_s
        + r.totals.visible_s
        + r.totals.hidden_s
        + r.totals.background_s
        <= 60));
    assert!(rows
        .iter()
        .all(|r| r.totals.gpu_n == 0 && r.totals.focused_s <= 60));
    assert!(!run(false).status.success());
    let lock = fs::File::options()
        .write(true)
        .open(dir.join("demo.db.lock"))
        .unwrap();
    lock.lock().unwrap();
    assert!(!run(true).status.success());
    drop(lock);
    assert_eq!(read(), rows);
    assert!(run(true).status.success());
    assert_eq!(read(), rows);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(windows)]
#[test]
fn cache_existing_icons_once_without_creating_missing_databases() {
    use screentime_core::AppId;
    let dir = std::env::temp_dir().join(format!(
        "icons-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    fs::create_dir(&dir).unwrap();
    let db = dir.join("icons.db");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_screentime-cli"))
            .args(["cache-icons", "--db"])
            .arg(&db)
            .output()
            .unwrap()
    };
    assert!(!run().status.success());
    assert!(!db.exists());
    drop(screentime_storage::Storage::open(&db).unwrap());
    let explorer =
        std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("explorer.exe");
    let id = AppId::from_exe_path(&explorer);
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute(
        "INSERT INTO apps (exe_path,display_name) VALUES (?1,'Explorer'),('missing','Missing')",
        [id.as_str()],
    )
    .unwrap();
    drop(conn);
    let out = run();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(Reader::open(&db).unwrap().icon(&id).unwrap().is_some());
    let again = run();
    assert!(again.status.success());
    assert!(String::from_utf8_lossy(&again.stdout).contains("0 added"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn year_report_reads_unrolled_minutes_without_writes() {
    let path = std::env::temp_dir().join(format!("readonly-report-{}.db", std::process::id()));
    let db = screentime_storage::Storage::open(&path).unwrap();
    let raw = rusqlite::Connection::open(&path).unwrap();
    raw.execute_batch("INSERT INTO apps(exe_path,display_name) VALUES('fresh','Fresh');
 INSERT INTO usage_minute VALUES(1,unixepoch()/60*60,23,0,0,0,0,0,0,0,0,0,0);
 CREATE TRIGGER forbid BEFORE INSERT ON usage_hour BEGIN SELECT RAISE(ABORT,'report wrote rollups'); END;").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_screentime-cli"))
        .args(["report", "--period", "year", "--db"])
        .arg(&path)
        .output()
        .unwrap();
    drop(raw);
    drop(db);
    fs::remove_file(path).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("23s"));
}
