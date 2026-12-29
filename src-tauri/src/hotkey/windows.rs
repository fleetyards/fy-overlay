//! RegisterHotKey (what tauri-plugin-global-shortcut uses) is not delivered
//! while a game that reads raw input has focus, Star Citizen included. A
//! WH_KEYBOARD_LL hook still sees the key, and it can swallow it so the game
//! never acts on it.

use std::sync::atomic::{AtomicU32, Ordering};

use tauri::{AppHandle, WebviewWindow};
use windows_sys::Win32::Foundation::{CloseHandle, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThread, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, SetThreadPriority,
    PROCESS_QUERY_LIMITED_INFORMATION, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow, SetTimer,
    UnhookWindowsHookEx, WM_TIMER, CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, KBDLLHOOKSTRUCT,
    MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::{Action, action_for, fire, is_new_press, matches, ALT, CAPTURING, CTRL, SHIFT, SLOTS};

const REHOOK_MS: u32 = 1000;

/// Marks the keys the overlay sends itself. Other injected keys count as the
/// player's: a Stream Deck or a macro sends those.
pub const OWN_KEYS: usize = 0x4659_4F56;
/// No longer than this, should whoever types never finish.
const TYPING_MS: u32 = 4000;
/// Until when the overlay types into the chat (tick count), 0 while it doesn't.
static TYPING_UNTIL: AtomicU32 = AtomicU32::new(0);

/// While it lives, what the player presses doesn't reach the game: it would end
/// up in the chat message. Keys they let go of do, so none stays stuck.
pub struct Typing;

impl Typing {
    pub fn start() -> Self {
        TYPING_UNTIL.store(unsafe { GetTickCount() }.wrapping_add(TYPING_MS).max(1), Ordering::Relaxed);
        Typing
    }
}

impl Drop for Typing {
    fn drop(&mut self) {
        TYPING_UNTIL.store(0, Ordering::Relaxed);
    }
}

/// Whether to keep a key press from the game.
fn swallows(until: u32, now: u32) -> bool {
    until != 0 && until.wrapping_sub(now) <= TYPING_MS
}

/// Any virtual-key code will do.
pub fn supported(_vk: u32) -> bool {
    true
}

/// The hook reads the key as it is pressed.
pub fn changed() {}

fn pressed(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

fn exe_name(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        ok
    };
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    (ok != 0).then(|| path.rsplit('\\').next().unwrap_or_default().to_string())
}

pub fn game_in_front() -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    exe_name(pid).is_some_and(|n| n.eq_ignore_ascii_case("StarCitizen.exe"))
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && !CAPTURING.load(Ordering::Relaxed) {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        if info.dwExtraInfo == OWN_KEYS {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }
        let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if down && swallows(TYPING_UNTIL.load(Ordering::Relaxed), GetTickCount()) && game_in_front() {
            return 1;
        }
        if let Some(action) = action_for(info.vkCode) {
            let slot = &SLOTS[action.index()];
            match wparam as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let mods = (pressed(VK_CONTROL) as u32) * CTRL
                        | (pressed(VK_SHIFT) as u32) * SHIFT
                        | (pressed(VK_MENU) as u32) * ALT;
                    let was_held = slot.held.load(Ordering::Relaxed);
                    // The marker keys do nothing elsewhere, so other programs keep them.
                    let ours = !matches!(action, Action::Mark | Action::Ship) || game_in_front();
                    if was_held || ours && matches(mods, slot.mods.load(Ordering::Relaxed), game_in_front) {
                        slot.held.store(true, Ordering::Relaxed);
                        if is_new_press(was_held, slot.last_down.swap(info.time, Ordering::Relaxed), info.time) {
                            fire(action);
                        }
                        return 1;
                    }
                }
                WM_KEYUP | WM_SYSKEYUP if slot.held.swap(false, Ordering::Relaxed) => return 1,
                _ => {}
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// The webview's own focus flag lags behind; ask Windows instead.
pub fn is_foreground(window: &WebviewWindow) -> bool {
    window.hwnd().is_ok_and(|hwnd| unsafe { GetForegroundWindow() } == hwnd.0 as HWND)
}

/// Moves keyboard focus from the game to the overlay. Windows refuses
/// SetForegroundWindow from a background process, so join the foreground
/// window's input queue for the call, as the game's thread is the one with focus.
pub fn take_focus(window: &WebviewWindow) {
    let Ok(hwnd) = window.hwnd() else { return };
    let hwnd = hwnd.0 as HWND;
    unsafe {
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return;
        }
        let fg_thread = GetWindowThreadProcessId(fg, std::ptr::null_mut());
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        if attached {
            AttachThreadInput(me, fg_thread, 0);
        }
    }
}

/// Installs the hook on its own message-loop thread.
pub fn start(_app: &AppHandle) {
    std::thread::spawn(|| unsafe {
        // Windows silently drops a low-level hook that answers too slowly, which
        // happens easily while the game loads the CPU. Run at high priority and
        // re-register now and then, so a dropped hook comes back on its own.
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let mut handle = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), std::ptr::null_mut(), 0);
        if handle.is_null() {
            eprintln!("fy-overlay: could not install the keyboard hook");
        }
        SetTimer(std::ptr::null_mut(), 0, REHOOK_MS, None);
        // Low-level hooks are called on this thread, so it has to pump messages.
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER {
                let fresh = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), std::ptr::null_mut(), 0);
                if !fresh.is_null() {
                    if !handle.is_null() {
                        UnhookWindowsHookEx(handle);
                    }
                    handle = fresh;
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_keys_from_the_game_only_while_typing() {
        assert!(!swallows(0, 5000));
        assert!(swallows(9000, 5000) && swallows(9000, 9000));
        assert!(!swallows(9000, 9001));
        // The clock starts over after 49 days.
        assert!(swallows(100, u32::MAX - 100));
    }

    #[test]
    fn names_a_process() {
        let me = std::env::current_exe().unwrap();
        assert_eq!(exe_name(std::process::id()).unwrap(), me.file_name().unwrap().to_string_lossy());
    }
}
