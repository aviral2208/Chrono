//! Per-database writer ownership.
use crate::StorageError;
use directories::ProjectDirs;
use std::path::{Path, PathBuf};

/// Per-user tracker path, shared by both entrypoints.
pub fn default_db_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("", "", "screentime") {
        dirs.data_local_dir().join("screentime.db")
    } else {
        PathBuf::from("screentime.db")
    }
}

/// Hold for the entire writer lifetime. Never unlink the lock while contenders exist.
pub fn lock_tracker(db_path: &Path) -> Result<std::fs::File, StorageError> {
    use std::fs::{self, File, TryLockError};
    if let Some(parent) = db_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let open = |p: &Path| {
        File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(p)
    };
    open(db_path)?;
    let mut path = fs::canonicalize(db_path)?.into_os_string();
    path.push(".lock");
    let lock = open(Path::new(&path))?;
    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(TryLockError::WouldBlock) => Err(StorageError::Busy(db_path.into())),
        Err(TryLockError::Error(err)) => Err(err.into()),
    }
}
