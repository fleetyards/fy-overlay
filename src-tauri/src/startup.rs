//! Starting with Windows, and making sure the overlay runs only once.
//!
//! The entry goes into the user's Run key under the product's name, where the
//! uninstaller looks for it. Windows' own switch (Task Manager, Settings) is
//! respected: an entry switched off there counts as off.

use std::ptr::{null, null_mut};

use tauri::AppHandle;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

/// Passed by the Run entry and after an update nobody asked for: start in the
/// tray, without opening the overlay.
pub const QUIET: &str = "--autostart";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Windows notes that the user switched an entry off.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// `ASFW_ANY`
const ANY_PROCESS: u32 = u32::MAX;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Another profile, or a development build, is an overlay of its own.
fn name() -> String {
    let mut name = "Fleetyards Overlay".to_string();
    if let Some(p) = crate::auth::profile() {
        name += &format!(" ({p})");
    }
    if cfg!(debug_assertions) {
        name += " (debug)";
    }
    name
}

fn exists(key: &str, name: &str, flags: u32) -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), flags, null_mut(), null_mut(), null_mut()) == ERROR_SUCCESS }
}

fn switched_off(name: &str) -> bool {
    let mut data = [0u8; 12];
    let mut len = data.len() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(APPROVED).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_BINARY,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut len,
        )
    };
    // An odd first byte means off.
    r == ERROR_SUCCESS && data[0] & 1 == 1
}

fn delete(key: &str, name: &str) -> Result<(), String> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr()) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        e => Err(std::io::Error::from_raw_os_error(e as i32).to_string()),
    }
}

fn is_enabled(name: &str) -> bool {
    exists(RUN, name, RRF_RT_REG_SZ) && !switched_off(name)
}

fn enable(name: &str, on: bool) -> Result<(), String> {
    delete(APPROVED, name)?;
    if !on {
        return delete(RUN, name);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let command = wide(&format!("\"{}\" {QUIET}", exe.display()));
    let bytes = (command.len() * 2) as u32;
    match unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(name).as_ptr(), REG_SZ, command.as_ptr().cast(), bytes) } {
        ERROR_SUCCESS => Ok(()),
        e => Err(std::io::Error::from_raw_os_error(e as i32).to_string()),
    }
}

pub fn enabled() -> bool {
    is_enabled(&name())
}

pub fn set_enabled(on: bool) -> Result<(), String> {
    enable(&name(), on)
}

/// Started by Windows or an update: stay in the tray until called.
pub fn quiet() -> bool {
    std::env::args().any(|a| a == QUIET)
}

/// Signalled by a second start, so the running overlay opens instead.
pub struct Only(HANDLE);
// An event handle may be used from any thread.
unsafe impl Send for Only {}

/// `None` if the overlay is already running; it has been asked to open then,
/// unless Windows started this one.
pub fn only() -> Option<Only> {
    unsafe {
        let event = CreateEventW(null(), 0, 0, wide(&format!("Local\\net.fleetyards.overlay {}", name())).as_ptr());
        if !event.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            if !quiet() {
                AllowSetForegroundWindow(ANY_PROCESS);
                SetEvent(event);
            }
            return None;
        }
        Some(Only(event))
    }
}

impl Only {
    /// Opens the overlay whenever it is started again.
    pub fn listen(self, app: &AppHandle) {
        if self.0.is_null() {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let only = self;
            while unsafe { WaitForSingleObject(only.0, INFINITE) } == 0 {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || crate::show(&handle));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_and_respects_windows_own_switch() {
        let name = format!("Fleetyards Overlay test {}", std::process::id());
        assert!(!is_enabled(&name));
        enable(&name, true).unwrap();
        assert!(is_enabled(&name));

        // What Task Manager writes when the user switches the entry off.
        let off = [3u8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        let r = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, wide(APPROVED).as_ptr(), wide(&name).as_ptr(), 3, off.as_ptr().cast(), off.len() as u32)
        };
        let respected = r == ERROR_SUCCESS && !is_enabled(&name);
        enable(&name, true).unwrap();
        let back_on = is_enabled(&name);

        enable(&name, false).unwrap();
        assert!(respected && back_on);
        assert!(!is_enabled(&name) && !switched_off(&name));
        // Switching off twice is fine.
        enable(&name, false).unwrap();
    }
}
