//! Explicit offline maintenance for trusted local databases.
use anyhow::{ensure, Result};
use screentime_probe::{IconProbe, WindowsIconProbe};
use screentime_storage::Storage;
use std::path::Path;
pub(crate) fn populate(path: &Path) -> Result<()> {
    ensure!(
        path.is_file() && path.metadata()?.len() > 0,
        "expected an existing tracker database"
    );
    let _lock = crate::track::lock_tracker(path)?;
    let mut storage = Storage::open(path)?;
    let missing = storage.missing_icons()?;
    let mut added = 0;
    for id in &missing {
        if let Some(icon) = WindowsIconProbe.icon(Path::new(id.as_str())) {
            storage.save_icon(id, &icon)?;
            added += 1;
        }
    }
    println!("{added} added, {} unavailable", missing.len() - added);
    Ok(())
}
