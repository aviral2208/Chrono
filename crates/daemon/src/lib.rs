//! Scalar controls for a running Chrono collector on the current Windows desktop.
#![cfg(windows)]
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
    let mut after = None;
    // SAFETY: Enumerate top-level coordinator windows. All message payloads are integers.
    unsafe {
        while let Ok(hwnd) = FindWindowExW(None, after, w!("Screentime.Events"), None) {
            after = Some(hwnd);
            let flags = GetPropW(hwnd, key).0 as usize;
            if flags & 1 == 0 {
                continue;
            }
            if let Some((field, on)) = change {
                PostMessageW(Some(hwnd), CONFIGURE, WPARAM(field), LPARAM(on as isize))?;
            }
            return Ok(flags);
        }
    }
    Ok(0)
}
