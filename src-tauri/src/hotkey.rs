//! The overlay hotkey as a low-level keyboard hook.
//!
//! RegisterHotKey (what tauri-plugin-global-shortcut uses) is not delivered
//! while a game that reads raw input has focus, Star Citizen included. A
//! WH_KEYBOARD_LL hook still sees the key, and it can swallow it so the game
//! never acts on it.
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
use tauri::{AppHandle, Manager};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow, SetTimer,
    UnhookWindowsHookEx, WM_TIMER, CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, KBDLLHOOKSTRUCT,
    MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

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

// Read by the hook callback, which must stay fast and lock free.
const REHOOK_MS: u32 = 5000;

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
    app.path().app_config_dir().ok().map(|d| d.join("hotkey.json"))
}

fn apply(key: &Hotkey) {
    VK.store(key.vk, Ordering::Relaxed);
    MODS.store(key.mods(), Ordering::Relaxed);
    *CURRENT.lock().unwrap() = Some(key.clone());
}

fn pressed(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && !CAPTURING.load(Ordering::Relaxed) {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        if info.vkCode == VK.load(Ordering::Relaxed) {
            match wparam as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let mods = (pressed(VK_CONTROL) as u32) * CTRL
                        | (pressed(VK_SHIFT) as u32) * SHIFT
                        | (pressed(VK_MENU) as u32) * ALT;
                    if mods == MODS.load(Ordering::Relaxed) {
                        if !HELD.swap(true, Ordering::Relaxed) {
                            if let Some(tx) = PRESSED.get() {
                                let _ = tx.lock().unwrap().send(());
                            }
                        }
                        return 1;
                    }
                }
                WM_KEYUP | WM_SYSKEYUP if HELD.swap(false, Ordering::Relaxed) => return 1,
                _ => {}
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

pub fn is_foreground(hwnd: HWND) -> bool {
    unsafe { GetForegroundWindow() == hwnd }
}

/// Moves keyboard focus from the game to the overlay. Windows refuses
/// SetForegroundWindow from a background process, so join the foreground
/// window's input queue for the call, as the game's thread is the one with focus.
pub fn take_focus(hwnd: HWND) {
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

/// Loads the saved hotkey and installs the hook on its own message-loop thread.
pub fn install(app: &AppHandle) {
    let key = settings_file(app)
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|s| serde_json::from_str::<Hotkey>(&s).ok())
        .unwrap_or_default();
    apply(&key);
    let (tx, rx) = channel();
    let _ = PRESSED.set(Mutex::new(tx));
    let app = app.clone();
    std::thread::spawn(move || {
        for () in rx {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || crate::toggle(&handle));
        }
    });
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
            if msg.message == WM_TIMER && !HELD.load(Ordering::Relaxed) {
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
    if hotkey.vk == 0 || hotkey.vk > 0xFE {
        return Err("unsupported key".into());
    }
    apply(&hotkey);
    CAPTURING.store(false, Ordering::Relaxed);
    if let Some(file) = settings_file(&app) {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(&file, serde_json::to_string_pretty(&hotkey).unwrap()).map_err(|e| e.to_string())?;
    }
    crate::update_tray_label(&app);
    Ok(hotkey)
}
