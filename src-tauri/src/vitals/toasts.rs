//! The HUD's notifications: a click-through window at the top centre of the
//! screen the vitals are on, as tall as the toasts its page shows. It has no
//! place of its own to move, and is scaled with the vitals.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::{anchor, locked, monitor, put, scale, with, Part};

pub const WINDOW: &str = "toasts";
/// A toast of the web app, 325 wide, with 10 on each side for its shadow.
const WIDTH: f64 = 345.0;
/// Gap to the top of the screen, without the room for the shadow.
const TOP: f64 = 10.0;

/// Left edge and width of a window `width` wide in the middle of a screen, but no wider than it.
fn centred(width: i32, (x, screen): (i32, i32)) -> (i32, i32) {
    let width = width.min(screen);
    (x + (screen - width) / 2, width)
}

fn place(w: &WebviewWindow) -> Option<()> {
    let app = w.app_handle();
    let m = monitor(app, anchor(app, Part::Vitals)?)?;
    let factor = m.scale_factor();
    let px = |css: f64| (css * factor * scale(Part::Vitals)).round() as i32;
    let (x, width) = centred(px(WIDTH), (m.position().x, m.size().width as i32));
    let height = with(|s| s.toasts)?.max(1.0);
    put(w, x, m.position().y + (TOP * factor).round() as i32, width, px(height))
}

/// Follows the vitals to another screen or size.
pub fn follow(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.set_zoom(scale(Part::Vitals));
        place(&w);
    }
}

/// Opens or hides the window. Creates it, so not for the main thread.
pub fn sync(app: &AppHandle) {
    let wanted = with(|s| s.wants(Part::Vitals)).unwrap_or(false);
    match app.get_webview_window(WINDOW) {
        Some(w) if wanted => {
            follow(app);
            let _ = w.show();
        }
        Some(w) => {
            let _ = w.hide();
        }
        None if wanted => {
            if let Err(e) = open(app) {
                eprintln!("[vitals] notifications: {e}");
            }
        }
        None => {}
    }
}

fn open(app: &AppHandle) -> tauri::Result<()> {
    let w = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Fleetyards Overlay · Notifications")
        .inner_size(WIDTH, 1.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()?;
    #[cfg(target_os = "linux")]
    crate::linux::float(&w, true);
    // Also while the rest of the HUD is moved.
    let _ = w.set_ignore_cursor_events(true);
    follow(app);
    w.show()
}

/// The toasts are `height` CSS pixels tall now; 0 without any.
#[tauri::command]
pub fn toasts_fit(window: WebviewWindow, height: f64) {
    if window.label() == WINDOW {
        with(|s| s.toasts = height.clamp(0.0, 1000.0));
        place(&window);
    }
}

/// While the HUD is moved, the page shows an example.
pub fn tell_locked(app: &AppHandle) {
    use tauri::Emitter;
    let _ = app.emit_to(WINDOW, "vitals-locked", locked());
}

#[cfg(test)]
mod tests {
    use super::centred;

    #[test]
    fn sits_in_the_middle_of_its_screen() {
        assert_eq!(centred(340, (0, 1920)), (790, 340));
        assert_eq!(centred(340, (-1920, 1920)), (-1130, 340));
        assert_eq!(centred(900, (100, 800)), (100, 800));
    }
}
