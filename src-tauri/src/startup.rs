//! Starting with the computer, and making sure the overlay runs only once.

#[cfg_attr(windows, path = "startup/windows.rs")]
#[cfg_attr(not(windows), path = "startup/linux.rs")]
mod sys;
pub use sys::only;
#[cfg(target_os = "linux")]
pub use sys::{introduce, search_command};

/// Passed when the system starts the overlay, and after an update nobody asked
/// for: start in the tray, without opening the overlay.
pub const QUIET: &str = "--autostart";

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

pub fn enabled() -> bool {
    sys::is_enabled(&name())
}

pub fn set_enabled(on: bool) -> Result<(), String> {
    sys::enable(&name(), on)
}

/// Started by the system or an update: stay in the tray until called.
pub fn quiet() -> bool {
    std::env::args().any(|a| a == QUIET)
}
