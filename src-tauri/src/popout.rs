//! The live pages of the main window: the dashboard, the map and the telemetry
//! inspector. The first two can move to a window of their own, for a second
//! screen; the main window then only says where they went.
//!
//! A page gets its data only while a window shows it. It asks for a first
//! snapshot when it opens and says [`page_left`] when it goes.

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::{dashboard, inspector, starmap, window};

/// The pages with a window of their own: the window's label is the page's name.
const PAGES: [(&str, &str); 2] = [(dashboard::WINDOW, "Fleetyards Overlay · Dashboard"), (starmap::WINDOW, "Fleetyards Overlay · Map")];

/// The window `page` moved to, if it did.
pub fn window(app: &AppHandle, page: &str) -> Option<WebviewWindow> {
    PAGES.iter().find(|(p, _)| *p == page).and_then(|(p, _)| app.get_webview_window(p))
}

pub fn focus(w: &WebviewWindow) -> Result<(), String> {
    let _ = w.unminimize();
    let _ = w.show();
    w.set_focus().map_err(|e| e.to_string())
}

/// Must not run on the main thread: creating a window in an event handler or a
/// synchronous command can deadlock on Windows.
pub fn create(app: &AppHandle, page: &str, focused: bool) -> Result<(), String> {
    let (label, title) = PAGES.iter().find(|(p, _)| *p == page).ok_or("this page has no window of its own")?;
    WebviewWindowBuilder::new(app, *label, WebviewUrl::App("index.html".into()))
        .title(*title)
        .inner_size(1100.0, 780.0)
        .min_inner_size(520.0, 400.0)
        .focused(focused)
        .build()
        .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    crate::focus::refresh(app);
    changed(app, None);
    Ok(())
}

fn list(app: &AppHandle, closed: Option<&str>) -> Vec<&'static str> {
    PAGES.iter().map(|(p, _)| *p).filter(|p| Some(*p) != closed && app.get_webview_window(p).is_some()).collect()
}

/// `closed` may still be listed while its window goes.
fn changed(app: &AppHandle, closed: Option<&str>) {
    let _ = app.emit_to(window::WINDOW, "popouts", list(app, closed));
}

fn leave(label: &str, page: &str) {
    match page {
        dashboard::WINDOW => dashboard::leave(label),
        starmap::WINDOW => starmap::leave(label),
        inspector::PAGE => inspector::leave(),
        _ => {}
    }
}

/// A closed window can't say that it left its page.
pub fn window_closed(app: &AppHandle, label: &str) {
    if label == window::WINDOW {
        for page in [dashboard::WINDOW, starmap::WINDOW, inspector::PAGE] {
            leave(label, page);
        }
    } else if PAGES.iter().any(|(p, _)| *p == label) {
        leave(label, label);
        changed(app, Some(label));
    }
}

#[tauri::command]
pub fn page_left(window: WebviewWindow, page: String) {
    leave(window.label(), &page);
}

/// The pages that are in a window of their own.
#[tauri::command]
pub fn popouts(app: AppHandle) -> Vec<&'static str> {
    list(&app, None)
}

/// Async on purpose, see [`create`].
#[tauri::command(async)]
pub fn popout_open(app: AppHandle, page: String, focused: bool) -> Result<(), String> {
    match window(&app, &page) {
        Some(w) => focus(&w),
        None => create(&app, &page, focused),
    }
}

#[tauri::command(async)]
pub fn popout_close(app: AppHandle, page: String) -> Result<(), String> {
    window(&app, &page).map_or(Ok(()), |w| w.close().map_err(|e| e.to_string()))
}
