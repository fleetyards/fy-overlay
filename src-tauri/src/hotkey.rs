//! The overlay's hotkeys: one opens the quick search, one unlocks the vitals
//! HUD to move and size it, one marks a place, one does and asks for its name, one
//! marks the player's ship, one answers beacons. How a key reaches the overlay while the game has the
//! focus differs: a low-level keyboard hook on Windows (hotkey/windows.rs), a
//! key grab and the desktop's shortcut portal on Linux (hotkey/linux.rs).
//!
//! The default is Insert: a single key without modifiers, because Ctrl, Shift
//! and Alt are all bound in game (crouch, sprint, free look), so holding one
//! for a chord already triggers the game action. Insert has no binding in
//! Star Citizen's defaultProfile.xml. The HUD key defaults to Home, next to it.
//! The marker keys are below those two: End for a new marker, Delete for the
//! ship's. The game leaves Delete free and has End, like Home, only for the
//! advanced camera; Page Up and Page Down set the zeroing of a scope. Other
//! programs need both keys, so the marker keys only count in game.
//! The beacon key has no default, as it promises somebody help, and neither has
//! the one for a marker with a name: no other key nearby is free.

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
pub use sys::{focus, is_game, GameInFront, Typing, OWN_KEYS};
#[cfg(windows)]
pub use sys::{game_in_front, is_foreground, take_focus};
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

/// What a hotkey does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Opens or closes the quick search.
    #[default]
    Search,
    /// Unlocks the vitals HUD to move and size it, or locks it again.
    Hud,
    /// Saves a marker where the player is, or finds the way to the one guided to.
    Mark,
    /// Answers the beacon on the HUD, or opens the beacons.
    Beacon,
    /// Moves the marker of the player's ship to where they are.
    Ship,
    /// Saves a marker where the player is and asks for its name.
    Name,
}

impl Action {
    pub const ALL: [Action; COUNT] = [Action::Search, Action::Hud, Action::Mark, Action::Beacon, Action::Ship, Action::Name];

    pub(crate) fn index(self) -> usize {
        self as usize
    }

    fn file(self) -> &'static str {
        match self {
            Action::Search => "hotkey.json",
            Action::Hud => "hud-hotkey.json",
            Action::Mark => "marker-hotkey.json",
            Action::Beacon => "beacon-hotkey.json",
            Action::Ship => "ship-marker-hotkey.json",
            Action::Name => "named-marker-hotkey.json",
        }
    }

    fn default_key(self) -> Option<Hotkey> {
        match self {
            Action::Search => Some(Hotkey::default()),
            Action::Hud => Some(Hotkey { vk: 0x24, label: "Home".into(), ..Hotkey::default() }),
            Action::Mark => Some(Hotkey { vk: 0x23, label: "End".into(), ..Hotkey::default() }),
            Action::Ship => Some(Hotkey { vk: 0x2E, label: "Delete".into(), ..Hotkey::default() }),
            Action::Beacon | Action::Name => None,
        }
    }

    /// The marker keys do nothing elsewhere, so other programs keep them.
    pub(crate) fn only_in_game(self) -> bool {
        matches!(self, Action::Mark | Action::Ship | Action::Name)
    }
}

/// How many hotkeys there are.
pub(crate) const COUNT: usize = 6;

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

/// One hotkey, as the hook callback reads it: it must stay fast and lock free.
pub(crate) struct Slot {
    /// 0: no key.
    pub(crate) vk: AtomicU32,
    pub(crate) mods: AtomicU32,
    /// The key is held; ignores auto-repeat and swallows the matching key-up.
    pub(crate) held: AtomicBool,
    /// When the key last went down or repeated, in the hook's milliseconds.
    pub(crate) last_down: AtomicU32,
}

impl Slot {
    const fn new(vk: u32) -> Self {
        Slot { vk: AtomicU32::new(vk), mods: AtomicU32::new(0), held: AtomicBool::new(false), last_down: AtomicU32::new(0) }
    }
}

/// By [`Action::index`].
pub(crate) static SLOTS: [Slot; COUNT] = [Slot::new(0x2D), Slot::new(0x24), Slot::new(0), Slot::new(0), Slot::new(0), Slot::new(0)];
/// While the settings ask for a new key, the hook lets every key through.
static CAPTURING: AtomicBool = AtomicBool::new(false);
/// The hook only signals this channel: Windows silently removes a low-level
/// hook whose callback is ever too slow, so the action runs elsewhere.
static PRESSED: OnceLock<Mutex<Sender<Action>>> = OnceLock::new();
static CURRENT: Mutex<[Option<Hotkey>; COUNT]> = Mutex::new([const { None }; COUNT]);

fn settings_file(app: &AppHandle, action: Action) -> Option<PathBuf> {
    crate::sync::file(app, true, action.file())
}

/// `None` takes the key away; only the quick search needs one.
fn apply(action: Action, key: Option<&Hotkey>) {
    let slot = &SLOTS[action.index()];
    slot.vk.store(key.map_or(0, |k| k.vk), Ordering::Relaxed);
    slot.mods.store(key.map_or(0, |k| k.mods()), Ordering::Relaxed);
    CURRENT.lock().unwrap()[action.index()] = key.cloned();
}

/// The action whose key is `vk`, if any.
pub(crate) fn action_for(vk: u32) -> Option<Action> {
    Action::ALL.into_iter().find(|a| vk != 0 && SLOTS[a.index()].vk.load(Ordering::Relaxed) == vk)
}

/// Runs the hotkey's action.
pub(crate) fn fire(action: Action) {
    if let Some(tx) = PRESSED.get() {
        let _ = tx.lock().unwrap().send(action);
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

/// What a key file holds: a key, or `null` for none. `None` without a file.
fn load(app: &AppHandle, action: Action) -> Option<Option<Hotkey>> {
    let saved = settings_file(app, action).and_then(|f| fs::read_to_string(f).ok())?;
    serde_json::from_str(&saved).ok()
}

/// The keys to use: the saved ones, else the defaults the user has not given to
/// something else. The quick search always has one.
fn assign(saved: [Option<Option<Hotkey>>; COUNT]) -> [Option<Hotkey>; COUNT] {
    let taken: Vec<u32> = saved.iter().flatten().flatten().map(|k| k.vk).collect();
    let mut saved = saved.into_iter();
    Action::ALL.map(|action| match saved.next().flatten() {
        Some(Some(key)) => Some(key),
        _ if action == Action::Search => action.default_key(),
        Some(None) => None,
        None => action.default_key().filter(|k| !taken.contains(&k.vk)),
    })
}

/// Loads the saved hotkeys and starts listening for them.
pub fn install(app: &AppHandle) {
    for (action, key) in Action::ALL.into_iter().zip(assign(Action::ALL.map(|a| load(app, a)))) {
        apply(action, key.as_ref());
    }
    let (tx, rx) = channel();
    let _ = PRESSED.set(Mutex::new(tx));
    let main = app.clone();
    std::thread::spawn(move || {
        for action in rx {
            let handle = main.clone();
            match action {
                Action::Search => {
                    let _ = main.run_on_main_thread(move || crate::toggle(&handle));
                }
                // Can create the HUD window, so not on the main thread.
                Action::Hud => crate::vitals::hotkey(&handle),
                // Takes a second; the other keys go on working.
                Action::Mark | Action::Ship | Action::Name => {
                    std::thread::spawn(move || crate::markers::hotkey(&handle, action));
                }
                Action::Beacon => crate::beacons::hotkey(&handle),
            }
        }
    });
    sys::start(app);
}

/// The key's name, or "" without one.
pub fn label_of(action: Action) -> String {
    CURRENT.lock().unwrap()[action.index()].as_ref().map(|k| k.label.clone()).unwrap_or_default()
}

pub fn label() -> String {
    label_of(Action::Search)
}

#[tauri::command]
pub fn get_hotkey(action: Option<Action>) -> Option<Hotkey> {
    CURRENT.lock().unwrap()[action.unwrap_or_default().index()].clone()
}

/// Pauses the hotkey while the settings record a new one.
#[tauri::command]
pub fn capture_hotkey(active: bool) {
    CAPTURING.store(active, Ordering::Relaxed);
}

/// Sets the key for `action` (the quick search without one); `None` takes it
/// away.
#[tauri::command]
pub fn set_hotkey(app: AppHandle, hotkey: Option<Hotkey>, action: Option<Action>) -> Result<Option<Hotkey>, String> {
    let action = action.unwrap_or_default();
    CAPTURING.store(false, Ordering::Relaxed);
    match &hotkey {
        None if action == Action::Search => return Err("the quick search needs a key".into()),
        Some(k) if k.vk == 0 || k.vk > 0xFE || !sys::supported(k.vk) => return Err("unsupported key".into()),
        Some(k) if action_for(k.vk).is_some_and(|a| a != action) => {
            return Err(format!("{} is already the key for another shortcut", k.label));
        }
        _ => {}
    }
    apply(action, hotkey.as_ref());
    sys::changed();
    if let Some(file) = settings_file(&app, action) {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(&file, serde_json::to_string_pretty(&hotkey).unwrap()).map_err(|e| e.to_string())?;
    }
    crate::update_tray_label(&app);
    crate::update_tray_vitals(&app);
    let _ = app.emit("hotkey", serde_json::json!({ "action": action, "hotkey": hotkey }));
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
    fn a_default_gives_way_to_a_chosen_key() {
        let vks = |saved| assign(saved).map(|k| k.map_or(0, |k| k.vk));
        assert_eq!(vks([const { None }; COUNT]), [0x2D, 0x24, 0x23, 0, 0x2E, 0]);
        // End opens the HUD, and the ship marker's key was taken away.
        let end = Hotkey { vk: 0x23, ..Hotkey::default() };
        assert_eq!(vks([None, Some(Some(end)), None, None, Some(None), None]), [0x2D, 0x23, 0, 0, 0, 0]);
        assert_eq!(vks([Some(None), None, None, None, None, None])[0], 0x2D);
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
