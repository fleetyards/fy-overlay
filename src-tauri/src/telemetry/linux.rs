//! Process and port lookups in /proc. On Linux the game runs in Wine or
//! Proton: the process carries its Windows path as the command line, and its
//! files are found through the Wine prefix.

use super::Game;
use std::collections::HashSet;
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const EXE: &str = "StarCitizen.exe";

fn proc(pid: u32, file: &str) -> PathBuf {
    PathBuf::from(format!("/proc/{pid}/{file}"))
}

fn pids() -> impl Iterator<Item = u32> {
    fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok())
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or_default()
}

/// The game's path in a command line: its first word, or the second while
/// Wine's loader is still in front.
fn game_path(cmdline: &[u8]) -> Option<String> {
    let mut words = cmdline.split(|b| *b == 0).map(String::from_utf8_lossy);
    let first = words.next()?;
    let path = if file_name(&first).starts_with("wine") { words.next()? } else { first };
    file_name(&path).eq_ignore_ascii_case(EXE).then(|| path.into_owned())
}

pub fn find_game() -> Option<Game> {
    let (pid, path) = pids().find_map(|pid| Some((pid, game_path(&fs::read(proc(pid, "cmdline")).ok()?)?)))?;
    Some(Game { pid, exe: host_path(pid, &path).or_else(|| mapped(pid)).unwrap_or_default() })
}

/// How long the process has been running.
pub fn process_age(pid: u32) -> Option<Duration> {
    let stat = fs::read_to_string(proc(pid, "stat")).ok()?;
    // The name before the last bracket may have spaces; the start time is field 22,
    // in ticks since boot. The kernel reports 100 of them per second.
    let ticks: f64 = stat.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()?;
    let uptime: f64 = fs::read_to_string("/proc/uptime").ok()?.split_whitespace().next()?.parse().ok()?;
    Some(Duration::from_secs_f64((uptime - ticks / 100.0).max(0.0)))
}

fn env(pid: u32, name: &str) -> Option<String> {
    let all = fs::read(proc(pid, "environ")).ok()?;
    let found = all.split(|b| *b == 0).find_map(|v| v.strip_prefix(name.as_bytes())?.strip_prefix(b"="))?;
    Some(String::from_utf8_lossy(found).into_owned()).filter(|v| !v.is_empty())
}

/// The game's Wine prefix, as this process sees it. A sandboxed game (Flatpak)
/// may have it somewhere else, so look through its own root too.
fn prefix(pid: u32) -> Option<PathBuf> {
    let dir = env(pid, "WINEPREFIX").or_else(|| env(pid, "HOME").map(|h| h + "/.wine"))?;
    let sandboxed = proc(pid, "root").join(dir.trim_start_matches('/'));
    [PathBuf::from(dir), sandboxed].into_iter().find(|p| p.join("dosdevices").is_dir())
}

/// `C:\…\StarCitizen.exe` → where that is on this computer.
fn host_path(pid: u32, path: &str) -> Option<PathBuf> {
    in_prefix(&prefix(pid)?, path)
}

fn in_prefix(prefix: &Path, path: &str) -> Option<PathBuf> {
    let (drive, rest) = path.split_once(':').filter(|(d, _)| d.len() == 1)?;
    let root = prefix.join("dosdevices").join(format!("{}:", drive.to_ascii_lowercase()));
    let file = resolve(&root, &rest.replace('\\', "/"));
    file.is_file().then_some(file)
}

/// The program as mapped into the process, if its command line doesn't help.
fn mapped(pid: u32) -> Option<PathBuf> {
    let maps = fs::read_to_string(proc(pid, "maps")).ok()?;
    let path = maps.lines().filter_map(|l| l.find('/').map(|i| &l[i..])).find(|p| file_name(p).eq_ignore_ascii_case(EXE))?;
    Some(PathBuf::from(path))
}

/// A file of the game. Windows ignores case and Linux doesn't, so take the
/// entry that only differs in case if the exact one isn't there.
pub fn resolve(root: &Path, file: &str) -> PathBuf {
    file.split('/').filter(|p| !p.is_empty()).fold(root.to_path_buf(), |dir, part| {
        let exact = dir.join(part);
        if exact.exists() {
            return exact;
        }
        let other = fs::read_dir(&dir).into_iter().flatten().flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part));
        other.map_or(exact, |e| e.path())
    })
}

/// The wineserver of the game's prefix. It opens the sockets for the programs
/// in it, which only hold them too once they used them.
fn wineserver(game: u32) -> Option<u32> {
    let dir = fs::metadata(prefix(game)?).ok()?;
    // It runs in a folder named after the prefix.
    let name = format!("server-{:x}-{:x}", dir.dev(), dir.ino());
    pids().find(|pid| {
        fs::read_to_string(proc(*pid, "comm")).is_ok_and(|c| c.starts_with("wineserver"))
            && fs::read_link(proc(*pid, "cwd")).is_ok_and(|d| d.file_name().is_some_and(|n| n == name.as_str()))
    })
}

fn sockets(pid: u32) -> HashSet<u64> {
    let inode = |link: PathBuf| link.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok();
    let fds = fs::read_dir(proc(pid, "fd")).into_iter().flatten().flatten();
    fds.filter_map(|fd| inode(fs::read_link(fd.path()).ok()?)).collect()
}

/// (host, port, inode) of the listening sockets in a /proc/net/tcp table.
fn listeners(table: &str) -> Vec<(String, u16, u64)> {
    let row = |line: &str| {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (addr, port) = f.get(1)?.split_once(':')?;
        if *f.get(3)? != "0A" {
            return None;
        }
        // The address is in words of the machine's own byte order.
        let words = addr.as_bytes().chunks(8).map(|w| u32::from_str_radix(std::str::from_utf8(w).ok()?, 16).ok());
        let bytes: Vec<u8> = words.collect::<Option<Vec<_>>>()?.into_iter().flat_map(u32::to_ne_bytes).collect();
        let host = match <[u8; 4]>::try_from(bytes.as_slice()) {
            Ok([0, 0, 0, 0]) => Ipv4Addr::LOCALHOST.to_string(),
            Ok(v4) => Ipv4Addr::from(v4).to_string(),
            Err(_) => match Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?) {
                ip if ip.is_unspecified() => "[::1]".to_string(),
                ip => ip.to_ipv4_mapped().map_or_else(|| format!("[{ip}]"), |v4| v4.to_string()),
            },
        };
        Some((host, u16::from_str_radix(port, 16).ok()?, f.get(9)?.parse().ok()?))
    };
    table.lines().skip(1).filter_map(row).collect()
}

/// (host, port) for every TCP port the game listens on.
pub fn listening_ports(pid: u32) -> Vec<(String, u16)> {
    let mut own = sockets(pid);
    if let Some(server) = wineserver(pid) {
        own.extend(sockets(server));
    }
    let mut out: Vec<(String, u16)> = Vec::new();
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        for (host, port, inode) in listeners(&fs::read_to_string(table).unwrap_or_default()) {
            if own.contains(&inode) && !out.iter().any(|(_, p)| *p == port) {
                out.push((host, port));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_the_game() {
        let exe = r"C:\Program Files\Roberts Space Industries\StarCitizen\LIVE\Bin64\StarCitizen.exe";
        assert_eq!(game_path(format!("{exe}\0-no_login_dialog\0").as_bytes()).as_deref(), Some(exe));
        assert_eq!(game_path(format!("/opt/wine/bin/wine64-preloader\0{exe}\0").as_bytes()).as_deref(), Some(exe));
        // The launcher, and programs that only mention the game.
        assert_eq!(game_path(b"C:\\RSI\\StarCitizen_Launcher.exe\0StarCitizen.exe\0"), None);
        assert_eq!(game_path(format!("/usr/bin/grep\0{exe}\0").as_bytes()), None);
        assert_eq!(game_path(b""), None);
    }

    #[test]
    fn finds_files_in_a_wine_prefix() {
        let prefix = std::env::temp_dir().join(format!("fy-overlay-prefix-{}", std::process::id()));
        let bin = prefix.join("drive_c/Games/StarCitizen/LIVE/Bin64");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(prefix.join("dosdevices")).unwrap();
        std::os::unix::fs::symlink("../drive_c", prefix.join("dosdevices/c:")).unwrap();
        fs::write(bin.join("StarCitizen.exe"), "").unwrap();
        fs::write(prefix.join("drive_c/Games/StarCitizen/LIVE/USER.cfg"), "").unwrap();

        let exe = in_prefix(&prefix, r"C:\games\StarCitizen\LIVE\bin64\StarCitizen.exe");
        let live = exe.as_ref().and_then(|e| Some(e.parent()?.parent()?.to_path_buf()));
        let cfg = live.map(|l| resolve(&l, "user.cfg"));
        let missing = in_prefix(&prefix, r"D:\StarCitizen.exe");
        fs::remove_dir_all(&prefix).unwrap();
        assert!(exe.unwrap().ends_with("LIVE/Bin64/StarCitizen.exe"));
        assert!(cfg.unwrap().ends_with("LIVE/USER.cfg"));
        assert_eq!(missing, None);
    }

    #[test]
    fn finds_the_ports_of_a_process() {
        let v4 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = v4.local_addr().unwrap().port();
        assert!(listening_ports(std::process::id()).contains(&("127.0.0.1".to_string(), port)));
    }

    #[test]
    fn reads_the_socket_tables() {
        let row = |addr: &str, state: &str| {
            format!("header\n   0: {addr}:0B7E 00000000:0000 {state} 00000000:00000000 00:00000000 00000000  1000        0 42 1\n")
        };
        let host = |addr: &str| listeners(&row(addr, "0A")).pop().unwrap();
        assert_eq!(host("0100007F"), ("127.0.0.1".into(), 2942, 42));
        assert_eq!(host("00000000").0, "127.0.0.1");
        assert_eq!(host("00000000000000000000000001000000").0, "[::1]");
        assert_eq!(host("0000000000000000FFFF00000100007F").0, "127.0.0.1");
        // A connection, not a listener.
        assert!(listeners(&row("0100007F", "01")).is_empty());
    }
}
