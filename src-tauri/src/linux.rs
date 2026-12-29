//! What the windows need on Linux.
//!
//! Wayland has no way for a program to place its windows, keep them above a
//! game or see which window is in front. So the overlay's windows go through
//! XWayland, which the Wayland desktops bring along and the game usually runs
//! in as well: there all of this works, above native Wayland windows too.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use gtk::prelude::*;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt, EventMask, StackMode, Window};
use x11rb::rust_connection::RustConnection;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
        _NET_WM_NAME,
        UTF8_STRING,
    }
}

pub struct X {
    pub conn: RustConnection,
    pub root: Window,
    atoms: Atoms,
}

/// The connection to the X server, or XWayland; `None` without either.
pub fn x() -> Option<&'static X> {
    static X11: OnceLock<Option<X>> = OnceLock::new();
    X11.get_or_init(|| {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots[screen].root;
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        Some(X { conn, root, atoms })
    })
    .as_ref()
}

pub fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

/// Must run before GTK starts and before there are other threads.
pub fn prepare() {
    let unset = |k: &str| std::env::var_os(k).is_none();
    if unset("GDK_BACKEND") && std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
        std::env::set_var("GDK_BACKEND", "x11");
    }
    // WebKitGTK's windows can stay empty with NVIDIA's driver otherwise.
    if unset("WEBKIT_DISABLE_DMABUF_RENDERER") && Path::new("/proc/driver/nvidia").exists() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

impl X {
    fn property(&self, window: Window, name: u32, kind: u32) -> Option<Vec<u8>> {
        let reply = self.conn.get_property(false, window, name, kind, 0, 256).ok()?.reply().ok()?;
        (!reply.value.is_empty()).then_some(reply.value)
    }

    fn number(&self, window: Window, name: u32, kind: AtomEnum) -> Option<u32> {
        self.property(window, name, kind.into())?.get(..4)?.try_into().ok().map(u32::from_ne_bytes)
    }

    /// The window in front. `None` too while a native Wayland window is.
    fn active(&self) -> Option<Window> {
        self.number(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW).filter(|w| *w != 0)
    }

    pub fn game_in_front(&self) -> bool {
        let Some(w) = self.active() else { return false };
        // Wine names the window's class after the program, Proton after the Steam app.
        let class = self.property(w, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into()).unwrap_or_default();
        if class.split(|b| *b == 0).any(|c| c.eq_ignore_ascii_case(b"starcitizen.exe")) {
            return true;
        }
        let pid = self.number(w, self.atoms._NET_WM_PID, AtomEnum::CARDINAL);
        if pid.is_some() && pid == crate::telemetry::game_pid() {
            return true;
        }
        // In a sandbox the window's process ID is another one.
        self.property(w, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING).is_some_and(|t| t.trim_ascii() == b"Star Citizen")
    }

    /// Asks for the focus the way a taskbar does. Desktops ignore a program
    /// that asks for its own window while another one is in use.
    fn activate(&self, window: Window) {
        let event = ClientMessageEvent::new(32, window, self.atoms._NET_ACTIVE_WINDOW, [2, x11rb::CURRENT_TIME, 0, 0, 0]);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.conn.send_event(false, self.root, to, event);
        let _ = self.conn.flush();
    }
}

/// The window's X ID. Only for the main thread, as everything with GTK.
fn id(window: &gtk::ApplicationWindow) -> Option<Window> {
    let w = window.window()?.downcast::<gdkx11::X11Window>().ok()?;
    Some(w.xid() as Window)
}

/// Runs `f` on the main thread and waits for it.
fn on_main<R: Send + 'static>(window: &WebviewWindow, f: impl FnOnce(gtk::ApplicationWindow) -> R + Send + 'static) -> Option<R> {
    let (tx, rx) = std::sync::mpsc::channel();
    let w = window.clone();
    let run = move || {
        if let Ok(gtk) = w.gtk_window() {
            let _ = tx.send(f(gtk));
        }
    };
    window.app_handle().run_on_main_thread(run).ok()?;
    rx.recv().ok()
}

/// Whether the window has the focus.
pub fn is_foreground(window: &WebviewWindow) -> bool {
    on_main(window, |w| match (x(), id(&w)) {
        (Some(x), Some(id)) => x.active() == Some(id),
        _ => w.is_active(),
    })
    .unwrap_or(false)
}

/// Shows the window and moves the keyboard focus from the game to it.
pub fn take_focus(window: &WebviewWindow) {
    on_main(window, |w| {
        w.show_all();
        w.present();
        if let (Some(x), Some(id)) = (x(), id(&w)) {
            // The window has to be there before it can be activated.
            w.display().sync();
            x.activate(id);
        }
    });
}

/// Whether windows can be see-through. Without a compositor on X11 they can't,
/// and what should be is black.
fn composited() -> bool {
    gtk::gdk::Screen::default().is_none_or(|s| s.is_composited())
}

pub fn transparent(app: &AppHandle) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = app.run_on_main_thread(move || {
        let _ = tx.send(composited());
    });
    rx.recv().unwrap_or(true)
}

/// Compositors can be switched at any time, and some people do to play.
pub fn watch_transparent(app: &AppHandle) {
    let app = app.clone();
    if let Some(screen) = gtk::gdk::Screen::default() {
        screen.connect_composited_changed(move |s| {
            let _ = app.emit("transparent", s.is_composited());
        });
    }
}

/// The quick search changes its height, which GTK only lets resizable windows
/// do. As a dialog, tiling desktops let it float.
pub fn prepare_search(window: &WebviewWindow) {
    on_main(window, |w| {
        w.set_type_hint(gtk::gdk::WindowTypeHint::Dialog);
        w.set_resizable(true);
    });
}

/// The HUD's windows while the desktop leaves them alone.
static FLOATING: Mutex<Vec<Window>> = Mutex::new(Vec::new());

/// Takes the HUD out of the desktop's hands, or gives it back to be dragged.
/// Desktops put a fullscreen window above all others, "always on top" or not;
/// only windows they don't manage stay above it.
pub fn float(window: &WebviewWindow, on: bool) {
    on_main(window, move |w| {
        w.realize();
        let (Some(gdk), Some(id)) = (w.window(), id(&w)) else { return };
        // This only counts when a window appears.
        let shown = gdk.is_visible();
        if shown {
            gdk.hide();
        }
        gdk.set_override_redirect(on);
        if let Ok(mut floating) = FLOATING.lock() {
            floating.retain(|f| *f != id);
            if on {
                floating.push(id);
            }
        }
        if shown {
            gdk.show();
        }
    });
}

/// Puts the window at `x`, `y` with the given size, in physical pixels.
pub fn place(window: &WebviewWindow, x: i32, y: i32, width: i32, height: i32) {
    on_main(window, move |w| {
        let scale = w.scale_factor() as f64;
        let css = |px: i32| (px as f64 / scale).round() as i32;
        w.set_size_request(css(width), css(height));
        w.resize(css(width), css(height));
        w.move_(css(x), css(y));
    });
}

/// Keeps the HUD above the game: on X11 the window that gets the focus is
/// raised above the ones the desktop doesn't manage. Only above the game, so
/// the HUD never covers a lock screen.
pub fn raise_hud() {
    let ids = FLOATING.lock().map(|f| f.clone()).unwrap_or_default();
    let Some(x) = x().filter(|x| !ids.is_empty() && x.game_in_front()) else { return };
    for id in ids {
        let _ = x.conn.configure_window(id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
    }
    let _ = x.conn.flush();
}
