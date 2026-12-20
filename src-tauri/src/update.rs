//! Keeps the installed overlay up to date with the latest GitHub release.
//!
//! An update is downloaded in the background and installed while nobody needs
//! the overlay: Star Citizen is closed and the overlay out of sight. A desktop
//! notification, the main window and the tray offer to install it right away. The updater plugin only accepts
//! installers signed with the project's key (`plugins.updater` in tauri.conf.json).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Notify;

use crate::{inspector, startup, sync, telemetry, window};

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
    /// The last look that reached GitHub.
    checked: Option<DateTime<Utc>>,
}

impl Status {
    fn becomes(&mut self, state: State, version: Option<String>) {
        self.state = state;
        self.version = version;
        self.error = None;
    }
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
#[serde(default)]
struct Attempt {
    version: String,
    at: DateTime<Utc>,
    /// The last version announced with a notification: one for each is enough.
    notified: String,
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
    let ready = status.version.as_deref().filter(|_| status.state == State::Ready);
    crate::update_tray_update(app, ready);
    let _ = app.emit("update-status", status);
}

/// Builds run from the source tree have no uninstaller next to them.
#[cfg(windows)]
fn installed() -> bool {
    !cfg!(debug_assertions)
        && std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").exists())
}

/// Only the AppImage replaces itself; the packages are up to the package manager.
#[cfg(target_os = "linux")]
fn installed() -> bool {
    !cfg!(debug_assertions) && std::env::var_os("APPIMAGE").is_some()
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
        set(app, |i| i.status.becomes(State::Checking, None));
    }
    let updater = app.updater_builder().timeout(TIMEOUT).build().map_err(|e| e.to_string())?;
    let found = updater.check().await.map_err(|e| e.to_string())?;
    set(app, |i| i.status.checked = Some(Utc::now()));
    let Some(update) = found.filter(|u| have.as_ref() != Some(&u.version)) else {
        if have.is_none() {
            set(app, |i| i.status.state = State::Idle);
        }
        return Ok(());
    };
    if have.is_none() {
        set(app, |i| i.status.becomes(State::Downloading, Some(update.version.clone())));
    }
    let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    let version = update.version.clone();
    set(app, |i| {
        // Not while the older one is being installed.
        if i.status.state != State::Installing {
            i.status.becomes(State::Ready, Some(update.version.clone()));
            i.ready = Some((update, Arc::new(bytes)));
        }
    });
    announce(app, &version);
    Ok(())
}

fn note_file(app: &AppHandle) -> Option<std::path::PathBuf> {
    sync::file(app, false, "update.json")
}

/// Whether the note is safely on disk.
fn save_note(app: &AppHandle, note: &Attempt) -> bool {
    note_file(app).zip(serde_json::to_vec(note).ok()).is_some_and(|(p, json)| std::fs::write(p, json).is_ok())
}

/// A desktop notification, once per version. Desktops hold it back while a game
/// fills the screen and keep it in their notification center.
fn announce(app: &AppHandle, version: &str) {
    let mut note: Attempt = sync::load(note_file(app));
    if note.notified == version {
        return;
    }
    let when = if telemetry::game_running() {
        "It installs by itself after you close Star Citizen."
    } else {
        "It installs by itself while you aren't using the overlay."
    };
    match notify(app, &format!("Fleetyards Overlay {version} is ready"), when) {
        Ok(()) => {
            note.notified = version.to_string();
            save_note(app, &note);
        }
        Err(e) => eprintln!("[update] notification: {e}"),
    }
}

/// Answers a click on the notification.
fn chosen(app: &AppHandle, action: Option<&str>) {
    match action {
        Some("install") => update_install(app.clone()),
        _ => window::open(app, Some("updates")),
    }
}

#[cfg(windows)]
fn notify(app: &AppHandle, title: &str, text: &str) -> Result<(), String> {
    let handle = app.clone();
    // The installer puts a shortcut with this ID into the start menu, which
    // gives the notification its name and icon.
    tauri_winrt_notification::Toast::new(&app.config().identifier)
        .title(title)
        .text1(text)
        .add_button("Update now", "install")
        .add_button("What's new", "notes")
        .on_activated(move |action| {
            chosen(&handle, action.as_deref());
            Ok(())
        })
        .show()
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn notify(app: &AppHandle, title: &str, text: &str) -> Result<(), String> {
    let mut note = notify_rust::Notification::new();
    note.appname("Fleetyards Overlay").summary(title).body(text);
    note.action("default", "Open").action("install", "Update now").action("notes", "What's new");
    let app = app.clone();
    // Both calls wait, and not for the async runtime's threads.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || match note.show() {
        Ok(shown) => {
            let _ = tx.send(Ok(()));
            shown.wait_for_action(|action| {
                if action != "__closed" {
                    chosen(&app, Some(action));
                }
            });
        }
        Err(e) => {
            let _ = tx.send(Err(e.to_string()));
        }
    });
    rx.recv_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?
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
        let note: Attempt = sync::load(note_file(&app));
        if note.blocks(&version, Utc::now()) {
            continue;
        }
        // Without this note a failing installer could loop, so no note, no update.
        if save_note(&app, &Attempt { version, at: Utc::now(), ..note }) {
            install(&app, true);
        }
    }
}

async fn in_use(app: &AppHandle) -> bool {
    let visible = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(true));
    visible || window::in_use(app) || inspector::busy() || sync::connecting(app).await || telemetry::game_running()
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

#[cfg(windows)]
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

/// Replaces the AppImage and becomes the new version.
#[cfg(target_os = "linux")]
fn run_installer(app: &AppHandle, update: &Update, bytes: &[u8], quiet: bool) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    update.install(bytes).map_err(|e| e.to_string())?;
    let program = std::env::var_os("APPIMAGE").ok_or("the AppImage is gone")?;
    let mut next = std::process::Command::new(program);
    if quiet {
        next.arg(startup::QUIET);
    }
    // The same process goes on, so there are never two overlays.
    app.cleanup_before_exit();
    Err(format!("updated, but could not restart: {}", next.exec()))
}

/// Looks for an update now.
#[tauri::command]
pub fn update_check(app: AppHandle) {
    app.state::<Updates>().wake.notify_one();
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
        let tried = Attempt { version: "0.3.0".into(), at: now - TimeDelta::hours(2), ..Default::default() };
        assert!(tried.blocks("0.3.0", now));
        assert!(!tried.blocks("0.3.1", now));
        assert!(!tried.blocks("0.3.0", now + TimeDelta::days(1)));
        assert!(!Attempt::default().blocks("0.3.0", now));
    }

    #[test]
    fn reads_the_note_of_an_older_overlay() {
        let note: Attempt = serde_json::from_str(r#"{"version":"0.4.0","at":"2026-12-19T20:00:00Z"}"#).unwrap();
        assert_eq!((note.version.as_str(), note.notified.as_str()), ("0.4.0", ""));
    }
}
