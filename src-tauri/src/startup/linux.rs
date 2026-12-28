//! The entry goes into the user's XDG autostart folder. The switches of the
//! desktops (GNOME Tweaks, KDE's settings) are respected: an entry switched off
//! there counts as off.

use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tauri::AppHandle;

use super::{name, quiet, QUIET};

/// Opens or closes the quick search of the running overlay: for a shortcut in
/// the desktop's own settings, on a Wayland desktop without the portal.
const SEARCH: &str = "--search";

fn xdg(var: &str, default: &str) -> Option<PathBuf> {
    let set = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute());
    set.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(default)))
}

/// What starts this overlay again: the AppImage, not the program mounted from it.
fn program() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok())
}

/// A program for an `Exec=` line, quoted as the desktop entry specification asks.
fn quoted(program: &Path) -> String {
    let mut out = String::from("\"");
    for c in program.to_string_lossy().chars() {
        match c {
            // Escaped once for the quotes and once more for the file.
            '"' | '`' | '$' => out.extend(['\\', '\\', c]),
            '\\' => out.push_str(r"\\\\"),
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out + "\""
}

/// The command that opens the quick search, to copy into a desktop's settings.
pub fn search_command() -> String {
    let program = program().unwrap_or_else(|| "fy-overlay".into());
    format!("'{}' {SEARCH}", program.to_string_lossy().replace('\'', r"'\''"))
}

fn entry_file(name: &str) -> Option<PathBuf> {
    Some(xdg("XDG_CONFIG_HOME", ".config")?.join("autostart").join(format!("{name}.desktop")))
}

fn on(entry: &str) -> bool {
    !entry.lines().any(|l| {
        let l = l.replace(' ', "").to_ascii_lowercase();
        l == "hidden=true" || l == "x-gnome-autostart-enabled=false"
    })
}

pub fn is_enabled(name: &str) -> bool {
    entry_file(name).and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|e| on(&e))
}

pub fn enable(name: &str, on: bool) -> Result<(), String> {
    let file = entry_file(name).ok_or("no home folder")?;
    if !on {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    let program = program().ok_or("the overlay's own path is unknown")?;
    let entry = format!("[Desktop Entry]\nType=Application\nName={name}\nExec={} {QUIET}\nTerminal=false\n", quoted(&program));
    std::fs::create_dir_all(file.parent().unwrap()).and_then(|()| std::fs::write(file, entry)).map_err(|e| e.to_string())
}

/// The portals only accept an app whose ID belongs to a desktop entry. The
/// packages' entry is named after the product and an AppImage has none, so
/// leave one that no menu shows.
pub fn introduce(id: &str) -> std::io::Result<()> {
    let (Some(data), Some(program)) = (xdg("XDG_DATA_HOME", ".local/share"), program()) else { return Ok(()) };
    let dir = data.join("applications");
    let file = dir.join(format!("{id}.desktop"));
    let entry =
        format!("[Desktop Entry]\nType=Application\nName=Fleetyards Overlay\nExec={}\nNoDisplay=true\nTerminal=false\n", quoted(&program));
    if std::fs::read_to_string(&file).is_ok_and(|old| old == entry) {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    std::fs::write(file, entry)
}

/// Held by the running overlay. A second start connects, so that one opens
/// instead.
pub struct Only(Option<UnixListener>);

/// `None` if the overlay is already running; it has been asked to open then,
/// unless the system started this one.
pub fn only() -> Option<Only> {
    // An abstract socket: it goes away with the process, whatever ends it.
    let user = std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or_default();
    let Ok(address) = SocketAddr::from_abstract_name(format!("net.fleetyards.overlay {user} {}", name())) else {
        return Some(Only(None));
    };
    match UnixListener::bind_addr(&address) {
        Ok(listener) => Some(Only(Some(listener))),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            let ask = if std::env::args().any(|a| a == SEARCH) { "search" } else { "open" };
            if !quiet() {
                if let Err(e) = UnixStream::connect_addr(&address).and_then(|mut s| s.write_all(ask.as_bytes())) {
                    eprintln!("fy-overlay: it already runs, but doesn't answer: {e}");
                }
            }
            None
        }
        Err(_) => Some(Only(None)),
    }
}

impl Only {
    /// Opens the overlay whenever it is started again.
    pub fn listen(self, app: &AppHandle) {
        let Some(listener) = self.0 else { return };
        let app = app.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let mut ask = String::new();
                let _ = stream.take(16).read_to_string(&mut ask);
                if ask == "search" {
                    crate::hotkey::fire(crate::hotkey::Action::Search);
                } else {
                    crate::window::open(&app, None);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_the_program() {
        assert_eq!(quoted(Path::new("/home/a b/Overlay.AppImage")), r#""/home/a b/Overlay.AppImage""#);
        assert_eq!(quoted(Path::new(r#"/100%/$a"b\c"#)), r#""/100%%/\\$a\\"b\\\\c""#);
    }

    #[test]
    fn respects_the_desktops_own_switch() {
        assert!(on("[Desktop Entry]\nName=Overlay\nX-GNOME-Autostart-enabled=true\n"));
        assert!(!on("[Desktop Entry]\nHidden=true\n"));
        assert!(!on("[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n"));
    }

    #[test]
    fn registers_and_removes_itself() {
        let name = format!("Fleetyards Overlay test {}", std::process::id());
        assert!(!is_enabled(&name));
        enable(&name, true).unwrap();
        let registered = is_enabled(&name);
        enable(&name, false).unwrap();
        assert!(registered && !is_enabled(&name));
        // Switching off twice is fine.
        enable(&name, false).unwrap();
    }
}
