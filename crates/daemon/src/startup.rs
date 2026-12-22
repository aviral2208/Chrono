//! Per-user opt-in sign-in registration.
use anyhow::{ensure, Context, Result};
use std::path::Path;
use windows::{
    core::{w, PCWSTR},
    Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Registry::*},
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Screentime");

#[derive(Debug, PartialEq, Eq)]
/// Comparison with the proposed per-user startup command.
pub enum State {
    /// No registration.
    Off,
    /// Exact match.
    On,
    /// A different command needs review.
    Stale,
}
/// Build the quoted startup command for the daemon.
pub fn command(exe: &Path, db: &Path, days: i64, bg: bool) -> Result<String> {
    command_with_idle(exe, db, days, 5, bg)
}
/// Build a sign-in command retaining the active idle timeout.
pub fn command_with_idle(exe: &Path, db: &Path, days: i64, idle: u64, bg: bool) -> Result<String> {
    ensure!((1..=120).contains(&idle), "invalid idle minutes");
    ensure!(
        exe.is_absolute() && db.is_absolute(),
        "absolute paths required"
    );
    let exe = exe.to_str().context("unsupported executable path")?;
    let db = db.to_str().context("unsupported database path")?;
    ensure!(!exe.contains('"') && !db.contains('"'), "invalid path");
    let suffix = if bg { " --track-background" } else { "" };
    let timeout = if idle == 5 {
        String::new()
    } else {
        format!(" --idle-minutes {idle}")
    };
    let value = format!("\"{exe}\" --db \"{db}\" --retention-days {days}{timeout}{suffix}");
    ensure!(
        value.encode_utf16().count() < 260,
        "startup command too long"
    );
    Ok(value)
}
/// Per-user command store.
pub trait Registration {
    /// Read the registered command.
    fn get(&self) -> Result<Option<String>>;
    /// Write or remove the command.
    fn put(&mut self, value: Option<&str>) -> Result<()>;
    /// Compare the current command.
    fn state(&self, cmd: &str) -> Result<State> {
        Ok(match self.get()? {
            None => State::Off,
            Some(s) if s == cmd => State::On,
            _ => State::Stale,
        })
    }
    /// Toggle the selected command after user interaction.
    fn toggle(&mut self, cmd: &str) -> Result<()> {
        let value = (self.state(cmd)? != State::On).then_some(cmd);
        self.put(value)
    }
}
/// Windows sign-in registry for the current user.
pub struct Registry;
impl Registration for Registry {
    fn get(&self) -> Result<Option<String>> {
        let mut buf = [0u16; 1024];
        let mut bytes = std::mem::size_of_val(&buf) as u32;
        // SAFETY: The buffer and its size in bytes are valid for this synchronous call.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        status.ok()?;
        Ok(Some(
            String::from_utf16(&buf[..bytes as usize / 2])?
                .trim_end_matches('\0')
                .to_owned(),
        ))
    }
    fn put(&mut self, value: Option<&str>) -> Result<()> {
        // SAFETY: Static key and name. The UTF-16 data includes its terminator and
        // remains allocated until the synchronous write to this user value returns.
        unsafe {
            if let Some(cmd) = value {
                let data: Vec<u16> = cmd.encode_utf16().chain([0]).collect();
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    RUN,
                    NAME,
                    REG_SZ.0,
                    Some(data.as_ptr().cast()),
                    (data.len() * 2) as u32,
                )
                .ok()?;
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME).ok()?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake(Option<String>);
    impl Registration for Fake {
        fn get(&self) -> Result<Option<String>> {
            Ok(self.0.clone())
        }
        fn put(&mut self, cmd: Option<&str>) -> Result<()> {
            self.0 = cmd.map(str::to_owned);
            Ok(())
        }
    }
    #[test]
    fn reversible_quoted_registration() {
        let mut r = Fake::default();
        let cmd = command(
            Path::new(r"C:\Test Space\daemon.exe"),
            Path::new(r"C:\My Data\db.sqlite"),
            12,
            true,
        )
        .unwrap();
        assert_eq!(
            cmd,
            r#""C:\Test Space\daemon.exe" --db "C:\My Data\db.sqlite" --retention-days 12 --track-background"#
        );
        assert_eq!(r.state(&cmd).unwrap(), State::Off);
        r.toggle(&cmd).unwrap();
        assert_eq!(r.state(&cmd).unwrap(), State::On);
        assert_eq!(r.state("moved").unwrap(), State::Stale);
        r.toggle(&cmd).unwrap();
        assert!(r.0.is_none());
    }
}
