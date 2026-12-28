//! Optional release notifications. The browser owns all downloads.
mod http;
use crate::generated::{OverviewWindow, Updates};
use semver::Version;
use serde::{Deserialize, Serialize};
use slint::ComponentHandle;
use std::{fs, path::Path};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    automatic: bool,
    beta: bool,
    checked: i64,
    skipped: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
}

fn asset(v: &Version, portable: bool) -> String {
    let ext = if portable { "-portable.zip" } else { ".msi" };
    format!(
        "Chrono-{}.{}.{}-windows-x64{ext}",
        v.major, v.minor, v.patch
    )
}

fn latest(
    bytes: &[u8],
    beta: bool,
    portable: bool,
    current: &Version,
) -> anyhow::Result<Option<Version>> {
    let releases: Vec<Release> = serde_json::from_slice(bytes)?;
    Ok(releases
        .into_iter()
        .filter_map(|r| {
            let v = Version::parse(r.tag_name.strip_prefix('v')?).ok()?;
            let channel = v.pre.split('.').next()?;
            if r.draft
                || !v.build.is_empty()
                || (!beta && (r.prerelease || !v.pre.is_empty()))
                || !matches!(channel, "" | "beta" | "rc")
                || v <= *current
            {
                return None;
            }
            // MSI upgrades require a strictly increasing three-part numeric version.
            if !portable
                && (v.major, v.minor, v.patch) <= (current.major, current.minor, current.patch)
            {
                return None;
            }
            let name = asset(&v, portable);
            r.assets.iter().any(|a| a.name == name).then_some(v)
        })
        .max())
}

fn open(v: &Version, portable: bool, notes: bool) -> bool {
    use windows::{
        core::{w, HSTRING},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let path = if notes {
        format!("tag/v{v}")
    } else {
        format!("download/v{v}/{}", asset(v, portable))
    };
    let url = HSTRING::from(format!(
        "https://github.com/aviral2208/Chrono/releases/{path}"
    ));
    // Only a parsed version and generated file name enter the fixed HTTPS URL.
    unsafe { ShellExecuteW(None, w!("open"), &url, None, None, SW_SHOWNORMAL).0 as usize > 32 }
}

fn check(ui: &OverviewWindow, beta: bool, portable: bool, skip: String) {
    let u = ui.global::<Updates>();
    u.set_busy(true);
    u.set_prompt(false);
    u.set_available("".into());
    u.set_status("Checking GitHub…".into());
    let weak = ui.as_weak();
    let started = std::thread::Builder::new()
        .name("release-check".into())
        .spawn(move || {
            let result = http::releases().and_then(|bytes| {
                latest(
                    &bytes,
                    beta,
                    portable,
                    &Version::parse(env!("CARGO_PKG_VERSION"))?,
                )
            });
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let u = ui.global::<Updates>();
                u.set_busy(false);
                match result {
                    Ok(Some(v)) => {
                        let version = v.to_string();
                        u.set_prompt(skip != version);
                        u.set_status(format!("Chrono {version} available").into());
                        u.set_available(version.into());
                    }
                    Ok(None) => u.set_status("No newer compatible download found.".into()),
                    Err(_) => u.set_status("Could not check GitHub. Try again later.".into()),
                }
            });
        });
    if started.is_err() {
        u.set_busy(false);
        u.set_status("Unable to start update check.".into());
    }
}

pub fn install(ui: &OverviewWindow, db: &Path, widget: bool) {
    let mut file = db.as_os_str().to_owned();
    file.push(".updates.toml");
    let file = std::path::PathBuf::from(file);
    let portable = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("Data/screentime.db")))
        .is_some_and(|path| path == db);
    let prefs: Preferences = fs::read_to_string(&file)
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default();
    let u = ui.global::<Updates>();
    u.set_enabled(true);
    u.set_portable(portable);
    u.set_beta(prefs.beta);
    u.set_automatic(prefs.automatic);
    let now = chrono::Utc::now().timestamp();
    let due = prefs.automatic
        && !widget
        && (prefs.checked > now || now.saturating_sub(prefs.checked) >= 86400);
    u.set_status(
        if let Some(t) =
            chrono::DateTime::from_timestamp(prefs.checked, 0).filter(|_| prefs.checked > 0)
        {
            format!(
                "Last attempt: {}",
                t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M")
            )
            .into()
        } else {
            "Checks only run when requested or enabled.".into()
        },
    );
    let weak = ui.as_weak();
    let state = std::cell::RefCell::new(prefs);
    u.on_action(move |action| {
        let Some(ui) = weak.upgrade() else { return };
        let u = ui.global::<Updates>();
        if u.get_busy() {
            return;
        }
        let mut prefs = state.borrow_mut();
        match action.as_str() {
            "auto" => {
                prefs.automatic = !prefs.automatic;
                u.set_automatic(prefs.automatic);
            }
            "channel" => {
                prefs.beta = !prefs.beta;
                u.set_beta(prefs.beta);
                u.set_available("".into());
                u.set_prompt(false);
                u.set_status("Check for updates on this channel.".into());
                prefs.checked = 0;
            }
            "check" | "daily" => {
                prefs.checked = chrono::Utc::now().timestamp();
            }
            "skip" => {
                prefs.skipped = u.get_available().to_string();
                u.set_prompt(false);
                u.set_available("".into());
                u.set_status("Version skipped. Check manually to see it again.".into());
            }
            "download" | "notes" => {
                if let Ok(v) = Version::parse(&u.get_available()) {
                    if !open(&v, portable, action == "notes") {
                        ui.invoke_warn("Could not open the browser.".into());
                    } else if action == "download" {
                        u.set_prompt(false);
                    }
                }
                return;
            }
            _ => return,
        }
        if !toml::to_string(&*prefs).is_ok_and(|s| fs::write(&file, s).is_ok()) {
            ui.invoke_warn("Could not save update preferences.".into());
        }
        if matches!(action.as_str(), "check" | "daily") {
            check(
                &ui,
                prefs.beta,
                portable,
                if action == "daily" {
                    prefs.skipped.clone()
                } else {
                    String::new()
                },
            );
        }
    });
    if due {
        u.invoke_action("daily".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_channel_version_and_package() -> anyhow::Result<()> {
        let json=br#"[
          {"tag_name":"v9.0.0","draft":true,"prerelease":false,"assets":[{"name":"Chrono-9.0.0-windows-x64.msi"}]},
          {"tag_name":"v0.10.0-beta.2","draft":false,"prerelease":true,"assets":[{"name":"Chrono-0.10.0-windows-x64.msi"}]},
          {"tag_name":"v0.9.1","draft":false,"prerelease":false,"assets":[{"name":"Chrono-0.9.1-windows-x64-portable.zip"}]},
          {"tag_name":"v1.0.0","draft":false,"prerelease":false,"assets":[{"name":"other.exe"}]}
        ]"#;
        let current = Version::new(0, 9, 0);
        assert_eq!(latest(json, false, false, &current)?, None);
        assert_eq!(
            latest(json, true, false, &current)?,
            Some(Version::parse("0.10.0-beta.2")?)
        );
        assert_eq!(
            latest(json, false, true, &current)?,
            Some(Version::new(0, 9, 1))
        );
        assert_eq!(latest(json, true, true, &Version::new(0, 9, 1))?, None);
        assert!(latest(b"offline", false, false, &current).is_err());
        Ok(())
    }
}
