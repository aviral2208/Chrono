//! Shared foreground attribution for tracking and live display.
use crate::WindowProbe;
use screentime_core::{classify, AppId, Hwnd, UsageState, WindowInfo};
use std::{collections::HashMap, path::PathBuf};

/// Classified states plus the original path when focus came from outside the window list.
pub struct Activity {
    /// One state per normalized executable.
    pub states: HashMap<AppId, UsageState>,
    /// Path of a focused tool owner that may have no regular window.
    pub tool_path: Option<PathBuf>,
}

/// Classifies the current snapshot without adding filtered tools to the occluders.
pub fn classify_snapshot(
    probe: &impl WindowProbe,
    windows: &[WindowInfo],
    foreground: Option<Hwnd>,
    running: &[AppId],
    background: bool,
) -> Activity {
    let mut states = classify(windows, foreground, running, background);
    let tool_path = foreground
        .filter(|h| !windows.iter().any(|w| w.hwnd == *h))
        .and_then(|h| probe.tool_owner(h));
    if let Some(path) = &tool_path {
        states.insert(AppId::from_exe_path(path), UsageState::Focused);
    }
    Activity { states, tool_path }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FakeWindowProbe;
    use screentime_core::Rect;
    #[test]
    fn filtered_palette_promotes_the_owner_without_covering_other_apps() {
        let probe = FakeWindowProbe::new();
        probe.set_tool(Hwnd(9), "Editor.exe".into());
        probe.set_foreground(Some(Hwnd(9)));
        let editor = AppId::from_raw_path("Editor.exe");
        let other = AppId::from_raw_path("Other.exe");
        let target = WindowInfo {
            hwnd: Hwnd(2),
            pid: 2,
            exe_path: "Other.exe".into(),
            title: String::new(),
            rect: Rect {
                left: 0,
                top: 0,
                right: 100,
                bottom: 100,
            },
            is_minimized: false,
            is_cloaked: false,
            is_maximized: false,
            z_order_index: 1,
        };
        let owner = WindowInfo {
            hwnd: Hwnd(1),
            pid: 1,
            exe_path: "Editor.exe".into(),
            is_minimized: true,
            z_order_index: 0,
            ..target.clone()
        };
        probe.set_windows(vec![owner, target]);
        let activity = classify_snapshot(
            &probe,
            &probe.snapshot().unwrap(),
            probe.foreground().unwrap(),
            &[],
            false,
        );
        assert_eq!(
            activity.states,
            HashMap::from([(editor, UsageState::Focused), (other, UsageState::Visible)])
        );
    }

    #[test]
    fn missing_owner_and_absent_foreground_never_invent_focus() {
        let probe = FakeWindowProbe::new();
        probe.set_tool(Hwnd(9), "Editor.exe".into());
        let editor = AppId::from_raw_path("Editor.exe");
        for foreground in [None, Some(Hwnd(8))] {
            let activity =
                classify_snapshot(&probe, &[], foreground, std::slice::from_ref(&editor), true);
            assert_eq!(
                activity.states,
                HashMap::from([(editor.clone(), UsageState::Background)])
            );
            assert!(activity.tool_path.is_none());
        }
        for bg in [false, true] {
            let activity = classify_snapshot(
                &probe,
                &[],
                Some(Hwnd(9)),
                std::slice::from_ref(&editor),
                bg,
            );
            assert_eq!(
                activity.states,
                HashMap::from([(editor.clone(), UsageState::Focused)])
            );
            assert_eq!(activity.tool_path, Some("Editor.exe".into()));
        }
    }
}
