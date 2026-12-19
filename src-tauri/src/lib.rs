mod auth;
mod data;
mod hotkey;
mod inspector;
mod session;
mod squad;
mod startup;
mod sync;
mod telemetry;
mod update;
mod vitals;

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::Wry;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

/// When set, the overlay stays open after it loses focus (e.g. clicking back into the game).
static PINNED: AtomicBool = AtomicBool::new(false);

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        if let Ok(hwnd) = window.hwnd() {
            hotkey::take_focus(hwnd.0 as _);
        }
        let _ = window.set_focus();
        let _ = app.emit("overlay-shown", ());
    }
}

pub(crate) fn toggle(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        // The webview's own focus flag lags behind; ask Windows instead.
        let focused = window.hwnd().map(|h| hotkey::is_foreground(h.0 as _)).unwrap_or(false);
        // Pinned and behind the game: bring it back instead of hiding it.
        if visible && (focused || !PINNED.load(Ordering::Relaxed)) {
            let _ = window.hide();
        } else {
            show(app);
        }
    }
}

/// The tray's "Show" entry names the current hotkey.
struct ShowItem(MenuItem<Wry>);

/// The tray's vitals HUD entries: shown, and move/lock.
struct VitalsItems(CheckMenuItem<Wry>, MenuItem<Wry>);

pub(crate) fn update_tray_vitals(app: &AppHandle) {
    if let Some(items) = app.try_state::<VitalsItems>() {
        let _ = items.0.set_checked(vitals::shown());
        let _ = items.1.set_enabled(vitals::visible());
        let _ = items.1.set_text(if vitals::locked() { "Move vitals HUD" } else { "Lock vitals HUD" });
    }
}

/// The tray's update entry: looks for an update, or installs the one found.
struct UpdateItem(MenuItem<Wry>);

pub(crate) fn update_tray_update(app: &AppHandle, text: &str, enabled: bool) {
    if let Some(item) = app.try_state::<UpdateItem>() {
        let _ = item.0.set_text(text);
        let _ = item.0.set_enabled(enabled);
    }
}

pub(crate) fn update_tray_label(app: &AppHandle) {
    if let Some(item) = app.try_state::<ShowItem>() {
        let _ = item.0.set_text(format!("Show ({})", hotkey::label()));
    }
}

/// Hides the overlay once another window really has the focus. While the
/// overlay opens, focus moves between its window and the page inside for a
/// moment; hiding right then would close it again.
fn hide_if_left(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(window) = handle.get_webview_window("main") else { return };
            let focused = window.hwnd().map(|h| hotkey::is_foreground(h.0 as _)).unwrap_or(false);
            if !focused && !PINNED.load(Ordering::Relaxed) {
                let _ = window.hide();
            }
        });
    });
}

#[tauri::command]
fn set_pinned(pinned: bool) {
    PINNED.store(pinned, Ordering::Relaxed);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Two overlays would both react to the hotkey.
    let Some(only) = startup::only() else { return };
    tauri::Builder::default()
        // Otherwise Tauri listens to raw keyboard input while the overlay has the
        // focus, and Windows then skips the hotkey's keyboard hook.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            data::load_data,
            data::data_source,
            set_pinned,
            hotkey::get_hotkey,
            hotkey::capture_hotkey,
            hotkey::set_hotkey,
            sync::sync_status,
            sync::sync_connect,
            sync::sync_disconnect,
            sync::sync_set_settings,
            sync::sync_now,
            sync::sync_choose_vehicle,
            sync::sync_add_vehicle,
            sync::sync_dismiss,
            squad::squad_status,
            squad::squad_refresh,
            squad::squad_create,
            squad::squad_join,
            squad::squad_leave,
            squad::squad_set_sharing,
            squad::squad_set_location,
            inspector::telemetry_open_dashboard,
            inspector::telemetry_snapshot,
            inspector::telemetry_set_recording,
            inspector::telemetry_open_recordings,
            telemetry::telemetry_set_passphrase,
            update::update_status,
            update::update_install,
            vitals::vitals_snapshot,
            vitals::vitals_locked,
            vitals::vitals_lock,
            vitals::vitals_extend
        ])
        .setup(move |app| {
            only.listen(app.handle());
            if !startup::quiet() {
                show(app.handle());
            }
            hotkey::install(app.handle());
            inspector::start(app.handle());
            sync::start(app.handle());
            squad::start(app.handle());
            vitals::start(app.handle());
            // FY_OVERLAY_DASHBOARD=1 opens the telemetry dashboard at start.
            if std::env::var("FY_OVERLAY_DASHBOARD").is_ok_and(|v| v == "1") {
                let _ = inspector::telemetry_open_dashboard(app.handle().clone());
            }

            let show_item = MenuItem::with_id(app, "show", format!("Show ({})", hotkey::label()), true, None::<&str>)?;
            let hotkey_item = MenuItem::with_id(app, "hotkey", "Change hotkey…", true, None::<&str>)?;
            let telemetry_item = MenuItem::with_id(app, "telemetry", "Telemetry dashboard", true, None::<&str>)?;
            let vitals_item = CheckMenuItem::with_id(app, "vitals", "Vitals HUD", true, vitals::shown(), None::<&str>)?;
            let vitals_move_item = MenuItem::with_id(app, "vitals-move", "Move vitals HUD", false, None::<&str>)?;
            let startup_item =
                CheckMenuItem::with_id(app, "startup", "Start with Windows", true, startup::enabled(), None::<&str>)?;
            let update_item = MenuItem::with_id(app, "update", "", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&show_item, &hotkey_item, &vitals_item, &vitals_move_item, &telemetry_item, &startup_item, &update_item, &quit_item],
            )?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Fleetyards Overlay")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => show(app),
                    "hotkey" => {
                        show(app);
                        let _ = app.emit("capture-hotkey", ());
                    }
                    // These two create a window. Tauri warns that doing so in an
                    // event handler can deadlock on Windows, so use a thread.
                    "telemetry" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = inspector::telemetry_open_dashboard(app) {
                                eprintln!("[telemetry] dashboard: {e}");
                            }
                        });
                    }
                    "vitals" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            vitals::set_shown(&app, !vitals::shown());
                            update_tray_vitals(&app);
                        });
                    }
                    "startup" => {
                        if let Err(e) = startup::set_enabled(!startup::enabled()) {
                            eprintln!("[startup] {e}");
                        }
                        // The click has flipped the mark already; show what really is.
                        let _ = startup_item.set_checked(startup::enabled());
                    }
                    "update" => update::clicked(app),
                    "vitals-move" => vitals::set_locked(app, !vitals::locked()),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show(tray.app_handle());
                    }
                })
                .build(app)?;
            app.manage(ShowItem(show_item));
            app.manage(VitalsItems(vitals_item, vitals_move_item));
            update_tray_vitals(app.handle());
            app.manage(UpdateItem(update_item));
            update::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // The dashboard is an ordinary window: it closes for real and never auto-hides.
            WindowEvent::Destroyed if window.label() == inspector::WINDOW => inspector::window_closed(),
            _ if window.label() == inspector::WINDOW => {}
            // The vitals HUD never takes focus and stays up until turned off in the tray.
            _ if window.label() == vitals::WINDOW => {}
            WindowEvent::Focused(false) if !PINNED.load(Ordering::Relaxed) => hide_if_left(window.app_handle()),
            WindowEvent::CloseRequested { api, .. } => {
                // Closing only hides; the tray icon's Quit ends the app.
                api.prevent_close();
                let _ = window.hide();
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("error while running fy-overlay");
}
