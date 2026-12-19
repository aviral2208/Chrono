//! Verify ownership and bounded shutdown against an isolated desktop run.
#![cfg(windows)]
use screentime_storage::{lock_tracker, Reader};
use std::{fs, process::Command};
#[test]
fn daemon_respects_writer_and_releases_on_stop() {
    let dir = std::env::temp_dir().join(format!(
        "a6-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    fs::create_dir(&dir).unwrap();
    let db = dir.join("track.db");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_screentime-daemon"))
            .args(["--no-tray", "--run-for", "2", "--db"])
            .arg(&db)
            .output()
            .unwrap()
    };
    let logs = dir.join("logs");
    fs::create_dir(&logs).unwrap();
    fs::write(logs.join("screentime.log"), vec![b'x'; 2 * 1024 * 1024]).unwrap();
    let guard = lock_tracker(&db).unwrap();
    assert!(!run().status.success(), "competing writer succeeded");
    drop(guard);
    let out = run();
    assert!(out.status.success(), "{:?}", out.stderr);
    Reader::open(&db).unwrap();
    assert!(
        logs.join("screentime.1.log").exists(),
        "full log not rotated"
    );
    let text = fs::read_to_string(logs.join("screentime.log")).unwrap();
    assert!(text.contains("started") && text.contains("stopped"));
    assert!(!text.contains("track.db"));
    drop(lock_tracker(&db).unwrap());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn session_window_accepts_close_and_flushes() {
    use windows::{
        core::HSTRING,
        Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE},
    };
    let dir = std::env::temp_dir().join(format!(
        "events-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    fs::create_dir(&dir).unwrap();
    let db = dir.join("test.db");
    let mut child = Command::new(env!("CARGO_BIN_EXE_screentime-daemon"))
        .args(["--no-tray", "--run-for", "8", "--db"])
        .arg(&db)
        .spawn()
        .unwrap();
    let title = HSTRING::from(format!("Screentime.{}", child.id()));
    std::thread::sleep(std::time::Duration::from_secs(2));
    // SAFETY: Look up only our test process's unique hidden window.
    let found = unsafe { FindWindowW(None, &title) };
    if let Ok(hwnd) = found {
        // SAFETY: WM_CLOSE carries no pointer payload.
        unsafe { PostMessageW(Some(hwnd), WM_CLOSE, Default::default(), Default::default()) }
            .unwrap();
    }
    let status = child.wait().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(
        found.is_ok() && status.success(),
        "hidden session window unavailable"
    );
}

#[test]
fn executable_revision_is_available_for_local_files_only() {
    use screentime_probe::{IconProbe, WindowsIconProbe};
    let exe = std::env::current_exe().unwrap();
    assert!(WindowsIconProbe.revision(&exe).is_some());
    assert!(WindowsIconProbe.revision("missing.exe".as_ref()).is_none());
}
