//! Scalar controls for a running Chrono collector on the current Windows desktop.
#![cfg(windows)]
pub mod instance;
pub mod startup;
use windows::{
    core::{w, HSTRING},
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};
/// Command for the coordinator message queue.
pub const CONFIGURE: u32 = WM_APP + 12;
/// Manual pause flag. Independent of session and sleep state.
pub const PAUSED: usize = 2;
/// Include background applications.
pub const BACKGROUND: usize = 4;
/// The session is blocked.
pub const SUSPENDED: usize = 8;
/// The storage worker is retrying.
pub const RETRY: usize = 16;
/// Match only the same canonical database without publishing its path.
pub fn key(path: &std::path::Path) -> std::io::Result<HSTRING> {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    path.canonicalize()?.hash(&mut hash);
    Ok(HSTRING::from(format!(
        "Chrono.Settings.v1.{:016x}",
        hash.finish()
    )))
}
/// Read status and optionally queue an explicit change on the matching coordinator.
pub fn contact(key: &HSTRING, change: Option<(usize, bool)>) -> windows::core::Result<usize> {
    let Some((hwnd, flags)) = find(key) else {
        return Ok(0);
    };
    if let Some((field, on)) = change {
        // SAFETY: Only scalar values go to the matched coordinator.
        unsafe {
            PostMessageW(Some(hwnd), CONFIGURE, WPARAM(field), LPARAM(on as isize))?;
        }
    }
    Ok(flags)
}

fn find(key: &HSTRING) -> Option<(HWND, usize)> {
    let mut after = None;
    // SAFETY: Enumerate top-level coordinator windows. All message payloads are integers.
    unsafe {
        while let Ok(hwnd) = FindWindowExW(None, after, w!("Screentime.Events"), None) {
            after = Some(hwnd);
            let flags = GetPropW(hwnd, key).0 as usize;
            if flags & 1 == 0 {
                continue;
            }
            return Some((hwnd, flags));
        }
    }
    None
}

/// Coordinator property for the idle threshold in minutes.
pub const IDLE: windows::core::PCWSTR = w!("Chrono.IdleMinutes");
/// Property storing the retention window so a restart preserves it.
pub const RETENTION: windows::core::PCWSTR = w!("Chrono.RetentionDays");

/// Read the live retention window so a subsequent launch retains the same policy.
pub fn policy(key: &HSTRING) -> Option<(i32, i32)> {
    let (hwnd, _) = find(key)?;
    // SAFETY: Read only the scalar day count published by the coordinator.
    let days = unsafe { GetPropW(hwnd, RETENTION) }.0 as i32;
    // SAFETY: Same scoped HWND and scalar convention as the retention value.
    let idle = unsafe { GetPropW(hwnd, IDLE) }.0 as i32;
    (days > 0).then_some((days, if idle == 0 { 5 } else { idle.clamp(1, 120) }))
}

/// Ask the matched worker to flush. Only restart after a successful process exit.
pub fn stop(path: &std::path::Path) -> anyhow::Result<(i64, usize)> {
    use windows::Win32::System::Threading::*;
    let (hwnd, flags) = find(&key(path)?).ok_or_else(|| anyhow::anyhow!("Tracker offline"))?;
    // SAFETY: Hold a process handle across shutdown. Only WM_CLOSE is posted.
    unsafe {
        let days = GetPropW(hwnd, RETENTION).0 as i64;
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        )?;
        let result = (|| -> anyhow::Result<()> {
            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            anyhow::ensure!(
                WaitForSingleObject(process, 15000) == WAIT_OBJECT_0,
                "Tracker still stopping"
            );
            let mut exit = 0;
            GetExitCodeProcess(process, &mut exit)?;
            anyhow::ensure!(exit == 0, "Tracker failed to flush");
            Ok(())
        })();
        let _ = CloseHandle(process);
        result?;
        Ok((days, flags))
    }
}

/// Manage sign-in only for an exact matching command. Other registrations
/// must be reviewed explicitly in the tray menu.
pub fn sign_in(
    path: &std::path::Path,
    exe: &std::path::Path,
    desired: Option<bool>,
) -> anyhow::Result<bool> {
    use startup::{Registration, Registry, State};
    let db = path.canonicalize()?;
    let (hwnd, flags) = find(&key(&db)?).ok_or_else(|| anyhow::anyhow!("Offline"))?;
    // SAFETY: The coordinator publishes scalar retention days on its HWND.
    let days = unsafe { GetPropW(hwnd, RETENTION) }.0 as i64;
    anyhow::ensure!(days > 0, "Missing retention");
    // SAFETY: Read a scalar from the same coordinator.
    let idle = unsafe { GetPropW(hwnd, IDLE) }.0 as u64;
    let cmd = startup::command_with_idle(
        exe,
        &db,
        days,
        if idle == 0 { 5 } else { idle },
        flags & BACKGROUND != 0,
    )?;
    let current = Registry.state(&cmd)?;
    anyhow::ensure!(current != State::Stale, "Review startup in the tray");
    let on = current == State::On;
    if desired.is_some_and(|value| value != on) {
        Registry.toggle(&cmd)?;
    }
    Ok(desired.unwrap_or(on))
}
