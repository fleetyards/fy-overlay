//! The overlay hotkey. How a key reaches the overlay while the game has the
//! focus differs: a low-level keyboard hook on Windows (hotkey/windows.rs), a
//! key grab and the desktop's shortcut portal on Linux (hotkey/linux.rs).
//!
//! The default is Insert: a single key without modifiers, because Ctrl, Shift
//! and Alt are all bound in game (crouch, sprint, free look), so holding one
//! for a chord already triggers the game action. Insert has no binding in
//! Star Citizen's defaultProfile.xml.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

#[cfg_attr(windows, path = "hotkey/windows.rs")]
#[cfg_attr(not(windows), path = "hotkey/linux.rs")]
mod sys;
#[cfg(windows)]
pub use sys::{is_foreground, take_focus};
#[cfg(target_os = "linux")]
pub use sys::*;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hotkey {
    /// Windows virtual-key code.
    pub vk: u32,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    /// Display name, e.g. "Insert" or "Ctrl + F10".
    pub label: String,
}

impl Default for Hotkey {
    fn default() -> Self {
        Hotkey { vk: 0x2D, ctrl: false, shift: false, alt: false, label: "Insert".into() }
    }
}

const CTRL: u32 = 1;
const SHIFT: u32 = 2;
const ALT: u32 = 4;

impl Hotkey {
    fn mods(&self) -> u32 {
        (self.ctrl as u32) * CTRL | (self.shift as u32) * SHIFT | (self.alt as u32) * ALT
    }
}

/// A held key repeats at least this often (the longest first delay Windows
/// offers is about a second). A press later than that is a new one, even if the
/// release in between never arrived.
const REPEAT_MS: u32 = 1200;

// Read by the hook callback, which must stay fast and lock free.
static VK: AtomicU32 = AtomicU32::new(0x2D);
static MODS: AtomicU32 = AtomicU32::new(0);
/// While the settings ask for a new key, the hook lets every key through.
static CAPTURING: AtomicBool = AtomicBool::new(false);
/// The hotkey is held; ignores auto-repeat and swallows the matching key-up.
static HELD: AtomicBool = AtomicBool::new(false);
/// The hook only signals this channel: Windows silently removes a low-level
/// hook whose callback is ever too slow, so the toggle runs elsewhere.
static PRESSED: OnceLock<Mutex<Sender<()>>> = OnceLock::new();
static CURRENT: Mutex<Option<Hotkey>> = Mutex::new(None);

fn settings_file(app: &AppHandle) -> Option<PathBuf> {
    crate::sync::file(app, true, "hotkey.json")
}

fn apply(key: &Hotkey) {
    VK.store(key.vk, Ordering::Relaxed);
    MODS.store(key.mods(), Ordering::Relaxed);
    *CURRENT.lock().unwrap() = Some(key.clone());
}

/// Opens or closes the quick search.
pub(crate) fn fire() {
    if let Some(tx) = PRESSED.get() {
        let _ = tx.lock().unwrap().send(());
    }
}

/// Sprinting, crouching or free look holds a modifier, which must not block the
/// hotkey in game. Elsewhere only the exact combination counts: Shift + Insert
/// pastes, for example.
fn matches(held: u32, wanted: u32, in_game: impl FnOnce() -> bool) -> bool {
    held == wanted || (held & wanted == wanted && in_game())
}

/// Whether a key-down is a press of its own and not the key repeating.
fn is_new_press(was_held: bool, last: u32, now: u32) -> bool {
    !was_held || now.wrapping_sub(last) > REPEAT_MS
}

/// Loads the saved hotkey and starts listening for it.
pub fn install(app: &AppHandle) {
    let key = settings_file(app)
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|s| serde_json::from_str::<Hotkey>(&s).ok())
        .unwrap_or_default();
    apply(&key);
    let (tx, rx) = channel();
    let _ = PRESSED.set(Mutex::new(tx));
    let main = app.clone();
    std::thread::spawn(move || {
        for () in rx {
            let handle = main.clone();
            let _ = main.run_on_main_thread(move || crate::toggle(&handle));
        }
    });
    sys::start(app);
}

pub fn label() -> String {
    CURRENT.lock().unwrap().clone().unwrap_or_default().label
}

#[tauri::command]
pub fn get_hotkey() -> Hotkey {
    CURRENT.lock().unwrap().clone().unwrap_or_default()
}

/// Pauses the hotkey while the settings record a new one.
#[tauri::command]
pub fn capture_hotkey(active: bool) {
    CAPTURING.store(active, Ordering::Relaxed);
}

#[tauri::command]
pub fn set_hotkey(app: AppHandle, hotkey: Hotkey) -> Result<Hotkey, String> {
    if hotkey.vk == 0 || hotkey.vk > 0xFE || !sys::supported(hotkey.vk) {
        return Err("unsupported key".into());
    }
    apply(&hotkey);
    sys::changed();
    CAPTURING.store(false, Ordering::Relaxed);
    if let Some(file) = settings_file(&app) {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(&file, serde_json::to_string_pretty(&hotkey).unwrap()).map_err(|e| e.to_string())?;
    }
    crate::update_tray_label(&app);
    let _ = app.emit("hotkey", &hotkey);
    Ok(hotkey)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_only_matter_outside_the_game() {
        assert!(matches(0, 0, || false));
        assert!(!matches(SHIFT, 0, || false));
        assert!(matches(SHIFT, 0, || true));
        assert!(matches(CTRL | SHIFT, CTRL, || true));
        // A wanted modifier that isn't held.
        assert!(!matches(SHIFT, CTRL, || true));
    }

    #[test]
    fn a_lost_release_does_not_swallow_the_next_press() {
        assert!(is_new_press(false, 0, 10));
        assert!(!is_new_press(true, 1000, 1030));
        assert!(!is_new_press(true, 1000, 2000));
        assert!(is_new_press(true, 1000, 2500));
        // The clock starts over after 49 days.
        assert!(!is_new_press(true, u32::MAX - 10, 20));
    }
}
