//! Asks the game where the player is: Enter, paste `/showlocation`, Enter.
//!
//! Always this one command: once per press of a marker key or of a button that
//! needs the position, or, if the player switched that on, once when they get up
//! from the pilot seat. And only while
//! Star Citizen is the window in front, checked again before every step.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, VK_CONTROL, VK_LWIN, VK_MENU,
    VK_RWIN, VK_SHIFT,
};

use crate::hotkey::{game_in_front, Typing, OWN_KEYS};

pub const COMMAND: &str = "/showlocation";

/// The game reads positions on the keyboard, not letters.
const ENTER: u16 = 0x1C;
const CTRL: u16 = 0x1D;
const V: u16 = 0x2F;

const HOLD: Duration = Duration::from_millis(50);
/// The chat takes a moment to open.
const OPENS: Duration = Duration::from_millis(600);
const PASTES: Duration = Duration::from_millis(300);
const AGAIN: Duration = Duration::from_secs(3);
/// How long to wait for the player to let go of Shift and the like.
const LET_GO: Duration = Duration::from_millis(1500);

fn send(scan: u16, up: bool) -> Result<(), String> {
    let flags = KEYEVENTF_SCANCODE | if up { KEYEVENTF_KEYUP } else { 0 };
    let key = KEYBDINPUT { wVk: 0, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OWN_KEYS };
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: key } };
    let sent = unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
    if sent == 1 { Ok(()) } else { Err("Windows blocked the keys. Does Star Citizen run as administrator?".into()) }
}

fn in_front() -> Result<(), String> {
    if game_in_front() { Ok(()) } else { Err("Star Citizen has to be in front.".into()) }
}

/// Presses the keys in order and lets go of them again, whatever happens.
fn press(keys: &[u16]) -> Result<(), String> {
    in_front()?;
    let mut down = Vec::new();
    let mut result = Ok(());
    for &key in keys {
        result = send(key, false);
        if result.is_err() {
            break;
        }
        down.push(key);
        std::thread::sleep(HOLD);
    }
    for &key in down.iter().rev() {
        result = result.and(send(key, true));
    }
    result
}

fn modifier_held() -> bool {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(|k| unsafe { GetAsyncKeyState(k as i32) as u16 & 0x8000 != 0 })
}

/// Whether the command can be sent now, before anything is touched for it.
/// Keeps the player's keys from the game until the result is dropped.
pub fn ready() -> Result<Typing, String> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    in_front()?;
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|at| at.elapsed() < AGAIN) {
        return Err("That was quick. Wait 3 seconds between two.".into());
    }
    // Sprinting with Shift or crouching with Ctrl would change what the keys mean.
    let start = Instant::now();
    loop {
        while modifier_held() {
            if start.elapsed() > LET_GO {
                return Err("Let go of Shift, Ctrl and Alt, then try again.".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let typing = Typing::start();
        // One may have gone down just before that.
        if !modifier_held() {
            // One that was refused doesn't count.
            *last = Some(Instant::now());
            return Ok(typing);
        }
    }
}

/// Sends the command, which is on the clipboard already.
pub fn paste(_typing: Typing) -> Result<(), String> {
    press(&[ENTER])?;
    std::thread::sleep(OPENS);
    press(&[CTRL, V])?;
    std::thread::sleep(PASTES);
    press(&[ENTER])
}
