//! The main window: everything live, like the dashboard, the map and squads, and
//! the settings, one page each. An ordinary window, apart from the quick search
//! that opens over the game.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::{dashboard, hotkey, place, popout, startup, vitals};

pub const WINDOW: &str = "app";
/// In CSS pixels.
pub const SIZE: (f64, f64) = (1180.0, 720.0);

/// Opens the window, on `page` if given, or the page's own window if it is in
/// one. Must not run on the main thread:
/// creating a window in an event handler can deadlock on Windows.
fn open_now(app: &AppHandle, page: Option<&str>) -> Result<(), String> {
    // Pinned, the quick search would stay on top of it.
    if let Some(search) = app.get_webview_window("main") {
        let _ = search.hide();
    }
    if let Some(w) = page.and_then(|p| popout::window(app, p)) {
        return popout::focus(&w);
    }
    if let Some(w) = app.get_webview_window(WINDOW) {
        if let Some(page) = page {
            let _ = app.emit_to(WINDOW, "open-page", page);
        }
        let _ = w.unminimize();
        let _ = w.show();
        hotkey::take_focus(&w);
        return w.set_focus().map_err(|e| e.to_string());
    }
    let url = page.map_or("index.html".into(), |p| format!("index.html#{p}"));
    let w = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App(url.into()))
        .title("Fleetyards Overlay")
        .inner_size(SIZE.0, SIZE.1)
        // As wide as an upright Edge.
        .min_inner_size(720.0, 480.0)
        .center()
        // Until it is where it was last.
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    place::restore(&w);
    w.show().map_err(|e| e.to_string())?;
    let focused = w.set_focus().map_err(|e| e.to_string());
    // Windows may leave the game in front.
    #[cfg(windows)]
    crate::focus::refresh(app);
    focused
}

pub fn open(app: &AppHandle, page: Option<&'static str>) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = open_now(&app, page) {
            eprintln!("[window] {e}");
        }
    });
}

/// On screen, not minimized.
pub fn in_use(app: &AppHandle) -> bool {
    app.get_webview_window(WINDOW)
        .is_some_and(|w| w.is_visible().unwrap_or(true) && !w.is_minimized().unwrap_or(false))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    version: String,
    startup: bool,
    hud: bool,
    hud_locked: bool,
    hud_quantum: bool,
    hud_place: bool,
    hud_scale: f64,
    hud_squad: bool,
    hud_squad_scale: f64,
    dashboard_with_game: bool,
    /// Only on Windows, see [`crate::focus`].
    game_keeps_focus: bool,
}

fn settings(app: &AppHandle) -> Settings {
    Settings {
        version: app.package_info().version.to_string(),
        startup: startup::enabled(),
        hud: vitals::shown(),
        hud_locked: vitals::locked(),
        hud_quantum: vitals::quantum_shown(),
        hud_place: vitals::place_shown(),
        hud_scale: vitals::scale(vitals::Part::Vitals),
        hud_squad: vitals::squad_shown(),
        hud_squad_scale: vitals::scale(vitals::Part::Squad),
        dashboard_with_game: dashboard::opens_with_game(),
        #[cfg(windows)]
        game_keeps_focus: crate::focus::game_keeps(),
        #[cfg(not(windows))]
        game_keeps_focus: false,
    }
}

/// The tray can change these too.
pub fn changed(app: &AppHandle) {
    let _ = app.emit_to(WINDOW, "settings", settings(app));
}

/// Async on purpose, see [`open_now`].
#[tauri::command(async)]
pub fn app_open(app: AppHandle, page: Option<String>) -> Result<(), String> {
    open_now(&app, page.as_deref())
}

#[tauri::command(async)]
pub fn app_settings(app: AppHandle) -> Settings {
    settings(&app)
}

#[tauri::command(async)]
pub fn app_set_startup(app: AppHandle, on: bool) -> Result<Settings, String> {
    startup::set_enabled(on)?;
    Ok(settings(&app))
}

#[tauri::command(async)]
pub fn app_set_hud(app: AppHandle, on: bool) -> Settings {
    vitals::set_shown(&app, on);
    settings(&app)
}

#[tauri::command(async)]
pub fn app_set_hud_quantum(app: AppHandle, on: bool) -> Settings {
    vitals::set_quantum_shown(on);
    settings(&app)
}

#[tauri::command(async)]
pub fn app_set_hud_place(app: AppHandle, on: bool) -> Settings {
    vitals::set_place_shown(on);
    settings(&app)
}

#[tauri::command(async)]
pub fn app_set_hud_squad(app: AppHandle, on: bool) -> Settings {
    vitals::set_squad_shown(&app, on);
    settings(&app)
}

#[tauri::command(async)]
pub fn app_set_dashboard_with_game(app: AppHandle, on: bool) -> Result<Settings, String> {
    dashboard::set_opens_with_game(&app, on)?;
    Ok(settings(&app))
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn app_set_game_keeps_focus(app: AppHandle, on: bool) -> Result<Settings, String> {
    crate::focus::set_game_keeps(&app, on)?;
    Ok(settings(&app))
}

/// Whether the desktop can show see-through windows; the overlays' corners are
/// only round then.
#[tauri::command(async)]
pub fn app_transparent(app: AppHandle) -> bool {
    #[cfg(target_os = "linux")]
    return crate::linux::transparent(&app);
    #[cfg(windows)]
    {
        let _ = app;
        true
    }
}

/// For desktops that show no tray icons, like GNOME.
#[tauri::command]
pub fn app_quit(app: AppHandle) {
    place::keep(&app);
    app.exit(0);
}

/// Unlocked, the HUD is on screen to be moved, also without the game.
#[tauri::command(async)]
pub fn app_move_hud(app: AppHandle, on: bool) -> Settings {
    vitals::set_locked(&app, !on);
    settings(&app)
}
