//! Lets the game keep the keyboard while the player taps in the main window, the
//! dashboard or the map, as on a second screen. While the game is in front, those
//! windows get `WS_EX_NOACTIVATE`: clicks and touches reach the page, but don't
//! bring its window to the front. A text field needs the keyboard, so the page
//! asks for it, and gives it back afterwards, see src/lib/focus.ts.
//!
//! Not with Tauri's `set_focusable`: it shows the window anew, and that activates
//! it, above all when it fills its screen.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetAncestor, GetForegroundWindow, GetMessageW, GetWindowLongPtrW, SetTimer, SetWindowLongPtrW, EVENT_SYSTEM_FOREGROUND, GA_ROOTOWNER, GWL_EXSTYLE, MSG,
    WINEVENT_OUTOFCONTEXT, WM_TIMER, WS_EX_NOACTIVATE,
};

use crate::{dashboard, hotkey, starmap, sync, window};

/// The quick search and the HUD aren't among them: they have their own ways.
const WINDOWS: [&str; 3] = [window::WINDOW, dashboard::WINDOW, starmap::WINDOW];

/// Windows doesn't tell of every switch, and Tauri writes the whole style anew when
/// it changes a window, without this bit.
const RECHECK_MS: u32 = 250;

/// Kept in `focus.json`.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    game_keeps: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { game_keeps: true }
    }
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(true);
/// The window that took the keyboard for a text field, and the game it took it from.
static TAKEN: Mutex<Option<(isize, isize)>> = Mutex::new(None);

fn file(app: &AppHandle) -> Option<std::path::PathBuf> {
    sync::file(app, true, "focus.json")
}

pub fn game_keeps() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set_game_keeps(app: &AppHandle, on: bool) -> Result<(), String> {
    let file = file(app).ok_or("could not find the settings folder")?;
    let json = serde_json::to_vec_pretty(&Settings { game_keeps: on }).map_err(|e| e.to_string())?;
    std::fs::write(file, json).map_err(|e| format!("could not save the setting: {e}"))?;
    ON.store(on, Ordering::Relaxed);
    refresh(app);
    Ok(())
}

/// The extended style with or without the bit, None if it is right already.
fn styled(now: isize, passive: bool) -> Option<isize> {
    let bit = WS_EX_NOACTIVATE as isize;
    let next = if passive { now | bit } else { now & !bit };
    (next != now).then_some(next)
}

/// Sets the windows up for what is in front now. Also for a window that just opened.
pub fn refresh(app: &AppHandle) {
    set_up(app, unsafe { GetForegroundWindow() });
}

fn set_up(app: &AppHandle, front: HWND) {
    let passive = game_keeps() && hotkey::is_game(front);
    for hwnd in WINDOWS.iter().filter_map(|w| app.get_webview_window(w)?.hwnd().ok()) {
        let hwnd = hwnd.0 as HWND;
        unsafe {
            if let Some(style) = styled(GetWindowLongPtrW(hwnd, GWL_EXSTYLE), passive) {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
            }
        }
    }
}

unsafe extern "system" fn switched(_: HWINEVENTHOOK, _: u32, front: HWND, _: i32, _: i32, _: u32, _: u32) {
    // Not GetForegroundWindow: that may still be the one before, or none.
    if let Ok(mut taken) = TAKEN.lock() {
        // The player went elsewhere by themselves: nothing to give back. The options
        // of a list are a window too, and ours.
        let owner = unsafe { GetAncestor(front, GA_ROOTOWNER) } as isize;
        if taken.is_some_and(|(ours, _)| ours != front as isize && ours != owner) {
            *taken = None;
        }
    }
    if let Some(app) = APP.get() {
        set_up(app, front);
    }
}

pub fn start(app: &AppHandle) {
    let settings: Settings = sync::load(file(app));
    ON.store(settings.game_keeps, Ordering::Relaxed);
    let _ = APP.set(app.clone());
    let app = app.clone();
    std::thread::spawn(move || unsafe {
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(switched), 0, 0, WINEVENT_OUTOFCONTEXT);
        if hook.is_null() {
            eprintln!("[focus] could not watch which window is in front");
            return;
        }
        refresh(&app);
        SetTimer(null_mut(), 0, RECHECK_MS, None);
        // The hook is called on this thread, while it waits for messages.
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER {
                refresh(&app);
            }
            DispatchMessageW(&msg);
        }
    });
}

/// A text field in this window wants the keyboard. Whether the game had it.
#[tauri::command]
pub fn focus_take(window: WebviewWindow) -> bool {
    let game = unsafe { GetForegroundWindow() };
    if !game_keeps() || !WINDOWS.contains(&window.label()) || !hotkey::game_in_front() {
        return false;
    }
    hotkey::take_focus(&window);
    let _ = window.set_focus();
    if let (Ok(ours), Ok(mut taken)) = (window.hwnd(), TAKEN.lock()) {
        *taken = Some((ours.0 as isize, game as isize));
    }
    true
}

/// It no longer does: back to the game, if that is where the keyboard was.
#[tauri::command]
pub fn focus_give(window: WebviewWindow) {
    let Ok(ours) = window.hwnd().map(|h| h.0 as isize) else { return };
    let game = match TAKEN.lock() {
        Ok(mut taken) if taken.is_some_and(|(by, _)| by == ours) => taken.take().map(|(_, game)| game),
        _ => None,
    };
    if let Some(game) = game.filter(|_| hotkey::is_foreground(&window)) {
        hotkey::focus(game as HWND);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_only_its_own_bit() {
        let bit = WS_EX_NOACTIVATE as isize;
        assert_eq!(styled(0x40100, true), Some(0x40100 | bit));
        assert_eq!(styled(0x40100 | bit, false), Some(0x40100));
        assert_eq!(styled(0x40100 | bit, true), None);
        assert_eq!(styled(0x40100, false), None);
    }

    #[test]
    fn is_on_until_switched_off() {
        assert!(serde_json::from_str::<Settings>("{}").unwrap().game_keeps);
        assert!(!serde_json::from_str::<Settings>(r#"{"game_keeps":false}"#).unwrap().game_keeps);
    }
}
