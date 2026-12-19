//! Opportunistic icon maintenance outside the sampling thread.
use screentime_core::{AppIcon, AppId};
use screentime_probe::{IconProbe, WindowsIconProbe};
use screentime_storage::Storage;
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};
fn resolve(
    probe: &impl IconProbe,
    path: &Path,
    cached: Option<i64>,
) -> (Option<i64>, Option<AppIcon>) {
    let rev = probe.revision(path);
    let icon = if rev.is_some() && rev != cached {
        probe.icon(path)
    } else {
        None
    };
    (rev, icon)
}
type Batch = Vec<(AppId, Option<i64>, Option<AppIcon>)>;
pub(crate) fn maintenance() -> impl FnMut(&mut Storage) + Send {
    let mut worker: Option<thread::JoinHandle<Batch>> = None;
    let mut next = Instant::now();
    move |db| {
        if worker.as_ref().is_some_and(|w| !w.is_finished()) {
            return;
        }
        if let Some(w) = worker.take() {
            match w.join() {
                Ok(rows) => {
                    for (id, rev, icon) in rows {
                        if db
                            .record_icon_check(
                                &id,
                                chrono::Utc::now().timestamp(),
                                rev,
                                icon.as_ref(),
                            )
                            .is_err()
                        {
                            tracing::warn!("icon update deferred");
                            break;
                        }
                    }
                }
                Err(_) => tracing::warn!("icon worker failed"),
            }
        }
        if Instant::now() < next {
            return;
        }
        next = Instant::now() + Duration::from_secs(60);
        let Ok(jobs) = db.icon_candidates(chrono::Utc::now().timestamp(), 4) else {
            tracing::warn!("icon lookup deferred");
            return;
        };
        if jobs.is_empty() {
            return;
        }
        worker = match thread::Builder::new().name("icons".into()).spawn(move || {
            jobs.into_iter()
                .map(|(id, old)| {
                    let (rev, icon) = resolve(&WindowsIconProbe, Path::new(id.as_str()), old);
                    (id, rev, icon)
                })
                .collect()
        }) {
            Ok(handle) => Some(handle),
            Err(_) => {
                tracing::warn!("icon worker unavailable");
                None
            }
        };
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_changed_icons_are_extracted() {
        struct Source;
        impl screentime_probe::IconProbe for Source {
            fn revision(&self, _: &std::path::Path) -> Option<i64> {
                Some(2)
            }
            fn icon(&self, _: &std::path::Path) -> Option<[u8; 4096]> {
                Some([12; 4096])
            }
        }
        assert!(resolve(&Source, "x".as_ref(), Some(2)).1.is_none());
        assert_eq!(resolve(&Source, "x".as_ref(), Some(1)).1.unwrap()[0], 12);
    }
}
