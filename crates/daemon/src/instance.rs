//! Session-local dashboard activation. Signals carry no executable paths or pointers.
use std::{
    hash::{Hash, Hasher},
    path::Path,
};
use windows::{
    core::HSTRING,
    Win32::{Foundation::*, System::Threading::*},
};

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: Each successful Create/Open call transfers one handle to this guard.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Requests available to a second dashboard invocation and the tray.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Bring the dashboard to the foreground.
    Open,
    /// Enable the managed widget.
    Widget,
    /// Show the managed widget above other windows.
    Top,
    /// Close the dashboard and widget on tray exit.
    Quit,
}
const REQUESTS: [Request; 4] = [Request::Open, Request::Widget, Request::Top, Request::Quit];

fn prefix(path: &Path, demo: bool) -> std::io::Result<String> {
    let full = std::path::absolute(path)?;
    let canonical = full.canonicalize().or_else(|_| -> std::io::Result<_> {
        let parent = full.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
        Ok(parent
            .canonicalize()?
            .join(full.file_name().ok_or(std::io::ErrorKind::InvalidInput)?))
    })?;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    canonical.hash(&mut hash);
    demo.hash(&mut hash);
    Ok(format!("Local\\Chrono.UI.{:016x}", hash.finish()))
}

fn name(prefix: &str, request: Request) -> HSTRING {
    HSTRING::from(format!("{prefix}.{}", request as usize))
}

/// Signal an existing live UI from the Windows tray.
pub fn signal(path: &Path, request: Request) -> anyhow::Result<bool> {
    let prefix = prefix(path, false)?;
    // SAFETY: Session-local named auto-reset event, released after signaling.
    unsafe {
        match OpenEventW(EVENT_MODIFY_STATE, false, &name(&prefix, request)) {
            Ok(h) => {
                let event = Handle(h);
                SetEvent(event.0)?;
                Ok(true)
            }
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(false),
            Err(e) => Err(e.into()),
        }
    }
}

/// Retain on the acquiring UI thread until all its windows have closed.
pub struct Instance {
    owner: Handle,
    events: Vec<(Request, Handle)>,
}
impl Instance {
    /// Create signals first so even a simultaneous launch can activate the winner.
    pub fn acquire(path: &Path, demo: bool, request: Request) -> anyhow::Result<Option<Self>> {
        let prefix = prefix(path, demo)?;
        let mut events = Vec::new();
        // SAFETY: Names are valid for these synchronous calls. No inheritable handles.
        unsafe {
            for kind in REQUESTS {
                let event = Handle(CreateEventW(None, false, false, &name(&prefix, kind))?);
                events.push((kind, event));
            }
            let owner = Handle(CreateMutexW(None, false, &HSTRING::from(prefix))?);
            match WaitForSingleObject(owner.0, 0) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(Self { owner, events })),
                WAIT_TIMEOUT => {
                    SetEvent(events[request as usize].1 .0)?;
                    Ok(None)
                }
                _ => Err(windows::core::Error::from_thread().into()),
            }
        }
    }
    /// Nonblocking check from the UI thread.
    pub fn take(&self) -> Option<Request> {
        self.events.iter().rev().find_map(|(request, event)| {
            // SAFETY: The event remains open for the lifetime of the guard.
            (unsafe { WaitForSingleObject(event.0, 0) } == WAIT_OBJECT_0).then_some(*request)
        })
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: Only the winning thread constructs the guard and releases the mutex.
        unsafe {
            let _ = ReleaseMutex(self.owner.0);
        }
    }
}
