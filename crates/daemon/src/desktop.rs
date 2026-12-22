//! Hidden top-level window for session and power broadcasts.
use super::tray::{Status, Tray, CALLBACK, RECREATE};
use std::sync::atomic::{AtomicU32, Ordering};
static TASKBAR: AtomicU32 = AtomicU32::new(0);
use anyhow::{ensure, Result};
use screentime_collector::runner::{Control, Reason};
use screentime_probe::session::{self, Event, SessionProbe, WindowsSession};
use std::sync::mpsc::Sender;
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::*},
        UI::WindowsAndMessaging::*,
    },
};
const HEALTH: u32 = WM_APP + 5;
const OPEN_UI: u32 = WM_APP + 7;
const SHOW_MENU: u32 = WM_APP + 6;
const CHANGE: u32 = WM_APP + 1;
const FINISHED: u32 = WM_APP + 2;
const CLASS: windows::core::PCWSTR = w!("Screentime.Events");

unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: The window manager supplies the HWND and message parameters.
    // Repost only scalar event codes to avoid holding references across callbacks.
    unsafe {
        match msg {
            // Shell notifications can arrive directly, bypassing GetMessageW.
            // Queue a distinct command so the popup runs outside the callback.
            CALLBACK => {
                if matches!(l.0 as u32, WM_RBUTTONUP | WM_LBUTTONUP) {
                    let _ = PostMessageW(
                        Some(hwnd),
                        if l.0 as u32 == WM_LBUTTONUP {
                            OPEN_UI
                        } else {
                            SHOW_MENU
                        },
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
                LRESULT(0)
            }
            code if code != 0 && code == TASKBAR.load(Ordering::Relaxed) => {
                let _ = PostMessageW(Some(hwnd), RECREATE, WPARAM(0), LPARAM(0));
                LRESULT(0)
            }
            WM_QUERYENDSESSION => LRESULT(1),
            WM_CLOSE | WM_ENDSESSION if msg == WM_CLOSE || w.0 != 0 => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_WTSSESSION_CHANGE | WM_POWERBROADCAST => {
                let _ = PostMessageW(
                    Some(hwnd),
                    CHANGE,
                    WPARAM(msg as usize),
                    LPARAM(w.0 as isize),
                );
                LRESULT(1)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
fn command(e: Event) -> Control {
    match e {
        Event::Locked(b) => Control::Set(Reason::Locked, b),
        Event::Disconnected(b) => Control::Set(Reason::Disconnected, b),
        Event::Sleep(b) => Control::Set(Reason::Sleep, b),
    }
}
pub(crate) struct Desktop {
    hwnd: HWND,
    tray: Option<Tray>,
    status: Status,
    key: HSTRING,
}
/// Wakes the event loop on worker exit, including panic unwinding.
pub(crate) struct Completion(usize);
impl Drop for Completion {
    fn drop(&mut self) {
        // SAFETY: The coordinator retains its window until worker join. No pointer payload.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as *mut _)), FINISHED, WPARAM(0), LPARAM(0));
        }
    }
}
impl Desktop {
    pub(crate) fn open(
        tx: &Sender<Control>,
        no_tray: bool,
        folder: std::path::PathBuf,
        days: i64,
        background: bool,
        paused: bool,
        idle: u64,
    ) -> Result<Self> {
        // SAFETY: Static class name and callback, no create parameters, same-thread
        // lifetime for registration, dispatch and destruction.
        let mut window = unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let wc = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(dispatch),
                lpszClassName: CLASS,
                ..Default::default()
            };
            ensure!(RegisterClassW(&wc) != 0, "cannot register desktop events");
            let title = HSTRING::from(format!("Screentime.{}", std::process::id()));
            let hwnd = CreateWindowExW(
                Default::default(),
                CLASS,
                &title,
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?;
            TASKBAR.store(
                RegisterWindowMessageW(w!("TaskbarCreated")),
                Ordering::Relaxed,
            );
            let window = Self {
                hwnd,
                tray: None,
                status: Status::default(),
                key: screentime_daemon::key(&folder)?,
            };
            SetPropW(
                hwnd,
                screentime_daemon::RETENTION,
                Some(HANDLE(days as *mut _)),
            )?;
            SetPropW(hwnd, screentime_daemon::IDLE, Some(HANDLE(idle as *mut _)))?;
            WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION)?;
            window
        };
        window.status.background = background;
        if paused {
            window.status.send(tx, Control::Set(Reason::Manual, true))?;
        }
        for e in WindowsSession.current()? {
            window.status.send(tx, command(e))?;
        }
        if !no_tray {
            window.tray = Some(Tray::add(window.hwnd, folder, days, idle, &window.status)?);
        }
        Ok(window)
    }
    pub(crate) fn health(&self) -> impl Fn(bool) + Send + 'static {
        let hwnd = self.hwnd.0 as usize;
        move |failed| {
            // SAFETY: The coordinator holds the window until the worker is joined.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd as *mut _)),
                    HEALTH,
                    WPARAM(usize::from(failed)),
                    LPARAM(0),
                );
            }
        }
    }
    pub(crate) fn completion(&self) -> Completion {
        Completion(self.hwnd.0 as usize)
    }
    pub(crate) fn pump(&mut self, tx: &Sender<Control>) -> Result<()> {
        let mut msg = MSG::default();
        let mut published = 0;
        loop {
            let flags = self.status.flags();
            if flags != published {
                // SAFETY: Store scalar state on our own HWND. Remove before destruction.
                unsafe {
                    SetPropW(self.hwnd, &self.key, Some(HANDLE(flags as *mut _)))?;
                }
                published = flags;
            }
            // SAFETY: The MSG out-parameter is live for the duration of the blocking call.
            match unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 {
                -1 => anyhow::bail!("desktop message loop failed"),
                0 => return Ok(()),
                _ => {}
            }
            match msg.message {
                screentime_daemon::CONFIGURE if msg.hwnd == self.hwnd => {
                    let on = msg.lParam.0 != 0;
                    let cmd = match msg.wParam.0 {
                        screentime_daemon::PAUSED => Control::Set(Reason::Manual, on),
                        screentime_daemon::BACKGROUND => Control::Background(on),
                        _ => continue,
                    };
                    self.status.send(tx, cmd)?;
                    if let Some(tray) = &mut self.tray {
                        tray.update(&self.status, false)?;
                    }
                }
                HEALTH => {
                    self.status.storage_failed = msg.wParam.0 != 0;
                    if let Some(t) = &mut self.tray {
                        t.update(&self.status, false)?;
                    }
                }
                RECREATE => {
                    if let Some(t) = &mut self.tray {
                        t.update(&self.status, true)?;
                    }
                }
                OPEN_UI => {
                    if let Some(t) = &self.tray {
                        t.open_dashboard();
                    }
                }
                SHOW_MENU => {
                    if let Some(t) = &mut self.tray {
                        if t.popup(&mut self.status, tx)? {
                            return Ok(());
                        }
                    }
                }
                FINISHED => return Ok(()),
                CHANGE => {
                    if let Some(e) = session::decode(msg.wParam.0 as u32, msg.lParam.0 as u32) {
                        self.status.send(tx, command(e))?;
                        if matches!(e, Event::Disconnected(false) | Event::Sleep(false)) {
                            for status in WindowsSession.current()? {
                                self.status.send(tx, command(status))?;
                            }
                        }
                        if let Some(t) = &mut self.tray {
                            t.update(&self.status, false)?;
                        }
                    }
                }
                _ => {
                    // SAFETY: Dispatch only messages returned by GetMessageW on this thread.
                    unsafe {
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        self.tray.take();
        // SAFETY: The window is owned by this thread until teardown.
        unsafe {
            let _ = WTSUnRegisterSessionNotification(self.hwnd);
            let _ = RemovePropW(self.hwnd, &self.key);
            let _ = RemovePropW(self.hwnd, screentime_daemon::RETENTION);
            let _ = RemovePropW(self.hwnd, screentime_daemon::IDLE);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_survives_unlock() {
        let mut state = super::super::tray::Status::default();
        let (tx, rx) = std::sync::mpsc::channel();
        for cmd in [
            Control::Set(Reason::Manual, true),
            command(Event::Locked(true)),
            command(Event::Locked(false)),
            Control::Background(true),
        ] {
            state.send(&tx, cmd).unwrap();
        }
        assert_eq!(state.text(), "Paused");
        assert!(state.background);
        assert_eq!(rx.try_iter().count(), 4);
        state
            .send(&tx, Control::Set(Reason::Manual, false))
            .unwrap();
        assert_eq!(state.text(), "Tracking");
        state.storage_failed = true;
        assert_eq!(state.text(), "Storage error - retrying");
        state.storage_failed = false;
        assert_eq!(state.text(), "Tracking");
    }
}
