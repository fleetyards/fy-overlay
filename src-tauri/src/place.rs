//! Where the main window is: kept when it closes and before an update, so it
//! opens there again, and moved to another screen from the settings.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::{dashboard, sync, window};

/// What stays free around a window that is put onto a screen, in CSS pixels.
const MARGIN: f64 = 40.0;

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
struct Place {
    /// As [`dashboard::screen_id`] names it.
    screen: String,
    /// From the screen's corner, in physical pixels like the size. None when it
    /// filled the screen: then there is no other size to go back to.
    window: Option<(i32, i32, u32, u32)>,
    maximized: bool,
    full_screen: bool,
}

/// Position and size on a screen of this size, with all of the window on it.
fn on_screen((x, y, w, h): (i32, i32, u32, u32), (width, height): (u32, u32)) -> (i32, i32, u32, u32) {
    let (w, h) = (w.min(width), h.min(height));
    (x.clamp(0, (width - w) as i32), y.clamp(0, (height - h) as i32), w, h)
}

/// The usual size in the middle of a screen of this size.
fn centered((width, height): (u32, u32), scale: f64) -> (i32, i32, u32, u32) {
    let fit = |want: f64, room: u32| ((want * scale) as u32).min(room.saturating_sub((2.0 * MARGIN * scale) as u32));
    let (w, h) = (fit(window::SIZE.0, width), fit(window::SIZE.1, height));
    (((width - w) / 2) as i32, ((height - h) / 2) as i32, w, h)
}

fn file(app: &AppHandle) -> Option<std::path::PathBuf> {
    sync::file(app, false, "window.json")
}

fn now(w: &WebviewWindow) -> Option<Place> {
    // Minimized or hidden it is nowhere.
    if w.is_minimized().unwrap_or(true) || !w.is_visible().unwrap_or(false) {
        return None;
    }
    let here = w.current_monitor().ok()??;
    let at = w.available_monitors().ok()?.iter().position(|m| m.position() == here.position())?;
    let (maximized, full_screen) = (w.is_maximized().ok()?, w.is_fullscreen().ok()?);
    let (p, s) = (w.outer_position().ok()?, w.inner_size().ok()?);
    let window = (!maximized && !full_screen).then(|| (p.x - here.position().x, p.y - here.position().y, s.width, s.height));
    Some(Place { screen: dashboard::screen_id(&here, at), window, maximized, full_screen })
}

/// Keeps where the main window is for the next time it opens.
pub fn keep(app: &AppHandle) {
    let Some(place) = app.get_webview_window(window::WINDOW).as_ref().and_then(now) else { return };
    if let Some((path, json)) = file(app).zip(serde_json::to_vec(&place).ok()) {
        if let Err(e) = std::fs::write(path, json) {
            eprintln!("[window] {e}");
        }
    }
}

fn put(w: &WebviewWindow, m: &Monitor, place: &Place) -> tauri::Result<()> {
    let (corner, size) = (m.position(), (m.size().width, m.size().height));
    let (x, y, width, height) = place.window.map_or_else(|| centered(size, m.scale_factor()), |p| on_screen(p, size));
    let to = PhysicalPosition::new(corner.x + x, corner.y + y);
    // Onto the screen first: with another scale there the system resizes the
    // window, and it is the one that maximized and full screen fill.
    w.set_position(to)?;
    w.set_size(PhysicalSize::new(width, height))?;
    w.set_position(to)?;
    if place.full_screen {
        w.set_fullscreen(true)?;
    } else if place.maximized {
        w.maximize()?;
    }
    Ok(())
}

/// Puts the new, still hidden main window where the last one was, if that
/// screen is connected. Otherwise it stays in the middle of the main one.
pub fn restore(w: &WebviewWindow) {
    let place: Place = sync::load(file(w.app_handle()));
    if place.screen.is_empty() {
        return;
    }
    let monitors = w.available_monitors().unwrap_or_default();
    if let Some((_, m)) = monitors.iter().enumerate().find(|(i, m)| dashboard::screen_id(m, *i) == place.screen) {
        if let Err(e) = put(w, m, &place) {
            eprintln!("[window] {e}");
        }
    }
}

/// Moves the main window to a [`dashboard::Screen`]. An Edge is too low for a
/// window, so there it fills the screen.
#[tauri::command(async)]
pub fn app_to_screen(app: AppHandle, screen: String) -> Result<(), String> {
    let w = app.get_webview_window(window::WINDOW).ok_or("the window isn't open")?;
    let monitors = w.available_monitors().map_err(|e| e.to_string())?;
    let (_, m) = monitors.iter().enumerate().find(|(i, m)| dashboard::screen_id(m, *i) == screen).ok_or("that screen isn't connected")?;
    let _ = w.set_fullscreen(false);
    let _ = w.unmaximize();
    let full_screen = dashboard::edge(m.size().width, m.size().height).is_some();
    put(&w, m, &Place { full_screen, ..Default::default() }).map_err(|e| e.to_string())?;
    keep(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_on_a_screen_that_got_smaller() {
        assert_eq!(on_screen((100, 50, 1180, 720), (1920, 1080)), (100, 50, 1180, 720));
        assert_eq!(on_screen((1500, 900, 1180, 720), (1920, 1080)), (740, 360, 1180, 720));
        assert_eq!(on_screen((-8, -20, 3000, 2000), (1920, 1080)), (0, 0, 1920, 1080));
    }

    #[test]
    fn stands_in_the_middle_and_fits() {
        assert_eq!(centered((1920, 1080), 1.0), (370, 180, 1180, 720));
        assert_eq!(centered((3840, 2160), 2.0), (740, 360, 2360, 1440));
        assert_eq!(centered((2560, 720), 1.0), (690, 40, 1180, 640));
        assert_eq!(centered((50, 50), 1.0), (25, 25, 0, 0));
    }

    #[test]
    fn reads_what_it_wrote() {
        let place = Place { screen: r"\\.\DISPLAY2".into(), window: Some((10, 20, 1180, 720)), maximized: false, full_screen: false };
        assert_eq!(serde_json::from_slice::<Place>(&serde_json::to_vec(&place).unwrap()).unwrap(), place);
        assert_eq!(serde_json::from_str::<Place>("{}").unwrap(), Place::default());
    }
}
