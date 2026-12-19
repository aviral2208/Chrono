//! Decode Windows broadcasts without sampling desktop activity.
use windows::Win32::{System::RemoteDesktop::*, UI::WindowsAndMessaging::*};

/// Independent desktop transitions.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Event {
    /// Workstation lock status.
    Locked(bool),
    /// Connection status.
    Disconnected(bool),
    /// System suspension.
    Sleep(bool),
}
/// Interpret WTS and power broadcasts. Ignore unrelated notifications.
pub fn decode(message: u32, code: u32) -> Option<Event> {
    use Event::*;
    match (message, code) {
        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => Some(Locked(true)),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK) => Some(Locked(false)),
        (WM_WTSSESSION_CHANGE, WTS_REMOTE_CONNECT | WTS_CONSOLE_CONNECT) => {
            Some(Disconnected(false))
        }
        (WM_WTSSESSION_CHANGE, WTS_REMOTE_DISCONNECT | WTS_CONSOLE_DISCONNECT) => {
            Some(Disconnected(true))
        }
        (WM_POWERBROADCAST, PBT_APMSUSPEND) => Some(Sleep(true)),
        (
            WM_POWERBROADCAST,
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL,
        ) => Some(Sleep(false)),
        _ => None,
    }
}

/// Initial status for a daemon that starts while a session is unavailable.
pub trait SessionProbe {
    /// Return lock and connection state, or fail closed if unavailable.
    fn current(&self) -> Result<[Event; 2], crate::ProbeError>;
}
/// Windows 10 and later session state probe.
pub struct WindowsSession;
impl SessionProbe for WindowsSession {
    fn current(&self) -> Result<[Event; 2], crate::ProbeError> {
        let mut buffer = windows::core::PWSTR::null();
        let mut size = 0;
        // SAFETY: WTS allocates the returned structure. Check the size and union
        // discriminator, copy flags only, and release the allocation before return.
        unsafe {
            WTSQuerySessionInformationW(
                None,
                WTS_CURRENT_SESSION,
                WTSSessionInfoEx,
                &mut buffer,
                &mut size,
            )
            .map_err(|e| crate::ProbeError::Platform(e.to_string()))?;
            let data = buffer.0.cast::<WTSINFOEXW>();
            let result = if !data.is_null()
                && size as usize >= std::mem::size_of::<WTSINFOEXW>()
                && (*data).Level == 1
            {
                let state = &(*data).Data.WTSInfoExLevel1;
                Ok([
                    Event::Locked(state.SessionFlags != WTS_SESSIONSTATE_UNLOCK as i32),
                    Event::Disconnected(state.SessionState == WTSDisconnected),
                ])
            } else {
                Err(crate::ProbeError::Platform("invalid session data".into()))
            };
            if !data.is_null() {
                WTSFreeMemory(data.cast())
            }
            result
        }
    }
}
