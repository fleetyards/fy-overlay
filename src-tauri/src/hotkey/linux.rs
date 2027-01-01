//! Two ways to the key, as neither works everywhere:
//!
//! - A key grab on the X server. It sees the key while an X window has the
//!   focus: always on X11, and on Wayland while the game runs through XWayland,
//!   which is Wine's default. Like the hook on Windows it decides for each
//!   press whether to take it or pass it on.
//! - On Wayland, the desktop's GlobalShortcuts portal (KDE, GNOME 48+,
//!   Hyprland), which sees the key everywhere. The desktop asks the user first,
//!   and the key is changed in its settings from then on.
//!
//! Where both fail, the desktop can run `fy-overlay --search` (startup/linux.rs).

use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, ConfigureShortcutsOptions, GlobalShortcuts, NewShortcut, Shortcut};
use futures_util::StreamExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Allow, ConnectionExt as _, GrabMode, KeyButMask, KeyPressEvent, ModMask};
use x11rb::protocol::Event;

pub use crate::linux::{is_foreground, take_focus};
use crate::linux::{wayland, x, X};
use crate::startup;

use super::{fire, is_new_press, matches, Action, ALT, CAPTURING, COUNT, CTRL, SHIFT, SLOTS};

/// The X key symbol for a Windows virtual-key code, which is what the settings
/// page records, and its name.
fn key(vk: u32) -> Option<(u32, String)> {
    let (sym, name) = match vk {
        0x30..=0x39 => return Some((vk, char::from(vk as u8).to_string())),
        0x41..=0x5A => return Some((vk + 0x20, char::from(vk as u8 + 0x20).to_string())),
        0x60..=0x69 => return Some((0xFFB0 + vk - 0x60, format!("KP_{}", vk - 0x60))),
        0x70..=0x87 => return Some((0xFFBE + vk - 0x70, format!("F{}", vk - 0x6F))),
        0x08 => (0xFF08, "BackSpace"),
        0x09 => (0xFF09, "Tab"),
        0x0D => (0xFF0D, "Return"),
        0x13 => (0xFF13, "Pause"),
        0x14 => (0xFFE5, "Caps_Lock"),
        0x20 => (0x20, "space"),
        0x21 => (0xFF55, "Prior"),
        0x22 => (0xFF56, "Next"),
        0x23 => (0xFF57, "End"),
        0x24 => (0xFF50, "Home"),
        0x25 => (0xFF51, "Left"),
        0x26 => (0xFF52, "Up"),
        0x27 => (0xFF53, "Right"),
        0x28 => (0xFF54, "Down"),
        0x2C => (0xFF61, "Print"),
        0x2D => (0xFF63, "Insert"),
        0x2E => (0xFFFF, "Delete"),
        0x5D => (0xFF67, "Menu"),
        0x6A => (0xFFAA, "KP_Multiply"),
        0x6B => (0xFFAB, "KP_Add"),
        0x6D => (0xFFAD, "KP_Subtract"),
        0x6E => (0xFFAE, "KP_Decimal"),
        0x6F => (0xFFAF, "KP_Divide"),
        0x90 => (0xFF7F, "Num_Lock"),
        0x91 => (0xFF14, "Scroll_Lock"),
        0xBA => (0x3B, "semicolon"),
        0xBB => (0x3D, "equal"),
        0xBC => (0x2C, "comma"),
        0xBD => (0x2D, "minus"),
        0xBE => (0x2E, "period"),
        0xBF => (0x2F, "slash"),
        0xC0 => (0x60, "grave"),
        0xDB => (0x5B, "bracketleft"),
        0xDC => (0x5C, "backslash"),
        0xDD => (0x5D, "bracketright"),
        0xDE => (0x27, "apostrophe"),
        0xE2 => (0x3C, "less"),
        _ => return None,
    };
    Some((sym, name.to_string()))
}

pub fn supported(vk: u32) -> bool {
    key(vk).is_some()
}

// ---- The grab -------------------------------------------------------------

/// The keys on the keyboard that give `sym`: without Shift if there are any.
fn keycodes(first: u8, per_key: usize, syms: &[u32], sym: u32) -> Vec<u8> {
    let find = |hit: &dyn Fn(&[u32]) -> bool| -> Vec<u8> {
        syms.chunks(per_key.max(1)).enumerate().filter(|(_, k)| hit(k)).map(|(i, _)| first + i as u8).collect()
    };
    let plain = find(&|k| k.first() == Some(&sym));
    if plain.is_empty() { find(&|k| k.contains(&sym)) } else { plain }
}

fn x_mods(mods: u32) -> ModMask {
    let on = |bit: u32, mask: ModMask| if mods & bit != 0 { mask } else { ModMask::default() };
    on(CTRL, ModMask::CONTROL) | on(SHIFT, ModMask::SHIFT) | on(ALT, ModMask::M1)
}

fn held_mods(state: KeyButMask) -> u32 {
    let on = |mask: KeyButMask, bit: u32| if state.contains(mask) { bit } else { 0 };
    on(KeyButMask::CONTROL, CTRL) | on(KeyButMask::SHIFT, SHIFT) | on(KeyButMask::MOD1, ALT)
}

/// The keys grabbed for each action.
static GRABBED: Mutex<Vec<(u8, Action)>> = Mutex::new(Vec::new());

/// Grabs the current hotkeys instead of the ones before.
fn grab(x: &X) -> Option<()> {
    let setup = x.conn.setup();
    x.conn.ungrab_key(0u8, x.root, ModMask::ANY).ok()?;
    let count = setup.max_keycode - setup.min_keycode + 1;
    let map = x.conn.get_keyboard_mapping(setup.min_keycode, count).ok()?.reply().ok()?;
    let mut grabbed = Vec::new();
    for action in Action::ALL {
        let slot = &SLOTS[action.index()];
        let Some((sym, name)) = key(slot.vk.load(Ordering::Relaxed)) else { continue };
        let codes = keycodes(setup.min_keycode, map.keysyms_per_keycode as usize, &map.keysyms, sym);
        if !grab_codes(x, &codes, slot.mods.load(Ordering::Relaxed)) {
            eprintln!("[hotkey] could not grab the key {name}; another program may use it");
        }
        grabbed.extend(codes.into_iter().map(|c| (c, action)));
    }
    *GRABBED.lock().unwrap() = grabbed;
    let _ = x.conn.flush();
    Some(())
}

/// Whether the plain combination was had.
fn grab_codes(x: &X, codes: &[u8], wanted: u32) -> bool {
    let mut grabbed = false;
    for &code in codes {
        // With more modifiers held too: in game they don't matter.
        for mods in (0..8).filter(|m| m & wanted == wanted) {
            // Caps Lock and Num Lock count as modifiers as well.
            for locks in [ModMask::default(), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2] {
                // The keyboard waits until `press` has decided.
                let Ok(r) = x.conn.grab_key(false, x.root, x_mods(mods) | locks, code, GrabMode::ASYNC, GrabMode::SYNC) else { return false };
                // Another program may have one of the combinations.
                grabbed |= r.check().is_ok() && mods == wanted;
            }
        }
    }
    grabbed
}

/// Takes the hotkey, or passes it on to the window in front.
fn press(x: &'static X, e: &KeyPressEvent) {
    let action = GRABBED.lock().unwrap().iter().find(|(c, _)| *c == e.detail).map(|(_, a)| *a);
    let slot = action.map(|a| &SLOTS[a.index()]);
    let was_held = slot.is_some_and(|s| s.held.load(Ordering::Relaxed));
    let elsewhere = action.is_some_and(Action::only_in_game) && !x.game_in_front();
    let ours = slot.is_some_and(|s| {
        !CAPTURING.load(Ordering::Relaxed) && (was_held || !elsewhere && matches(held_mods(e.state), s.mods.load(Ordering::Relaxed), || x.game_in_front()))
    });
    let _ = x.conn.allow_events(if ours { Allow::ASYNC_KEYBOARD } else { Allow::REPLAY_KEYBOARD }, e.time);
    let _ = x.conn.flush();
    if let (true, Some(action), Some(slot)) = (ours, action, slot) {
        slot.held.store(true, Ordering::Relaxed);
        if !was_held {
            let code = e.detail;
            std::thread::spawn(move || wait_for_release(x, code, action));
            pressed(From::Grab, action);
        }
    }
}

/// The key is up once the keyboard says so for a moment. Release events don't
/// tell: when a press moves the focus, XWayland may send a release and another
/// press for the key that is still held, or no release at all.
fn wait_for_release(x: &X, code: u8, action: Action) {
    let mut up = 0;
    while up < 4 {
        std::thread::sleep(Duration::from_millis(10));
        let Some(keys) = x.conn.query_keymap().ok().and_then(|c| c.reply().ok()) else { break };
        up = if keys.keys[code as usize / 8] & (1 << (code % 8)) == 0 { up + 1 } else { 0 };
    }
    SLOTS[action.index()].held.store(false, Ordering::Relaxed);
}

fn listen(x: &'static X) {
    grab(x);
    while let Ok(event) = x.conn.wait_for_event() {
        match event {
            Event::KeyPress(e) => press(x, &e),
            // Another keyboard layout.
            Event::MappingNotify(_) => {
                grab(x);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum From {
    Grab,
    Portal,
}

/// On Wayland one press may come both ways; it counts once.
fn pressed(from: From, action: Action) {
    static LAST: Mutex<[Option<(From, Instant)>; COUNT]> = Mutex::new([None; COUNT]);
    let mut all = LAST.lock().unwrap();
    let last = &mut all[action.index()];
    if last.is_some_and(|(other, at)| other != from && at.elapsed() < Duration::from_millis(150)) {
        return;
    }
    *last = Some((from, Instant::now()));
    fire(action);
}

pub fn start(app: &AppHandle) {
    std::thread::spawn(|| {
        if let Some(x) = x() {
            listen(x);
        }
    });
    if wayland() {
        tauri::async_runtime::spawn(portal(app.clone()));
    }
}

/// The hotkey was changed.
pub fn changed() {
    if let Some(x) = x() {
        grab(x);
    }
}

// ---- The portal -----------------------------------------------------------

/// The portal's ids for the shortcuts.
fn shortcut_id(action: Action) -> &'static str {
    match action {
        Action::Search => "search",
        Action::Hud => "hud",
        Action::Mark => "mark",
        Action::Beacon => "beacon",
        Action::Ship => "ship",
        Action::Name => "name",
    }
}

fn shortcut_action(id: &str) -> Option<Action> {
    Action::ALL.into_iter().find(|a| shortcut_id(*a) == id)
}

/// The shortcut the desktop keeps for the overlay.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopShortcut {
    /// "unavailable", "off" (the user said no) or "on".
    state: &'static str,
    /// What the desktop calls the key.
    trigger: String,
    /// ... and the HUD's.
    hud_trigger: String,
    /// ... and the markers'.
    mark_trigger: String,
    /// ... and the beacons'.
    beacon_trigger: String,
    /// ... and the ship marker's.
    ship_trigger: String,
    /// ... and the one's for a marker with a name.
    name_trigger: String,
    /// Whether the desktop can open its settings for it.
    configurable: bool,
    /// Does the same from the desktop's own shortcut settings.
    command: String,
}

/// `None` on X11, where the grab is enough, and until the desktop answered.
static DESKTOP: Mutex<Option<DesktopShortcut>> = Mutex::new(None);
static ASKED: Notify = Notify::const_new();

#[tauri::command]
pub fn hotkey_desktop() -> Option<DesktopShortcut> {
    DESKTOP.lock().unwrap().clone()
}

/// Sets the desktop's shortcut up, or opens its settings for it.
#[tauri::command]
pub fn hotkey_desktop_setup() {
    ASKED.notify_one();
}

fn set(app: &AppHandle, state: &'static str, triggers: [String; COUNT], version: u32) {
    let [trigger, hud_trigger, mark_trigger, beacon_trigger, ship_trigger, name_trigger] = triggers;
    let now = DesktopShortcut { state, trigger, hud_trigger, mark_trigger, beacon_trigger, ship_trigger, name_trigger, configurable: version >= 2, command: startup::search_command() };
    *DESKTOP.lock().unwrap() = Some(now.clone());
    let _ = app.emit("hotkey-desktop", now);
}

/// The hotkey in the notation of the XDG shortcuts specification. The desktop
/// takes it from every program, so it isn't asked for End and Delete, the
/// marker keys' defaults.
fn trigger(action: Action) -> Option<String> {
    if action.only_in_game() && super::get_hotkey(Some(action)) == action.default_key() {
        return None;
    }
    let slot = &SLOTS[action.index()];
    let mods = slot.mods.load(Ordering::Relaxed);
    let names = [(CTRL, "CTRL+"), (SHIFT, "SHIFT+"), (ALT, "ALT+")];
    let held: String = names.iter().filter(|(bit, _)| mods & bit != 0).map(|(_, name)| *name).collect();
    Some(held + &key(slot.vk.load(Ordering::Relaxed))?.1)
}

/// Remembers a "no", so the desktop doesn't ask at every start.
fn refused_file(app: &AppHandle) -> Option<std::path::PathBuf> {
    crate::sync::file(app, true, "no-desktop-shortcut")
}

/// Tells the portal who this is; GNOME and KDE refuse a program they don't know.
async fn register(id: &str) {
    let Ok(id) = id.parse::<ashpd::AppID>() else { return };
    for _ in 0..8 {
        match ashpd::register_host_app(id.clone()).await {
            Ok(()) => return,
            // Right after the first start the portal may not have seen the new
            // desktop entry yet.
            Err(e) => eprintln!("[hotkey] portal registration: {e}"),
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    // Portals before 1.20 can't be told and find out by themselves.
}

async fn portal(app: AppHandle) {
    let id = app.config().identifier.clone();
    if let Err(e) = startup::introduce(&id) {
        eprintln!("[hotkey] desktop entry: {e}");
    }
    register(&id).await;
    let mut ask = !refused_file(&app).is_some_and(|f| f.exists());
    loop {
        if !ask {
            set(&app, "off", Default::default(), 0);
            ASKED.notified().await;
        }
        ask = false;
        match bind(&app).await {
            Ok(()) => {}
            Err(ashpd::Error::Response(e)) => {
                eprintln!("[hotkey] no desktop shortcut: {e}");
                if let Some(f) = refused_file(&app) {
                    let _ = f.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(f, "");
                }
            }
            Err(e) => {
                eprintln!("[hotkey] no shortcut portal: {e}");
                return set(&app, "unavailable", Default::default(), 0);
            }
        }
    }
}

/// Asks the desktop for the shortcut and answers it until the session ends.
async fn bind(app: &AppHandle) -> ashpd::Result<()> {
    let portal = GlobalShortcuts::new().await?;
    let session = portal.create_session(Default::default()).await?;
    let mut presses = portal.receive_activated().await?;
    let mut releases = portal.receive_deactivated().await?;
    let mut changes = portal.receive_shortcuts_changed().await?;
    let wanted = [
        NewShortcut::new(shortcut_id(Action::Search), "Open or close the item search").preferred_trigger(trigger(Action::Search).as_deref()),
        NewShortcut::new(shortcut_id(Action::Hud), "Move and size the vitals HUD").preferred_trigger(trigger(Action::Hud).as_deref()),
        NewShortcut::new(shortcut_id(Action::Mark), "Mark a place").preferred_trigger(trigger(Action::Mark).as_deref()),
        NewShortcut::new(shortcut_id(Action::Beacon), "Answer a beacon").preferred_trigger(trigger(Action::Beacon).as_deref()),
        NewShortcut::new(shortcut_id(Action::Ship), "Mark where your ship is").preferred_trigger(trigger(Action::Ship).as_deref()),
        NewShortcut::new(shortcut_id(Action::Name), "Mark a place and name it").preferred_trigger(trigger(Action::Name).as_deref()),
    ];
    let bound = portal.bind_shortcuts(&session, &wanted, None, BindShortcutsOptions::default()).await?.response()?;
    let name = |all: &[Shortcut]| {
        Action::ALL.map(|a| all.iter().find(|s| s.id() == shortcut_id(a)).map(|s| s.trigger_description().to_string()).unwrap_or_default())
    };
    if let Some(f) = refused_file(app) {
        let _ = std::fs::remove_file(f);
    }
    set(app, "on", name(bound.shortcuts()), portal.version());
    // KDE repeats a held shortcut like a key.
    let start = Instant::now();
    let mut held = [(false, 0u32); COUNT];
    loop {
        tokio::select! {
            press = presses.next() => match press {
                Some(p) => {
                    let Some(action) = shortcut_action(p.shortcut_id()) else { continue };
                    let (was_held, last) = held[action.index()];
                    let now = start.elapsed().as_millis() as u32;
                    held[action.index()] = (true, now);
                    if is_new_press(was_held, last, now) && !CAPTURING.load(Ordering::Relaxed) {
                        pressed(From::Portal, action);
                    }
                }
                None => return Ok(()),
            },
            Some(r) = releases.next() => {
                if let Some(action) = shortcut_action(r.shortcut_id()) {
                    held[action.index()].0 = false;
                }
            }
            Some(c) = changes.next() => set(app, "on", name(c.shortcuts()), portal.version()),
            _ = ASKED.notified() => {
                if let Err(e) = portal.configure_shortcuts(&session, None, ConfigureShortcutsOptions::default()).await {
                    eprintln!("[hotkey] the desktop's shortcut settings: {e}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_key_on_the_keyboard() {
        // Three keys: "a A", "1 !", and "5 %" with a 1 behind AltGr.
        let syms = [0x61, 0x41, 0, 0x31, 0x21, 0, 0x35, 0x25, 0x31];
        assert_eq!(keycodes(8, 3, &syms, key(0x41).unwrap().0), [8]);
        assert_eq!(keycodes(8, 3, &syms, key(0x31).unwrap().0), [9]);
        // Only reachable with Shift, like the digits on a French keyboard.
        assert_eq!(keycodes(8, 3, &syms, 0x25), [10]);
        assert!(keycodes(8, 3, &syms, 0xFF63).is_empty());
    }

    #[test]
    fn names_keys_for_the_desktop() {
        assert_eq!(key(0x2D).unwrap(), (0xFF63, "Insert".into()));
        assert_eq!(key(0x79).unwrap(), (0xFFC7, "F10".into()));
        assert_eq!(key(0x41).unwrap(), (0x61, "a".into()));
        assert!(!supported(0xFF) && !supported(0x07));
    }

    #[test]
    fn locks_are_no_modifiers() {
        assert_eq!(held_mods(KeyButMask::LOCK | KeyButMask::MOD2), 0);
        assert_eq!(held_mods(KeyButMask::SHIFT | KeyButMask::MOD2), SHIFT);
    }
}
