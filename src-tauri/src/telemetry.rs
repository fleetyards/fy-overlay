//! Reads Star Citizen's local telemetry service (`sc.game.telemetry.v1`,
//! 5.0+). The game only offers it after `server.game.telemetry.enabled 1` in
//! the console. Its port isn't fixed, so the overlay tries each TCP port the
//! game process listens on until one answers the service.
//!
//! Frames go through [`crate::session::Tracker`]; only its records leave this
//! module.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use serde::Serialize;
use tokio::sync::mpsc;
use tonic::transport::{Channel, Endpoint};

use crate::session::{Build, Output, Tracker};

pub mod pb {
    tonic::include_proto!("sc.game.telemetry.v1");
}

type Client = pb::game_telemetry_service_client::GameTelemetryServiceClient<Channel>;

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryStatus {
    /// "no-game", "not-enabled", "passphrase", "connected" or "error".
    pub state: String,
    pub detail: Option<String>,
    pub port: Option<u16>,
    pub game_version: Option<String>,
    pub channel: Option<String>,
    pub ship: Option<String>,
    /// Where the passphrase came from: "env", "pasted", "user.cfg" or "profile".
    pub passphrase_source: Option<String>,
}

pub enum Event {
    Status(TelemetryStatus),
    Records(Vec<Output>),
    /// The in-game player name; compared with the Fleetyards RSI handle, never uploaded.
    Player(String),
}

/// Runs for the app's lifetime.
pub async fn run(tx: mpsc::Sender<Event>) {
    let mut last = TelemetryStatus::default();
    let mut status = |s: TelemetryStatus, tx: &mpsc::Sender<Event>| {
        crate::inspector::status(&s);
        crate::vitals::status(&s);
        if s != last {
            last = s.clone();
            let _ = tx.try_send(Event::Status(s));
        }
    };
    loop {
        // FY_OVERLAY_TELEMETRY=host:port talks to that endpoint without looking for the
        // game process: for scripts/mock-game, which serves the 5.0 API from a recording.
        let fixed = std::env::var("FY_OVERLAY_TELEMETRY").ok().filter(|v| !v.is_empty());
        let game = match &fixed {
            Some(_) => Some(Game { pid: 0, exe: PathBuf::new() }),
            None => sys::find_game(),
        };
        let Some(game) = game else {
            status(TelemetryStatus { state: "no-game".into(), ..Default::default() }, &tx);
            tokio::time::sleep(Duration::from_secs(10)).await;
            continue;
        };
        let build = match &fixed {
            Some(_) => Build { version: "mock".into(), channel: "mock".into() },
            None => read_build(&game.exe),
        };
        let cfg = match &fixed {
            Some(_) => GameConfig::default(),
            None => read_config(&game.exe),
        };
        let found = passphrase(&cfg);
        let pass = found.as_ref().map(|(p, _)| p.clone());
        let base = TelemetryStatus {
            passphrase_source: found.map(|(_, src)| src.to_string()),
            game_version: Some(build.version.clone()).filter(|v| !v.is_empty()),
            channel: Some(build.channel.clone()).filter(|v| !v.is_empty()),
            ..Default::default()
        };
        let (port, client) = match find_service(game.pid, fixed.as_deref(), cfg.port, pass.as_deref()).await {
            Found::Service(port, client) => (port, client),
            Found::Locked(port) => {
                let detail = if pass.is_some() { "the game refused the passphrase" } else { "no passphrase found" };
                status(TelemetryStatus { state: "passphrase".into(), detail: Some(detail.into()), port: Some(port), ..base }, &tx);
                wait(Duration::from_secs(10)).await;
                continue;
            }
            Found::Nothing => {
                // A fixed endpoint that's gone stands for a closed game.
                let state = if fixed.is_some() { "no-game" } else { "not-enabled" };
                status(TelemetryStatus { state: state.into(), ..base }, &tx);
                wait(Duration::from_secs(15)).await;
                continue;
            }
        };
        status(TelemetryStatus { state: "connected".into(), port: Some(port), ..base.clone() }, &tx);
        let err = stream(client, pass.as_deref(), build, port, &base, &tx).await;
        status(TelemetryStatus { state: "error".into(), detail: Some(err), port: Some(port), ..base }, &tx);
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

/// The port 5.0 serves telemetry on (`<GameTelemetry> Local services server is running on 127.0.0.1:2942`)
/// unless `grpc.client.server.port` in user.cfg moves it.
const DEFAULT_PORT: u16 = 2942;

/// What the overlay needs from `<install>/<CHANNEL>/user.cfg`.
#[derive(Default, Debug)]
struct GameConfig {
    /// `grpc.client.server.port`
    port: Option<u16>,
    /// `server.game.telemetry.passphrase`
    passphrase: Option<String>,
    /// The channel folder, for the profile's passphrase.
    root: Option<PathBuf>,
}

fn read_config(exe: &Path) -> GameConfig {
    let Some(root) = exe.parent().and_then(Path::parent) else { return GameConfig::default() };
    let mut cfg = GameConfig { root: Some(root.to_path_buf()), ..Default::default() };
    let Ok(text) = std::fs::read_to_string(root.join("user.cfg")) else { return cfg };
    for line in text.lines() {
        let line = line.split([';']).next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim().trim_matches('"');
        match key.trim().to_ascii_lowercase().as_str() {
            "grpc.client.server.port" => cfg.port = value.parse().ok(),
            "server.game.telemetry.passphrase" if !value.is_empty() => cfg.passphrase = Some(value.to_string()),
            _ => {}
        }
    }
    cfg
}

/// Wakes the connection loop early, e.g. after a passphrase was pasted.
static RETRY: tokio::sync::Notify = tokio::sync::Notify::const_new();

async fn wait(d: Duration) {
    tokio::select! {
        _ = tokio::time::sleep(d) => {}
        _ = RETRY.notified() => {}
    }
}

fn pasted_entry() -> Option<keyring::Entry> {
    keyring::Entry::new("net.fleetyards.overlay", "telemetry-passphrase").ok()
}

/// Saves (or with `None`, forgets) a passphrase pasted from the game's
/// Options → Game Telemetry, then reconnects.
#[tauri::command]
pub fn telemetry_set_passphrase(passphrase: Option<String>) -> Result<(), String> {
    let entry = pasted_entry().ok_or("the Windows Credential Manager is not available")?;
    match passphrase.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) {
        Some(p) => entry.set_password(&p).map_err(|e| format!("could not save the passphrase: {e}"))?,
        None => {
            let _ = entry.delete_credential();
        }
    }
    RETRY.notify_one();
    Ok(())
}

/// The passphrase the game wants as `authorization: Bearer …` (5.0.205+), and
/// where it came from: FY_OVERLAY_TELEMETRY_PASSPHRASE, then one pasted in the
/// overlay, then user.cfg, then the one the game made and shows in Options →
/// Game Telemetry (saved in the profile's attributes.xml). Read again on every
/// connection attempt, so "Regenerate" in game is picked up.
fn passphrase(cfg: &GameConfig) -> Option<(String, &'static str)> {
    if let Some(p) = std::env::var("FY_OVERLAY_TELEMETRY_PASSPHRASE").ok().filter(|v| !v.is_empty()) {
        return Some((p, "env"));
    }
    if let Some(p) = pasted_entry().and_then(|e| e.get_password().ok()).filter(|p| !p.is_empty()) {
        return Some((p, "pasted"));
    }
    if let Some(p) = &cfg.passphrase {
        return Some((p.clone(), "user.cfg"));
    }
    let file = cfg.root.as_ref()?.join("user/client/0/Profiles/default/attributes.xml");
    let xml = std::fs::read_to_string(file).ok()?;
    let at = xml.find(r#"name="GameTelemetryPassphrase""#)?;
    let tag = &xml[at..at + xml[at..].find('>')?];
    let v = tag.split_once(r#"value=""#)?.1.split('"').next()?;
    (!v.is_empty()).then(|| (v.to_string(), "profile"))
}

/// A request carrying the passphrase, if there is one.
fn request<T>(msg: T, pass: Option<&str>) -> tonic::Request<T> {
    let mut r = tonic::Request::new(msg);
    if let Some(v) = pass.and_then(|p| format!("Bearer {p}").parse().ok()) {
        r.metadata_mut().insert("authorization", v);
    }
    r
}

enum Found {
    Service(u16, Client),
    /// The service answered but wants a (different) passphrase.
    Locked(u16),
    Nothing,
}

async fn find_service(pid: u32, fixed: Option<&str>, cfg_port: Option<u16>, pass: Option<&str>) -> Found {
    let candidates: Vec<(String, u16)> = match fixed {
        Some(addr) => match addr.rsplit_once(':').and_then(|(h, p)| Some((h.to_string(), p.parse().ok()?))) {
            Some(c) => vec![c],
            None => return Found::Nothing,
        },
        None => {
            let ports = sys::listening_ports(pid);
            // user.cfg's port, then the default; other ports only if the game moves it.
            let rank = |p: u16| if Some(p) == cfg_port { 0 } else if p == DEFAULT_PORT { 1 } else { 2 };
            let mut c = ports;
            c.sort_by_key(|(_, p)| rank(*p));
            c
        }
    };
    let mut locked = None;
    for (host, port) in candidates {
        let Ok(ep) = Endpoint::from_shared(format!("http://{host}:{port}")) else { continue };
        // No request timeout on the endpoint: it would also end the open-ended stream.
        let ep = ep.connect_timeout(Duration::from_secs(2));
        let Ok(channel) = ep.connect().await else { continue };
        let mut client = Client::new(channel);
        let probe = client.list_triggerable_actions(request(pb::ListTriggerableActionsRequest {}, pass));
        let Ok(answer) = tokio::time::timeout(Duration::from_secs(3), probe).await else { continue };
        match answer {
            Ok(list) => {
                crate::inspector::actions(list.get_ref());
                return Found::Service(port, client);
            }
            // 4.10 LIVE has the stream but not the action RPCs: still the right port.
            Err(s) if s.code() == tonic::Code::Unimplemented => return Found::Service(port, client),
            Err(s) if s.code() == tonic::Code::Unauthenticated => locked = Some(port),
            Err(_) => {}
        }
    }
    locked.map_or(Found::Nothing, Found::Locked)
}

/// Feeds the stream into a tracker until it ends; returns why it ended.
async fn stream(mut client: Client, pass: Option<&str>, build: Build, port: u16, base: &TelemetryStatus, tx: &mpsc::Sender<Event>) -> String {
    let mut stream = match client.telemetry_stream(request(pb::TelemetryStreamRequest {}, pass)).await {
        Ok(r) => r.into_inner(),
        Err(e) => return e.message().to_string(),
    };
    let mut tracker = Tracker::new(build);
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    let mut player = String::new();
    let mut ship: Option<String> = None;
    let reason = loop {
        tokio::select! {
            msg = stream.message() => match msg {
                Ok(Some(frame)) => {
                    crate::inspector::frame(&frame);
                    crate::vitals::frame(&frame);
                    let out = tracker.on_frame(Utc::now(), &frame);
                    if !out.is_empty() {
                        crate::inspector::records(&out);
                    }
                    if tracker.player() != player {
                        player = tracker.player().to_string();
                        let _ = tx.send(Event::Player(player.clone())).await;
                    }
                    if !out.is_empty() {
                        let _ = tx.send(Event::Records(out)).await;
                    }
                    let now_ship = tracker.current_ship().map(str::to_string);
                    if now_ship != ship {
                        ship = now_ship;
                        let s = TelemetryStatus { state: "connected".into(), port: Some(port), ship: ship.clone(), ..base.clone() };
                        crate::inspector::status(&s);
                        let _ = tx.send(Event::Status(s)).await;
                    }
                }
                Ok(None) => break "the game closed the telemetry stream".to_string(),
                Err(e) => break e.message().to_string(),
            },
            _ = tick.tick() => {
                let out = tracker.tick(Utc::now());
                if !out.is_empty() {
                    crate::inspector::records(&out);
                    let _ = tx.send(Event::Records(out)).await;
                }
            }
        }
    };
    let out = tracker.disconnect(Utc::now());
    if !out.is_empty() {
        crate::inspector::records(&out);
        let _ = tx.send(Event::Records(out)).await;
    }
    reason
}

/// `<install>/<CHANNEL>/Bin64/StarCitizen.exe` → version from `<install>/<CHANNEL>/build_manifest.id`.
fn read_build(exe: &Path) -> Build {
    let Some(root) = exe.parent().and_then(Path::parent) else { return Build::default() };
    let channel = root
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let version = std::fs::read(root.join("build_manifest.id"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["Data"]["Version"].as_str().map(str::to_string))
        .unwrap_or_default();
    Build { version, channel }
}

pub struct Game {
    pub pid: u32,
    pub exe: PathBuf,
}

pub fn game_running() -> bool {
    sys::find_game().is_some()
}

/// Process and port lookups through the Win32 API (no netstat/tasklist windows flashing up).
mod sys {
    use super::Game;
    use std::path::PathBuf;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6TABLE_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};

    pub fn find_game() -> Option<Game> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = None;
            let mut ok = Process32FirstW(snap, &mut entry) != 0;
            while ok {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("StarCitizen.exe") {
                    found = Some(entry.th32ProcessID);
                    break;
                }
                ok = Process32NextW(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
            let pid = found?;
            Some(Game { pid, exe: image_path(pid).unwrap_or_default() })
        }
    }

    fn image_path(pid: u32) -> Option<PathBuf> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(h);
            ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
        }
    }

    fn table(af: u16) -> Vec<u8> {
        unsafe {
            let mut size = 0u32;
            GetExtendedTcpTable(std::ptr::null_mut(), &mut size, 0, af as u32, TCP_TABLE_OWNER_PID_LISTENER, 0);
            let mut buf = vec![0u8; size as usize + 256];
            size = buf.len() as u32;
            if GetExtendedTcpTable(buf.as_mut_ptr().cast(), &mut size, 0, af as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) != 0 {
                return Vec::new();
            }
            buf
        }
    }

    /// (host, port) for every TCP port the process listens on.
    pub fn listening_ports(pid: u32) -> Vec<(String, u16)> {
        let mut out = Vec::new();
        unsafe {
            let buf = table(AF_INET);
            if !buf.is_empty() {
                let t = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize);
                for r in rows.iter().filter(|r| r.dwOwningPid == pid) {
                    let addr = std::net::Ipv4Addr::from(u32::from_be(r.dwLocalAddr));
                    let host = if addr.is_unspecified() { "127.0.0.1".to_string() } else { addr.to_string() };
                    out.push((host, u16::from_be(r.dwLocalPort as u16)));
                }
            }
            let buf = table(AF_INET6);
            if !buf.is_empty() {
                let t = &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize);
                for r in rows.iter().filter(|r| r.dwOwningPid == pid) {
                    let port = u16::from_be(r.dwLocalPort as u16);
                    if !out.iter().any(|(_, p)| *p == port) {
                        out.push(("[::1]".to_string(), port));
                    }
                }
            }
        }
        out
    }
}
