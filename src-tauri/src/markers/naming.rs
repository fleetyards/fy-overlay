//! Asks for the name of a marker just saved: a small window over the game, like
//! the quick search. The marker is there already, so leaving it only keeps the
//! name of the place.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const WINDOW: &str = "marker-name";

#[derive(Serialize, Clone)]
pub struct Naming {
    id: String,
    /// What it is called until the player names it.
    name: String,
}

/// The marker asked about last, for a window that is only just loading.
static NAMING: Mutex<Option<Naming>> = Mutex::new(None);

/// Not for the main thread: creating a window in an event handler can deadlock
/// on Windows.
pub fn ask(app: &AppHandle, id: String, name: String) {
    let naming = Naming { id, name };
    *NAMING.lock().unwrap_or_else(|e| e.into_inner()) = Some(naming.clone());
    let window = match app.get_webview_window(WINDOW).map_or_else(|| create(app), Ok) {
        Ok(w) => w,
        Err(e) => return eprintln!("[markers] the name window: {e}"),
    };
    let _ = app.run_on_main_thread(move || {
        crate::bring_up(&window);
        let _ = window.emit_to(WINDOW, "marker-naming", naming);
    });
}

fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Fleetyards Overlay · Name the marker")
        .inner_size(560.0, 124.0)
        .center()
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    #[cfg(target_os = "linux")]
    crate::linux::prepare_search(&w);
    Ok(w)
}

#[tauri::command]
pub fn markers_naming() -> Option<Naming> {
    NAMING.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
