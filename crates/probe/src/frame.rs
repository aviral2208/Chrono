//! Child selection for ApplicationFrameHost windows.
use std::path::PathBuf;

/// One frame descendant. Zero visible area denotes an ineligible or hidden window.
#[derive(Clone, Copy, Debug)]
pub struct FrameChild {
    /// Process owning the descendant window.
    pub pid: u32,
    /// Area of the visible descendant rectangle inside its host frame.
    pub visible_area: u64,
}

/// Resolve a frame child from enumerated process IDs and their window observations.
pub fn resolve_child(
    host_pid: u32,
    mut children: Vec<FrameChild>,
    mut resolve: impl FnMut(u32) -> Option<PathBuf>,
) -> Option<(u32, PathBuf)> {
    children.retain(|c| c.pid != 0 && c.pid != host_pid && c.visible_area > 0);
    // Retain the largest eligible descendant for each PID before ranking processes.
    children.sort_unstable_by_key(|c| (c.pid, std::cmp::Reverse(c.visible_area)));
    children.dedup_by_key(|c| c.pid);
    children.sort_unstable_by_key(|c| (std::cmp::Reverse(c.visible_area), c.pid));
    children
        .into_iter()
        .map(|child| child.pid)
        .find_map(|pid| resolve(pid).map(|path| (pid, path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inaccessible_first_child_does_not_hide_the_app() {
        let mut lookups = vec![];
        let chosen = resolve_child(
            1,
            [0, 1, 2, 3]
                .map(|pid| FrameChild {
                    pid,
                    visible_area: 100,
                })
                .into(),
            |pid| {
                lookups.push(pid);
                (pid == 3).then(|| "Content.exe".into())
            },
        );
        assert_eq!(chosen, Some((3, PathBuf::from("Content.exe"))));
        assert_eq!(lookups, [2, 3]);
    }

    #[test]
    fn larger_content_beats_small_helper_regardless_of_enumeration_order() {
        let children = [
            FrameChild {
                pid: 2,
                visible_area: 100,
            },
            FrameChild {
                pid: 3,
                visible_area: 640 * 480,
            },
            FrameChild {
                pid: 4,
                visible_area: 0,
            },
        ];
        for order in [children, [children[2], children[1], children[0]]] {
            let chosen = resolve_child(1, order.into(), |pid| Some(format!("{pid}.exe").into()));
            assert_eq!(chosen, Some((3, PathBuf::from("3.exe"))));
        }
    }

    #[test]
    fn resolve_each_pid_once_and_fall_back_when_all_fail() {
        let mut lookups = Vec::new();
        let children = [
            (9, 200),
            (5, 0),
            (2, 100),
            (3, 150),
            (2, 200),
            (0, 800),
            (1, 900),
        ]
        .into_iter()
        .map(|(pid, visible_area)| FrameChild { pid, visible_area })
        .collect();
        let chosen = resolve_child(1, children, |pid| {
            lookups.push(pid);
            None
        });
        assert_eq!(chosen, None);
        assert_eq!(lookups, [2, 9, 3]);
    }
}
