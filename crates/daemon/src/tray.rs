//! Native tray surface, accessed only by the event thread.
use anyhow::{ensure, Result};
use screentime_collector::runner::{Control, Reason};
use screentime_daemon::instance::{self, Request};
use screentime_daemon::startup::{self, Registration, Registry, State};
use std::{collections::HashSet, path::PathBuf, sync::mpsc::Sender};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
pub(crate) const CALLBACK: u32 = WM_APP + 3;
pub(crate) const RECREATE: u32 = WM_APP + 4;

#[derive(Default)]
pub(crate) struct Status {
    blocks: HashSet<Reason>,
    pub(crate) background: bool,
    pub(crate) storage_failed: bool,
}
impl Status {
    pub(crate) fn send(&mut self, tx: &Sender<Control>, cmd: Control) -> Result<()> {
        tx.send(cmd)?;
        match cmd {
            Control::Set(reason, true) => {
                self.blocks.insert(reason);
            }
            Control::Set(reason, false) => {
                self.blocks.remove(&reason);
            }
            Control::Background(on) => self.background = on,
            _ => {}
        }
        Ok(())
    }
    pub(crate) fn flags(&self) -> usize {
        use screentime_daemon::*;
        let mut bits = 1;
        if self.blocks.contains(&Reason::Manual) {
            bits |= PAUSED;
        }
        if self.background {
            bits |= BACKGROUND;
        }
        if self.blocks.iter().any(|b| *b != Reason::Manual) {
            bits |= SUSPENDED;
        }
        if self.storage_failed {
            bits |= RETRY;
        }
        bits
    }
    pub(crate) fn text(&self) -> &'static str {
        if self.storage_failed {
            return "Storage error - retrying";
        }
        if self.blocks.contains(&Reason::Manual) {
            "Paused"
        } else if self.blocks.is_empty() {
            "Tracking"
        } else {
            "Suspended"
        }
    }
}
pub(crate) struct Tray {
    data: NOTIFYICONDATAW,
    folder: PathBuf,
    db: PathBuf,
    days: i64,
    idle: u64,
}
impl Tray {
    pub(crate) fn add(
        hwnd: HWND,
        db: PathBuf,
        days: i64,
        idle: u64,
        status: &Status,
    ) -> Result<Self> {
        #[repr(align(4))]
        struct IconBytes<const N: usize>([u8; N]);
        static PNG: IconBytes<{ include_bytes!(concat!(env!("OUT_DIR"), "/chrono.png")).len() }> =
            IconBytes(*include_bytes!(concat!(env!("OUT_DIR"), "/chrono.png")));
        // SAFETY: The PNG resource is DWORD-aligned and retained through decoding.
        let icon = unsafe {
            CreateIconFromResourceEx(
                &PNG.0,
                true,
                0x30000,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
            )?
        };
        let data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: CALLBACK,
            hIcon: icon,
            ..Default::default()
        };
        let folder = db
            .parent()
            .ok_or_else(|| anyhow::anyhow!("missing data folder"))?
            .to_owned();
        let mut tray = Self {
            data,
            folder,
            db,
            days,
            idle,
        };
        tray.update(status, true)?;
        Ok(tray)
    }
    pub(crate) fn update(&mut self, status: &Status, create: bool) -> Result<()> {
        self.data.szTip = [0; 128];
        for (slot, c) in self
            .data
            .szTip
            .iter_mut()
            .zip(format!("Chrono - {}", status.text()).encode_utf16())
        {
            *slot = c;
        }
        // SAFETY: The icon structure contains a live coordinator HWND and owned icon.
        let ok =
            unsafe { Shell_NotifyIconW(if create { NIM_ADD } else { NIM_MODIFY }, &self.data) };
        ensure!(ok.as_bool(), "notification icon unavailable");
        Ok(())
    }
    pub(crate) fn open_dashboard(&self) {
        if instance::signal(&self.db, Request::Open).unwrap_or(false) {
            return;
        }
        let launched = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe.with_file_name("screentime-app.exe"))
                .arg("--db")
                .arg(&self.db)
                .spawn()
        });
        if launched.is_err() {
            tracing::warn!("dashboard executable unavailable");
            // SAFETY: Live tray owner and static strings on the event thread.
            unsafe {
                MessageBoxW(
                    Some(self.data.hWnd),
                    windows::core::w!("Place screentime-app.exe beside the daemon."),
                    windows::core::w!("Chrono"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
    }
    pub(crate) fn popup(&mut self, state: &mut Status, tx: &Sender<Control>) -> Result<bool> {
        let cmd = startup::command_with_idle(
            &std::env::current_exe()?,
            &self.db,
            self.days,
            self.idle,
            state.background,
        );
        let registration = cmd.as_ref().ok().and_then(|v| Registry.state(v).ok());
        let paused = state.blocks.contains(&Reason::Manual);
        // SAFETY: Owned popup lives until TrackPopupMenu returns. Strings are copied by
        // AppendMenuW. The menu guard frees even partially constructed menus.
        let id = unsafe {
            let menu = Menu(CreatePopupMenu()?);
            let item =
                |id, flags, label: &str| AppendMenuW(menu.0, flags, id, &HSTRING::from(label));
            item(8, MF_STRING, "Open Chrono")?;
            item(0, MF_GRAYED, &format!("Chrono - {}", state.text()))?;
            item(
                1,
                MF_STRING,
                if paused {
                    "Resume tracking"
                } else {
                    "Pause tracking"
                },
            )?;
            item(
                2,
                if state.background {
                    MF_CHECKED
                } else {
                    MF_STRING
                },
                "Track background apps",
            )?;
            let (flag, label) = match registration {
                Some(State::Off) => (MF_STRING, "Start with Windows"),
                Some(State::On) => (MF_CHECKED, "Start with Windows"),
                Some(State::Stale) => (MF_STRING, "Update Windows startup command"),
                None => (MF_GRAYED, "Windows startup unavailable"),
            };
            item(6, flag, label)?;
            if registration == Some(State::Stale) {
                item(7, MF_STRING, "Remove old startup command")?;
            }
            item(3, MF_STRING, "Open data folder")?;
            item(4, MF_STRING, "Open logs folder")?;
            item(5, MF_STRING, "Quit Chrono")?;
            let mut pos = POINT::default();
            GetCursorPos(&mut pos)?;
            let _ = SetForegroundWindow(self.data.hWnd);
            let selected = TrackPopupMenu(
                menu.0,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pos.x,
                pos.y,
                None,
                self.data.hWnd,
                None,
            );
            let _ = PostMessageW(Some(self.data.hWnd), WM_NULL, WPARAM(0), LPARAM(0));
            selected.0
        };
        match id {
            1 => state.send(tx, Control::Set(Reason::Manual, !paused))?,
            2 => state.send(tx, Control::Background(!state.background))?,
            3 | 4 => {
                let path = if id == 3 {
                    self.folder.clone()
                } else {
                    self.folder.join("logs")
                };
                std::process::Command::new("explorer.exe")
                    .arg(path)
                    .spawn()?;
            }
            6 | 7 => {
                let result = if id == 7 {
                    Registry.put(None)
                } else {
                    cmd.and_then(|s| Registry.toggle(&s))
                };
                if result.is_err() {
                    // SAFETY: The owner window is live and both strings are static.
                    unsafe {
                        MessageBoxW(
                            Some(self.data.hWnd),
                            windows::core::w!("Could not update startup."),
                            windows::core::w!("Chrono"),
                            MB_OK | MB_ICONERROR,
                        );
                    }
                }
            }
            8 => self.open_dashboard(),
            5 => {
                let _ = instance::signal(&self.db, Request::Quit);
                return Ok(true);
            }
            _ => return Ok(false),
        }
        self.update(state, false)?;
        Ok(false)
    }
}
struct Menu(HMENU);
impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: Created by CreatePopupMenu and never transferred to a window.
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: The data and owner window remain live during deletion.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            let _ = DestroyIcon(self.data.hIcon);
        }
    }
}
