mod data;
mod hotkey;

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{Menu, MenuItem};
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

pub(crate) fn update_tray_label(app: &AppHandle) {
    if let Some(item) = app.try_state::<ShowItem>() {
        let _ = item.0.set_text(format!("Show ({})", hotkey::label()));
    }
}

#[tauri::command]
fn set_pinned(pinned: bool) {
    PINNED.store(pinned, Ordering::Relaxed);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            data::load_data,
            data::data_source,
            set_pinned,
            hotkey::get_hotkey,
            hotkey::capture_hotkey,
            hotkey::set_hotkey
        ])
        .setup(|app| {
            hotkey::install(app.handle());

            let show_item = MenuItem::with_id(app, "show", format!("Show ({})", hotkey::label()), true, None::<&str>)?;
            let hotkey_item = MenuItem::with_id(app, "hotkey", "Change hotkey…", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &hotkey_item, &quit_item])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Fleetyards Overlay")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show(app),
                    "hotkey" => {
                        show(app);
                        let _ = app.emit("capture-hotkey", ());
                    }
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
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Focused(false) if !PINNED.load(Ordering::Relaxed) => {
                let _ = window.hide();
            }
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
