//! Exercise tracker ownership across real Windows processes using disposable databases.
#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const CLI: &str = env!("CARGO_BIN_EXE_screentime-cli");

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Tracker(Child);

impl Drop for Tracker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(dir: &Path, name: &str, db: &str) -> anyhow::Result<Tracker> {
    let log = dir.join(name);
    let output = fs::File::create(&log)?;
    let mut tracker = Tracker(
        Command::new(CLI)
            .current_dir(dir)
            .env("RUST_LOG", "info")
            .args(["track", "--db", db])
            .stdout(output.try_clone()?)
            .stderr(output)
            .spawn()?,
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if tracker.0.try_wait()?.is_some() {
            anyhow::bail!("{}", fs::read_to_string(&log)?);
        }
        let text = fs::read_to_string(&log)?;
        if text.contains("starting screentime tracker") {
            assert!(text.contains(db), "missing database path in {text}");
            return Ok(tracker);
        }
        assert!(Instant::now() < deadline, "startup timed out: {text}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn one_tracker_per_database_allows_reports_and_releases_on_exit() {
    let root = std::env::temp_dir().join(format!("screentime-ownership-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = Scratch(root);
    let first = start(&dir.0, "first.log", "data/one.db").unwrap();
    let duplicate = start(&dir.0, "duplicate.log", "./data/one.db");
    let Err(error) = duplicate else {
        panic!("second tracker started on the same database")
    };
    assert!(error.to_string().contains("already tracking"), "{error}");
    let _other = start(&dir.0, "other.log", "data/two.db").unwrap();
    let report = Command::new(CLI)
        .current_dir(&dir.0)
        .args(["report", "--period", "hour", "--db", "data/one.db"])
        .output()
        .unwrap();
    assert!(report.status.success(), "{report:?}");
    drop(first);
    let _replacement = start(&dir.0, "replacement.log", "data/one.db").unwrap();
}
