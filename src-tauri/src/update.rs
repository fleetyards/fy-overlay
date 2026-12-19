//! Keeps the installed overlay up to date with the latest GitHub release.
//!
//! An update is downloaded in the background and installed while nobody needs
//! the overlay: Star Citizen is closed and the overlay out of sight. The tray
//! and the footer offer to install it right away. The updater plugin only accepts
//! installers signed with the project's key (`plugins.updater` in tauri.conf.json).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Notify;

use crate::{inspector, startup, sync, telemetry};

const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// After a failed check or download, e.g. without a connection yet.
const RETRY_AFTER: Duration = Duration::from_secs(15 * 60);
const FIRST_CHECK: Duration = Duration::from_secs(10);
const TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// The overlay has to be unused for `IDLE_POLLS` looks in a row.
const IDLE_POLL: Duration = Duration::from_secs(10);
const IDLE_POLLS: u32 = 6;

#[derive(Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum State {
    /// Not an installed overlay, so there is nothing to update.
    #[default]
    Off,
    Idle,
    Checking,
    Downloading,
    Ready,
    Installing,
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    state: State,
    version: Option<String>,
    error: Option<String>,
}

#[derive(Default)]
struct Inner {
    status: Status,
    ready: Option<(Update, Arc<Vec<u8>>)>,
}

#[derive(Default)]
struct Updates {
    inner: Mutex<Inner>,
    /// The user asked for a check.
    wake: Notify,
}

/// The last update installed without asking. Should an installer ever fail to
/// replace the overlay, this keeps it from restarting over and over.
#[derive(Default, Serialize, Deserialize)]
struct Attempt {
    version: String,
    at: DateTime<Utc>,
}

impl Attempt {
    fn blocks(&self, version: &str, now: DateTime<Utc>) -> bool {
        self.version == version && now - self.at < TimeDelta::days(1)
    }
}

fn set(app: &AppHandle, f: impl FnOnce(&mut Inner)) {
    let Some(updates) = app.try_state::<Updates>() else { return };
    let status = {
        let mut inner = updates.inner.lock().unwrap();
        f(&mut inner);
        inner.status.clone()
    };
    let current = &app.package_info().version;
    let version = status.version.as_deref().unwrap_or_default();
    let (text, enabled) = match status.state {
        State::Off => (format!("Version {current}"), false),
        State::Idle if status.error.is_some() => ("Update failed, try again".to_string(), true),
        State::Idle => (format!("Check for updates ({current})"), true),
        State::Checking => ("Checking for updates…".to_string(), false),
        State::Downloading => (format!("Downloading {version}…"), false),
        State::Ready => (format!("Update to {version} now"), true),
        State::Installing => (format!("Updating to {version}…"), false),
    };
    crate::update_tray_update(app, &text, enabled);
    let _ = app.emit("update-status", status);
}

/// Builds run from the source tree have no uninstaller next to them.
fn installed() -> bool {
    !cfg!(debug_assertions)
        && std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").exists())
}

pub fn start(app: &AppHandle) {
    app.manage(Updates::default());
    if !installed() {
        return set(app, |_| {});
    }
    set(app, |i| i.status.state = State::Idle);
    tauri::async_runtime::spawn(look(app.clone()));
    tauri::async_runtime::spawn(install_when_idle(app.clone()));
}

/// Looks for updates and downloads them, forever.
async fn look(app: AppHandle) {
    let updates = app.state::<Updates>();
    let mut wait = FIRST_CHECK;
    loop {
        let _ = tokio::time::timeout(wait, updates.wake.notified()).await;
        wait = match fetch(&app).await {
            Ok(()) => CHECK_EVERY,
            Err(e) => {
                eprintln!("[update] {e}");
                set(&app, |i| {
                    // An update downloaded earlier stays installable.
                    i.status.state = if i.ready.is_some() { State::Ready } else { State::Idle };
                    i.status.version = i.ready.as_ref().map(|(u, _)| u.version.clone());
                    i.status.error = Some(e);
                });
                RETRY_AFTER
            }
        };
    }
}

async fn fetch(app: &AppHandle) -> Result<(), String> {
    let have = {
        let updates = app.state::<Updates>();
        let inner = updates.inner.lock().unwrap();
        if inner.status.state == State::Installing {
            return Ok(());
        }
        inner.ready.as_ref().map(|(u, _)| u.version.clone())
    };
    // With an update waiting, look for a newer one without hiding the offer.
    if have.is_none() {
        set(app, |i| i.status = Status { state: State::Checking, ..Default::default() });
    }
    let updater = app.updater_builder().timeout(TIMEOUT).build().map_err(|e| e.to_string())?;
    let found = updater.check().await.map_err(|e| e.to_string())?;
    let Some(update) = found.filter(|u| have.as_ref() != Some(&u.version)) else {
        if have.is_none() {
            set(app, |i| i.status.state = State::Idle);
        }
        return Ok(());
    };
    if have.is_none() {
        set(app, |i| i.status = Status { state: State::Downloading, version: Some(update.version.clone()), error: None });
    }
    let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    set(app, |i| {
        // Not while the older one is being installed.
        if i.status.state != State::Installing {
            i.status = Status { state: State::Ready, version: Some(update.version.clone()), error: None };
            i.ready = Some((update, Arc::new(bytes)));
        }
    });
    Ok(())
}

async fn install_when_idle(app: AppHandle) {
    let mut idle = 0;
    loop {
        tokio::time::sleep(IDLE_POLL).await;
        let ready = {
            let updates = app.state::<Updates>();
            let inner = updates.inner.lock().unwrap();
            (inner.status.state == State::Ready).then(|| inner.status.version.clone()).flatten()
        };
        let Some(version) = ready else {
            idle = 0;
            continue;
        };
        idle = if in_use(&app).await { 0 } else { idle + 1 };
        if idle < IDLE_POLLS {
            continue;
        }
        idle = 0;
        let path = || sync::file(&app, false, "update.json");
        if sync::load::<Attempt>(path()).blocks(&version, Utc::now()) {
            continue;
        }
        // Without this note a failing installer could loop, so no note, no update.
        let noted = path().zip(serde_json::to_vec(&Attempt { version, at: Utc::now() }).ok());
        if noted.is_some_and(|(p, json)| std::fs::write(p, json).is_ok()) {
            install(&app, true);
        }
    }
}

async fn in_use(app: &AppHandle) -> bool {
    let visible = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(true));
    visible || inspector::busy() || sync::connecting(app).await || telemetry::game_running()
}

/// Ends the overlay and starts the installer, which starts the new version.
/// Only returns if that fails.
fn install(app: &AppHandle, quiet: bool) {
    let mut ready = None;
    set(app, |i| {
        if i.status.state == State::Ready {
            ready = i.ready.clone();
            i.status.state = State::Installing;
            i.status.error = None;
        }
    });
    let Some((update, bytes)) = ready else { return };
    if let Err(e) = run_installer(app, &update, &bytes, quiet) {
        eprintln!("[update] {e}");
        set(app, |i| {
            i.status.state = State::Ready;
            i.status.error = Some(e);
        });
    }
}

fn run_installer(app: &AppHandle, update: &Update, bytes: &[u8], quiet: bool) -> Result<(), String> {
    // The plugin would pass on this run's arguments. Whether the overlay opens
    // afterwards depends on who asked for the update instead.
    let mut args = vec!["/R", "/ARGS"];
    if quiet {
        args.push(startup::QUIET);
    }
    let update = app
        .updater_builder()
        .restart_after_install(false)
        .installer_args(args)
        .build()
        .and_then(|u| u.restore_update(update.raw_json.clone()))
        .map_err(|e| e.to_string())?
        .ok_or("this update is already installed")?;
    update.install(bytes).map_err(|e| e.to_string())
}

/// The tray entry: installs a downloaded update, otherwise looks for one.
pub fn clicked(app: &AppHandle) {
    let updates = app.state::<Updates>();
    let ready = updates.inner.lock().unwrap().status.state == State::Ready;
    if ready {
        update_install(app.clone());
    } else {
        updates.wake.notify_one();
    }
}

#[tauri::command]
pub fn update_status(app: AppHandle) -> Status {
    app.try_state::<Updates>().map(|u| u.inner.lock().unwrap().status.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn update_install(app: AppHandle) {
    // Verifying and writing the installer takes a moment; don't block the window.
    std::thread::spawn(move || install(&app, false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_the_same_version_only_after_a_day() {
        let now = Utc::now();
        let tried = Attempt { version: "0.3.0".into(), at: now - TimeDelta::hours(2) };
        assert!(tried.blocks("0.3.0", now));
        assert!(!tried.blocks("0.3.1", now));
        assert!(!tried.blocks("0.3.0", now + TimeDelta::days(1)));
        assert!(!Attempt::default().blocks("0.3.0", now));
    }
}
