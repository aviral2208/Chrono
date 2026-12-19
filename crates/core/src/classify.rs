//! Pure window and application state classification logic.

use std::collections::HashMap;

use crate::model::{AppId, Hwnd, Rect, UsageState, WindowInfo};

/// Classifies each observed application into its [`UsageState`] for a single 1-second sample.
///
/// # Rules
/// 1. Windows are evaluated in ascending `z_order_index` order (`0` = frontmost).
/// 2. A window is [`UsageState::Hidden`] if it is minimized, DWM-cloaked, has an empty rect,
///    or its rect is completely contained inside any single higher z-order visible,
///    non-minimized, non-cloaked window.
/// 3. Otherwise, if `Some(window.hwnd) == foreground_hwnd`, it is [`UsageState::Focused`].
/// 4. Otherwise, it is [`UsageState::Visible`].
/// 5. If an application has multiple windows (or multiple PIDs with windows), the highest
///    activity state wins (`Focused > Visible > Hidden`).
/// 6. If `track_background` is `true`, any `AppId` in `running_apps` with no top-level windows
///    is recorded as [`UsageState::Background`].
///
/// # Known Occlusion Limitation
/// This initial implementation uses **single-rectangle containment**: if two side-by-side
/// windows together cover a third window behind them, neither individual window contains
/// the entire rectangle, so the covered window remains `Visible`. Full 2D region union
/// subtraction can replace this check later without changing the function signature.
pub fn classify(
    windows: &[WindowInfo],
    foreground_hwnd: Option<Hwnd>,
    running_apps: &[AppId],
    track_background: bool,
) -> HashMap<AppId, UsageState> {
    let estimated_apps = windows.len().max(if track_background {
        running_apps.len()
    } else {
        0
    });
    let mut states: HashMap<AppId, UsageState> = HashMap::with_capacity(estimated_apps);

    // Fast path: OS window enumeration (`EnumWindows`) already yields z-order sorted windows.
    // Only allocate an index list if the caller provided out-of-order windows (e.g., in tests).
    let already_sorted = windows
        .windows(2)
        .all(|pair| pair[0].z_order_index <= pair[1].z_order_index);

    let mut occluders: Vec<Rect> = Vec::with_capacity(windows.len().min(32));

    if already_sorted {
        for window in windows {
            classify_one(window, foreground_hwnd, &mut occluders, &mut states);
        }
    } else {
        let mut indices: Vec<usize> = (0..windows.len()).collect();
        indices.sort_by_key(|&idx| windows[idx].z_order_index);
        for idx in indices {
            classify_one(&windows[idx], foreground_hwnd, &mut occluders, &mut states);
        }
    }

    if track_background {
        for app_id in running_apps {
            // `entry().or_insert(...)` only inserts if the app had no top-level windows.
            states
                .entry(app_id.clone())
                .or_insert(UsageState::Background);
        }
    }

    states
}

fn classify_one(
    window: &WindowInfo,
    foreground_hwnd: Option<Hwnd>,
    occluders: &mut Vec<Rect>,
    states: &mut HashMap<AppId, UsageState>,
) {
    let state = if window.is_minimized || window.is_cloaked || window.rect.is_empty() {
        UsageState::Hidden
    } else if Some(window.hwnd) == foreground_hwnd {
        occluders.push(window.rect);
        UsageState::Focused
    } else if occluders.iter().any(|cover| cover.contains(&window.rect)) {
        // Note: if `cover` already contains `window.rect`, any future window behind us that
        // `window.rect` would contain is also contained by `cover`, so we don't push it.
        UsageState::Hidden
    } else {
        occluders.push(window.rect);
        UsageState::Visible
    };

    let app_id = AppId::from_exe_path(&window.exe_path);
    states
        .entry(app_id)
        .and_modify(|existing| {
            if state > *existing {
                *existing = state;
            }
        })
        .or_insert(state);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn make_window(
        hwnd: u64,
        exe: &str,
        rect: Rect,
        z_order_index: usize,
        is_minimized: bool,
        is_cloaked: bool,
    ) -> WindowInfo {
        WindowInfo {
            hwnd: Hwnd(hwnd),
            pid: hwnd as u32 * 10,
            exe_path: PathBuf::from(exe),
            title: format!("Window {hwnd}"),
            rect,
            is_minimized,
            is_cloaked,
            is_maximized: false,
            z_order_index,
        }
    }

    #[test]
    fn classifies_focused_visible_hidden_and_background() {
        let windows = vec![
            make_window(
                1,
                r"C:\Apps\editor.exe",
                Rect {
                    left: 0,
                    top: 0,
                    right: 800,
                    bottom: 600,
                },
                0,
                false,
                false,
            ),
            make_window(
                2,
                r"C:\Apps\browser.exe",
                Rect {
                    left: 850,
                    top: 0,
                    right: 1600,
                    bottom: 900,
                },
                1,
                false,
                false,
            ),
            make_window(
                3,
                r"C:\Apps\music.exe",
                Rect {
                    left: 0,
                    top: 0,
                    right: 400,
                    bottom: 300,
                },
                2,
                true, // minimized
                false,
            ),
            make_window(
                4,
                r"C:\Apps\desktop2.exe",
                Rect {
                    left: 0,
                    top: 0,
                    right: 400,
                    bottom: 300,
                },
                3,
                false,
                true, // DWM-cloaked
            ),
        ];

        let running = vec![
            AppId::from_raw_path(r"C:\Apps\editor.exe"),
            AppId::from_raw_path(r"C:\Apps\daemon.exe"),
        ];

        let result = classify(&windows, Some(Hwnd(1)), &running, true);
        assert_eq!(
            result.get(&AppId::from_raw_path(r"C:\Apps\editor.exe")),
            Some(&UsageState::Focused)
        );
        assert_eq!(
            result.get(&AppId::from_raw_path(r"C:\Apps\browser.exe")),
            Some(&UsageState::Visible)
        );
        assert_eq!(
            result.get(&AppId::from_raw_path(r"C:\Apps\music.exe")),
            Some(&UsageState::Hidden)
        );
        assert_eq!(
            result.get(&AppId::from_raw_path(r"C:\Apps\desktop2.exe")),
            Some(&UsageState::Hidden)
        );
        assert_eq!(
            result.get(&AppId::from_raw_path(r"C:\Apps\daemon.exe")),
            Some(&UsageState::Background)
        );

        // When track_background is false, windowless processes are omitted.
        let without_bg = classify(&windows, Some(Hwnd(1)), &running, false);
        assert!(!without_bg.contains_key(&AppId::from_raw_path(r"C:\Apps\daemon.exe")));
    }

    #[test]
    fn occlusion_marks_fully_covered_window_hidden_and_ignores_minimized_occluders() {
        let full_screen = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let smaller = Rect {
            left: 100,
            top: 100,
            right: 900,
            bottom: 700,
        };
        let partial = Rect {
            left: 1500,
            top: 100,
            right: 2000,
            bottom: 700,
        };

        let windows = vec![
            // z=0: minimized full-screen window — must NOT occlude anything behind it
            make_window(1, r"C:\Apps\minimized_big.exe", full_screen, 0, true, false),
            // z=1: focused visible window covering `smaller`, but NOT `partial`
            make_window(2, r"C:\Apps\front.exe", full_screen, 1, false, false),
            // z=2: completely inside `front.exe` -> Hidden
            make_window(3, r"C:\Apps\covered.exe", smaller, 2, false, false),
            // z=3: sticks out past right=1920 -> Visible
            make_window(4, r"C:\Apps\sticking_out.exe", partial, 3, false, false),
        ];

        let result = classify(&windows, Some(Hwnd(2)), &[], false);
        assert_eq!(
            result.get(&AppId::from_raw_path(r"C:\Apps\minimized_big.exe")),
            Some(&UsageState::Hidden)
        );
        assert_eq!(
            result.get(&AppId::from_raw_path(r"C:\Apps\front.exe")),
            Some(&UsageState::Focused)
        );
        assert_eq!(
            result.get(&AppId::from_raw_path(r"C:\Apps\covered.exe")),
            Some(&UsageState::Hidden)
        );
        assert_eq!(
            result.get(&AppId::from_raw_path(r"C:\Apps\sticking_out.exe")),
            Some(&UsageState::Visible)
        );
    }

    #[test]
    fn multi_process_and_multi_window_app_takes_highest_state() {
        let windows = vec![
            // Passed out-of-order intentionally to verify sorting fallback
            make_window(
                10,
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                Rect {
                    left: 0,
                    top: 0,
                    right: 500,
                    bottom: 500,
                },
                2,
                true, // one minimized Chrome window
                false,
            ),
            make_window(
                11,
                r"c:\program files\google\chrome\application\chrome.exe", // different case!
                Rect {
                    left: 100,
                    top: 100,
                    right: 900,
                    bottom: 800,
                },
                0,
                false, // focused Chrome window
                false,
            ),
        ];

        let chrome_id =
            AppId::from_raw_path(r"C:\Program Files\Google\Chrome\Application\chrome.exe");
        let result = classify(
            &windows,
            Some(Hwnd(11)),
            std::slice::from_ref(&chrome_id),
            true,
        );

        assert_eq!(result.len(), 1);
        assert_eq!(result.get(&chrome_id), Some(&UsageState::Focused));
    }
    fn bounds(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn z_order_overrides_input_order_for_distinct_apps() {
        let front = make_window(1, "front.exe", bounds(0, 0, 100, 100), 0, false, false);
        let back = make_window(2, "back.exe", bounds(20, 20, 80, 80), 1, false, false);
        let states = classify(&[back, front], None, &[], false);
        assert_eq!(
            states,
            HashMap::from([
                (AppId::from_raw_path("front.exe"), UsageState::Visible),
                (AppId::from_raw_path("back.exe"), UsageState::Hidden)
            ])
        );
    }

    #[test]
    fn minimized_and_cloaked_foreground_windows_neither_focus_nor_cover() {
        for (minimized, cloaked) in [(true, false), (false, true)] {
            let cover = make_window(
                1,
                "cover.exe",
                bounds(0, 0, 100, 100),
                0,
                minimized,
                cloaked,
            );
            let target = make_window(2, "target.exe", bounds(5, 5, 20, 20), 1, false, false);
            let states = classify(&[cover, target], Some(Hwnd(1)), &[], false);
            assert_eq!(
                states,
                HashMap::from([
                    (AppId::from_raw_path("cover.exe"), UsageState::Hidden),
                    (AppId::from_raw_path("target.exe"), UsageState::Visible)
                ])
            );
        }
    }

    #[test]
    fn occlusion_uses_actual_bounds_across_monitors_and_work_areas() {
        use UsageState::{Hidden, Visible};
        let left_screen = bounds(-1920, 0, 0, 1080);
        let work_area = bounds(-1920, 0, 0, 1040);
        for (cover, maximized, target, expected) in [
            (left_screen, false, work_area, Hidden),
            (work_area, true, left_screen, Visible),
            (work_area, true, bounds(-1800, 30, -20, 1041), Visible),
            (left_screen, false, bounds(0, 0, 1920, 1080), Visible),
            (left_screen, false, bounds(-100, 50, 1, 400), Visible),
            (left_screen, false, left_screen, Hidden),
        ] {
            let mut front = make_window(1, "front.exe", cover, 0, false, false);
            front.is_maximized = maximized;
            let back = make_window(2, "back.exe", target, 1, false, false);
            let states = classify(&[front, back], Some(Hwnd(99)), &[], false);
            assert_eq!(states.len(), 2);
            assert_eq!(states[&AppId::from_raw_path("front.exe")], Visible);
            assert_eq!(
                states[&AppId::from_raw_path("back.exe")],
                expected,
                "{target:?}"
            );
        }
    }

    #[test]
    fn visible_sibling_beats_hidden_and_background_for_one_executable() {
        let rect = bounds(0, 0, 100, 100);
        let windows = [
            make_window(1, "app.exe", rect, 0, true, false),
            make_window(2, "app.exe", rect, 1, false, false),
        ];
        let app = AppId::from_raw_path("app.exe");
        let daemon = AppId::from_raw_path("daemon.exe");
        for bg in [false, true] {
            let states = classify(&windows, None, &[app.clone(), daemon.clone()], bg);
            assert_eq!(states.len(), if bg { 2 } else { 1 });
            assert_eq!(states[&app], UsageState::Visible);
            assert_eq!(
                states.get(&daemon).copied(),
                bg.then_some(UsageState::Background)
            );
        }
    }
}
