//! File-backed read-only storage contracts.
use screentime_storage::{QueryGranularity, Reader, Storage};
#[test]
fn existing_schema_only_and_wal_reader() {
    let path = std::env::temp_dir().join(format!(
        "reader-{}-{}.db",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    assert!(Reader::open(&path).is_err());
    assert!(!path.exists());
    let db = rusqlite::Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", 999).unwrap();
    assert!(Reader::open(&path).is_err());
    db.pragma_update(None, "user_version", 0).unwrap();
    drop(db);
    let writer = Storage::open(&path).unwrap();
    let reader = Reader::open(&path).unwrap();
    assert!(reader
        .query_range(QueryGranularity::Minute, 0, 60, None)
        .unwrap()
        .is_empty());
    drop(reader);
    drop(writer);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn pruned_hours_and_latest_minutes_are_disjoint() {
    use chrono::{DateTime, Utc};
    use screentime_core::{AppId, MinuteBucket};
    let path = std::env::temp_dir().join(format!(
        "snapshot-{}-{}.db",
        std::process::id(),
        Utc::now().timestamp_micros()
    ));
    let mut w = Storage::open(&path).unwrap();
    let reader = Reader::open(&path).unwrap();
    let bucket = |ts| MinuteBucket {
        app_id: AppId::from_exe_path("x.exe".as_ref()),
        exe_path: "x.exe".into(),
        minute_ts: ts,
        focused_s: 30,
        visible_s: 0,
        hidden_s: 0,
        background_s: 0,
        cpu_sum: 90.,
        cpu_n: 3,
        mem_sum: 0,
        mem_n: 0,
        gpu_sum: 0.,
        gpu_n: 0,
        energy_est_mwh: 0.,
    };
    w.write_minute_buckets(&[bucket(60), bucket(86460)])
        .unwrap();
    w.prune_old_minutes(&Utc, DateTime::from_timestamp(172800, 0).unwrap(), 1)
        .unwrap();
    w.write_minute_buckets(&[bucket(86520)]).unwrap();
    let rows = reader.snapshot(0..90000).unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| (r.start, r.seconds, r.totals.cpu_n))
            .collect::<Vec<_>>(),
        [(0, 3600, 3), (86460, 60, 3), (86520, 60, 3)]
    );
    assert!(reader.snapshot(60..90000).is_err());
    assert_eq!(reader.snapshot(86460..86520).unwrap().len(), 1);
    drop(reader);
    drop(w);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn icon_round_trip_is_lazy() {
    let path = std::env::temp_dir().join(format!(
        "icon-{}-{}.db",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    let mut w = Storage::open(&path).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute(
        "INSERT INTO apps (exe_path,display_name) VALUES ('a','A')",
        [],
    )
    .unwrap();
    drop(db);
    let reader = Reader::open(&path).unwrap();
    let id = screentime_core::AppId::from_raw_path("a");
    assert!(reader.icon(&id).unwrap().is_none());
    assert_eq!(w.missing_icons().unwrap().len(), 1);
    w.save_icon(&id, &[7; 4096]).unwrap();
    assert!(w.missing_icons().unwrap().is_empty());
    assert_eq!(&reader.icon(&id).unwrap().unwrap()[..], &[7; 4096]);
    drop(reader);
    drop(w);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn reader_rejects_incompatible_schema_even_with_matching_version() {
    let path = std::env::temp_dir().join(format!(
        "invalid-schema-{}-{}.db",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    drop(Storage::open(&path).unwrap());
    let raw = rusqlite::Connection::open(&path).unwrap();
    raw.execute_batch("ALTER TABLE apps DROP COLUMN icon_rgba;")
        .unwrap();
    drop(raw);
    let result = Reader::open(&path);
    let rejected = result.is_err();
    drop(result);
    std::fs::remove_file(path).unwrap();
    assert!(
        rejected,
        "reader accepted v2 without the required icon column"
    );
}

#[test]
fn owner_rejects_competitors_and_releases_on_drop() {
    use screentime_storage::{default_db_path, lock_tracker};
    let path = std::env::temp_dir().join(format!("owner-{}.db", std::process::id()));
    assert!(default_db_path().ends_with("screentime.db"));
    let first = lock_tracker(&path).unwrap();
    assert!(lock_tracker(&path).is_err());
    drop(first);
    drop(lock_tracker(&path).unwrap());
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_file(path.with_extension("db.lock")).unwrap();
}

#[test]
fn icon_checks_are_bounded_and_failures_back_off() {
    let path = std::env::temp_dir().join(format!("fresh-icons-{}.db", std::process::id()));
    let mut w = Storage::open(&path).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("INSERT INTO apps(exe_path,display_name) VALUES('a','A'),('b','B')")
        .unwrap();
    drop(db);
    let one = w.icon_candidates(100000, 1).unwrap();
    assert_eq!(one.len(), 1);
    let id = &one[0].0;
    w.record_icon_check(id, 100000, None, None).unwrap();
    assert_eq!(w.icon_candidates(100001, 4).unwrap().len(), 1);
    assert_eq!(w.icon_candidates(186400, 4).unwrap().len(), 2);
    let reader = Reader::open(&path).unwrap();
    w.record_icon_check(id, 186400, Some(1), Some(&[5; 4096]))
        .unwrap();
    w.record_icon_check(id, 272800, Some(1), None).unwrap();
    assert_eq!(reader.icon(id).unwrap().unwrap()[0], 5);
    w.record_icon_check(id, 359200, Some(2), Some(&[7; 4096]))
        .unwrap();
    assert_eq!(reader.icon(id).unwrap().unwrap()[0], 7);
    drop(reader);
    drop(w);
    std::fs::remove_file(path).unwrap();
}
