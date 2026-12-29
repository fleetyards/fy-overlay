mod auth;
mod beacons;
mod blueprints;
mod contracts;
mod dashboard;
mod data;
mod enemies;
mod holo;
mod hotkey;
mod injuries;
mod missions;
mod outfit;
mod inspector;
#[cfg(target_os = "linux")]
mod linux;
mod markers;
mod notify;
mod session;
mod squad;
mod starmap;
mod startup;
mod sync;
mod telemetry;
mod theme;
mod update;
mod vitals;
mod window;

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::Wry;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

/// When set, the overlay stays open after it loses focus (e.g. clicking back into the game).
static PINNED: AtomicBool = AtomicBool::new(false);

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        hotkey::take_focus(&window);
        let _ = window.set_focus();
        let _ = app.emit("overlay-shown", ());
        enemies::look();
    }
}

pub(crate) fn toggle(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        let focused = hotkey::is_foreground(&window);
        // Pinned and behind the game: bring it back instead of hiding it.
        if visible && (focused || !PINNED.load(Ordering::Relaxed)) {
            let _ = window.hide();
        } else {
            show(app);
        }
    }
}

/// The tray's "Item search" entry names the current hotkey.
struct ShowItem(MenuItem<Wry>);

/// The tray's vitals HUD entries: shown, and move/lock.
struct VitalsItems(CheckMenuItem<Wry>, MenuItem<Wry>);

pub(crate) fn update_tray_vitals(app: &AppHandle) {
    if let Some(items) = app.try_state::<VitalsItems>() {
        let _ = items.0.set_checked(vitals::shown());
        let _ = items.1.set_enabled(vitals::shown());
        let key = hotkey::label_of(hotkey::Action::Hud);
        let text = if vitals::locked() { "Move vitals HUD" } else { "Lock vitals HUD" };
        let _ = items.1.set_text(if key.is_empty() { text.to_string() } else { format!("{text} ({key})") });
    }
    window::changed(app);
}

/// The tray's update entry, only there while an update is ready.
struct UpdateItem {
    menu: Menu<Wry>,
    item: MenuItem<Wry>,
    listed: AtomicBool,
}

pub(crate) fn update_tray_update(app: &AppHandle, ready: Option<&str>) {
    let Some(update) = app.try_state::<UpdateItem>() else { return };
    if let Some(version) = ready {
        let _ = update.item.set_text(format!("Update to {version} now"));
    }
    if update.listed.swap(ready.is_some(), Ordering::Relaxed) != ready.is_some() {
        let _ = if ready.is_some() { update.menu.prepend(&update.item) } else { update.menu.remove(&update.item) };
    }
}

pub(crate) fn update_tray_label(app: &AppHandle) {
    if let Some(item) = app.try_state::<ShowItem>() {
        let _ = item.0.set_text(format!("Item search ({})", hotkey::label()));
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
            if !hotkey::is_foreground(&window) && !PINNED.load(Ordering::Relaxed) {
                let _ = window.hide();
            }
        });
    });
}

/// Shows the quick search over the game.
#[tauri::command]
fn search_open(app: AppHandle) {
    show(&app);
}

#[tauri::command]
fn set_pinned(pinned: bool) {
    PINNED.store(pinned, Ordering::Relaxed);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Two overlays would both react to the hotkey.
    let Some(only) = startup::only() else { return };
    #[cfg(target_os = "linux")]
    linux::prepare();
    tauri::Builder::default()
        // Otherwise Tauri listens to raw keyboard input while the overlay has the
        // focus, and Windows then skips the hotkey's keyboard hook.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            data::load_data,
            data::data_source,
            data::ptu_available,
            set_pinned,
            search_open,
            hotkey::get_hotkey,
            hotkey::capture_hotkey,
            hotkey::set_hotkey,
            #[cfg(target_os = "linux")]
            hotkey::hotkey_desktop,
            #[cfg(target_os = "linux")]
            hotkey::hotkey_desktop_setup,
            sync::sync_status,
            sync::sync_account,
            sync::sync_connect,
            sync::sync_disconnect,
            sync::sync_set_settings,
            sync::sync_now,
            sync::sync_choose_vehicle,
            sync::sync_add_vehicle,
            sync::sync_dismiss,
            sync::sync_choose_blueprint,
            squad::squad_status,
            squad::squad_refresh,
            squad::squad_create,
            squad::squad_join,
            squad::squad_leave,
            squad::squad_set_sharing,
            squad::squad_set_location,
            squad::events::squad_join_event,
            squad::events::squad_set_join_events,
            beacons::beacons_status,
            beacons::beacons_refresh,
            beacons::beacons_here,
            beacons::beacons_send,
            beacons::beacons_close,
            beacons::beacons_respond,
            beacons::beacons_withdraw,
            beacons::beacons_decline,
            beacons::beacons_mute,
            enemies::enemies_list,
            enemies::enemies_add,
            enemies::enemies_set_note,
            enemies::enemies_remove,
            markers::markers_list,
            markers::markers_wait,
            markers::markers_stop_waiting,
            markers::markers_edit,
            markers::markers_remove,
            markers::markers_guide,
            markers::markers_code,
            markers::markers_import,
            markers::markers_auto_ship,
            contracts::contracts_load,
            dashboard::dashboard_open,
            dashboard::dashboard_snapshot,
            dashboard::dashboard_screens,
            dashboard::dashboard_full_screen,
            starmap::map_open,
            starmap::map_here,
            starmap::map_places,
            holo::holo_ship,
            holo::holo_model,
            holo::holo_body,
            holo::holo_outfit,
            holo::holo_piece,
            holo::holo_views,
            inspector::telemetry_open_dashboard,
            inspector::telemetry_snapshot,
            inspector::telemetry_set_recording,
            inspector::telemetry_open_recordings,
            telemetry::telemetry_set_passphrase,
            theme::theme_get,
            theme::theme_set,
            update::update_status,
            update::update_install,
            update::update_check,
            window::app_open,
            window::app_settings,
            window::app_set_startup,
            window::app_set_hud,
            window::app_set_hud_quantum,
            window::app_set_hud_place,
            window::app_set_hud_squad,
            window::app_set_dashboard_with_game,
            window::app_quit,
            window::app_transparent,
            window::app_move_hud,
            vitals::vitals_snapshot,
            vitals::vitals_locked,
            vitals::vitals_lock,
            vitals::vitals_fit,
            vitals::vitals_from_top,
            vitals::vitals_size,
            vitals::vitals_set_scale,
            vitals::vitals_pull_start,
            vitals::vitals_pull,
            vitals::vitals_pull_end,
            vitals::vitals_widen,
            vitals::vitals_other,
            vitals::vitals_nudge
        ])
        .setup(move |app| {
            #[cfg(target_os = "linux")]
            if let Some(search) = app.get_webview_window("main") {
                linux::prepare_search(&search);
            }
            #[cfg(target_os = "linux")]
            linux::watch_transparent(app.handle());
            only.listen(app.handle());
            theme::start(app.handle());
            if !startup::quiet() {
                window::open(app.handle(), None);
            }
            markers::start(app.handle());
            hotkey::install(app.handle());
            inspector::start(app.handle());
            dashboard::start(app.handle());
            starmap::start(app.handle());
            injuries::start();
            missions::start();
            sync::start(app.handle());
            squad::start(app.handle());
            enemies::start(app.handle());
            beacons::start(app.handle());
            vitals::start(app.handle());
            // FY_OVERLAY_DASHBOARD=1 opens the telemetry inspector at start.
            if std::env::var("FY_OVERLAY_DASHBOARD").is_ok_and(|v| v == "1") {
                let _ = inspector::telemetry_open_dashboard(app.handle().clone());
            }

            let open_item = MenuItem::with_id(app, "open", "Open Fleetyards Overlay", true, None::<&str>)?;
            let show_item = MenuItem::with_id(app, "show", format!("Item search ({})", hotkey::label()), true, None::<&str>)?;
            let dashboard_item = MenuItem::with_id(app, "dashboard", "Dashboard", true, None::<&str>)?;
            let map_item = MenuItem::with_id(app, "map", "Map", true, None::<&str>)?;
            let telemetry_item = MenuItem::with_id(app, "telemetry", "Telemetry inspector", true, None::<&str>)?;
            let vitals_item = CheckMenuItem::with_id(app, "vitals", "Vitals HUD", true, vitals::shown(), None::<&str>)?;
            let vitals_move_item = MenuItem::with_id(app, "vitals-move", "Move vitals HUD", true, None::<&str>)?;
            let update_item = MenuItem::with_id(app, "update", "", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &open_item,
                    &show_item,
                    &dashboard_item,
                    &map_item,
                    &vitals_item,
                    &vitals_move_item,
                    &telemetry_item,
                    &PredefinedMenuItem::separator(app)?,
                    &quit_item,
                ],
            )?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Fleetyards Overlay")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => show(app),
                    "open" => window::open(app, None),
                    // These create a window. Tauri warns that doing so in an
                    // event handler can deadlock on Windows, so use a thread.
                    "dashboard" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = dashboard::dashboard_open(app) {
                                eprintln!("[dashboard] {e}");
                            }
                        });
                    }
                    "map" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = starmap::map_open(app) {
                                eprintln!("[map] {e}");
                            }
                        });
                    }
                    "telemetry" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = inspector::telemetry_open_dashboard(app) {
                                eprintln!("[telemetry] inspector: {e}");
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
                    "vitals-move" => {
                        let app = app.clone();
                        std::thread::spawn(move || vitals::set_locked(&app, !vitals::locked()));
                    }
                    "update" => update::update_install(app.clone()),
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
                        window::open(tray.app_handle(), None);
                    }
                })
                .build(app)?;
            app.manage(ShowItem(show_item));
            app.manage(VitalsItems(vitals_item, vitals_move_item));
            update_tray_vitals(app.handle());
            app.manage(UpdateItem { menu, item: update_item, listed: AtomicBool::new(false) });
            update::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // These are ordinary windows: they close for real and never auto-hide.
            WindowEvent::Destroyed if window.label() == inspector::WINDOW => inspector::window_closed(),
            WindowEvent::Destroyed if window.label() == dashboard::WINDOW => dashboard::window_closed(),
            WindowEvent::Destroyed if window.label() == starmap::WINDOW => starmap::window_closed(),
            // So does the main window; a hotkey being recorded there would stay paused.
            WindowEvent::Destroyed if window.label() == window::WINDOW => hotkey::capture_hotkey(false),
            WindowEvent::Moved(_) if vitals::Part::of(window.label()).is_some() => {
                if let Some(part) = vitals::Part::of(window.label()) {
                    vitals::moved(window.app_handle(), part);
                }
            }
            // Only the quick search hides by itself.
            _ if window.label() != "main" => {}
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
