//! The HUD's notifications: a click-through window as tall as the toasts its page
//! shows, and scaled with the vitals. It is at the top centre of the screen the
//! vitals are on, until the player moves it while the HUD is unlocked.

use tauri::{AppHandle, Emitter};

use super::{anchor, locked, monitor, place, save_settings, scale, with, Anchor, Part};

pub const WINDOW: &str = "toasts";
/// A toast of the web app, 325 wide, with 10 on each side for its shadow.
pub const WIDTH: f64 = 345.0;
/// Gap to the top of the screen, without the room for the shadow.
const TOP: f64 = 10.0;

/// At the top centre of the screen the vitals are on.
pub(super) fn usual(app: &AppHandle) -> Option<Anchor> {
    let m = monitor(app, anchor(app, Part::Vitals)?)?;
    let top = m.position().y + (TOP * m.scale_factor()).round() as i32;
    Some(Anchor { x: m.position().x + m.size().width as i32 / 2, edge: top, from_top: true })
}

/// Where the player moved them, as long as that screen is connected.
pub(super) fn saved(app: &AppHandle) -> Option<Anchor> {
    let at = with(|s| s.settings.toasts).flatten()?;
    let inside = if at.from_top { at.edge } else { at.edge - 1 };
    app.monitor_from_point(at.x as f64, inside as f64).ok().flatten().map(|_| at)
}

/// Follows the vitals to another size and, until it is moved, to another screen.
pub fn follow(app: &AppHandle) {
    let part = Part::Toasts;
    let Some(w) = part.window(app) else { return };
    // Before the size changes: the window tells where it is.
    let Some((anchor, content)) = anchor(app, part).zip(with(|s| s.frame(part).content)) else { return };
    let _ = w.set_zoom(scale(part));
    place(&w, part, anchor, content);
}

/// Back to the top centre, where it follows the vitals again.
#[tauri::command(async)]
pub fn toasts_reset(app: AppHandle) {
    if locked() {
        return;
    }
    with(|s| {
        s.frame(Part::Toasts).anchor = None;
        s.settings.toasts = None;
    });
    save_settings();
    let _ = app.emit_to(WINDOW, "vitals-from-top", true);
    follow(&app);
}
