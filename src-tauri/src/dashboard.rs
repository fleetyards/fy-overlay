//! The dashboard: a page of the main window, or a window for a second screen (see
//! [`crate::popout`]), with the player's flight, ship, location and vitals. Unlike the telemetry inspector it shows what is true
//! right now, so the ship goes once the player leaves its seat.
//!
//! Frames are only converted while a window shows it; just the length of a
//! quantum jump is always kept, for one the window opens in. Nothing here is uploaded.

use std::path::PathBuf;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, WebviewWindow};

use crate::{inspector, popout, window};
use crate::telemetry::{pb, TelemetryStatus};

pub const WINDOW: &str = "dashboard";
const SECTIONS: [&str; 4] = ["vehicle", "weapons", "actor", "game"];

/// The way ahead when a quantum jump started. The game only sends what is left.
#[derive(Serialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct Jump {
    distance_m: f64,
    eta_seconds: f32,
}

#[derive(Serialize, Clone, Default)]
pub struct Snapshot {
    status: TelemetryStatus,
    /// Only while travelling.
    jump: Option<Jump>,
    /// The latest of each of [`SECTIONS`], named like in the game's API.
    sections: Map<String, Value>,
    /// From the game's log, see [`crate::injuries`].
    injuries: Vec<crate::injuries::Injury>,
    /// The accepted contracts, see [`crate::missions`].
    missions: Vec<crate::missions::Mission>,
    /// What the player wears, from the log too.
    outfit: Vec<crate::outfit::Piece>,
    /// What the game lets the overlay switch, see [`crate::actions`].
    actions: Vec<String>,
}

/// Kept in `dashboard.json`.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Settings {
    /// Opens the dashboard when the game starts.
    with_game: bool,
}

#[derive(Default)]
struct State {
    settings: Settings,
    /// Whether the game ran at the last status.
    game: bool,
    /// The windows that show it.
    viewers: HashSet<String>,
    dirty: bool,
    snap: Snapshot,
    /// Of the injuries and contracts in `snap`.
    injuries: u64,
    missions: u64,
    /// Of the outfit in `snap`.
    outfit: u64,
}

impl State {
    fn log(&mut self) {
        if let Some((version, list)) = crate::missions::current(self.missions) {
            self.missions = version;
            self.snap.missions = list;
            self.dirty = true;
        }
        let (version, list) = crate::injuries::current();
        if version != self.injuries {
            self.injuries = version;
            self.snap.injuries = list;
            self.dirty = true;
        }
        let (version, outfit) = crate::injuries::worn();
        if version != self.outfit {
            self.outfit = version;
            self.snap.outfit = outfit;
            self.dirty = true;
        }
    }
}

impl State {
    /// Gives back whether the dashboard should open: once per start of the game,
    /// so it stays closed when the player closes it.
    fn status(&mut self, status: &TelemetryStatus) -> bool {
        let before = std::mem::replace(&mut self.game, status.state != "no-game");
        if status.state != "connected" {
            self.snap.sections.clear();
            self.snap.jump = None;
            self.snap.actions.clear();
        }
        self.snap.status = status.clone();
        self.dirty = true;
        self.game && !before && self.settings.with_game
    }

    fn leave(&mut self, label: &str) {
        // Shown again, it would be where the player was back then.
        if self.viewers.remove(label) && self.viewers.is_empty() {
            self.snap.sections.clear();
        }
    }

    fn travel(&mut self, quantum: Option<&pb::VehicleQuantumTravel>) {
        self.snap.jump = quantum.filter(|q| q.state == pb::QuantumTravelState::Traveling as i32).map(|q| {
            let start = self.snap.jump.unwrap_or_default();
            Jump {
                distance_m: start.distance_m.max(q.remaining_distance_m.unwrap_or(0.0)),
                eta_seconds: start.eta_seconds.max(q.eta_seconds.unwrap_or(0.0)),
            }
        });
    }

    /// Takes over the sections of a frame; `seated` is None when it doesn't say.
    fn update(&mut self, sections: Map<String, Value>, in_game: bool, seated: Option<bool>) {
        for (key, mut value) in sections {
            if !SECTIONS.contains(&key.as_str()) {
                continue;
            }
            // The balance has no place on a screen others may see.
            if let Some(actor) = value.get_mut("state").filter(|_| key == "actor").and_then(Value::as_object_mut) {
                actor.remove("uec_balance");
            }
            self.snap.sections.insert(key, value);
        }
        if !in_game {
            self.snap.sections.retain(|key, _| key == "game");
        } else if seated == Some(false) {
            self.snap.sections.retain(|key, _| key != "vehicle" && key != "weapons");
        }
        self.dirty = true;
    }
}

struct Dashboard {
    app: AppHandle,
    state: Mutex<State>,
}

static DASHBOARD: OnceLock<Dashboard> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut s = DASHBOARD.get()?.state.lock().ok()?;
    Some(f(&mut s))
}

fn settings_file(app: &AppHandle) -> Option<PathBuf> {
    crate::sync::file(app, true, "dashboard.json")
}

pub fn opens_with_game() -> bool {
    with(|s| s.settings.with_game).unwrap_or(false)
}

pub fn set_opens_with_game(app: &AppHandle, on: bool) -> Result<(), String> {
    let file = settings_file(app).ok_or("could not find the settings folder")?;
    let json = serde_json::to_vec_pretty(&Settings { with_game: on }).map_err(|e| e.to_string())?;
    std::fs::write(file, json).map_err(|e| format!("could not save the setting: {e}"))?;
    with(|s| s.settings.with_game = on);
    Ok(())
}

pub fn start(app: &AppHandle) {
    let settings = crate::sync::load(settings_file(app));
    let _ = DASHBOARD.set(Dashboard { app: app.clone(), state: Mutex::new(State { settings, ..Default::default() }) });
    tauri::async_runtime::spawn(async {
        let mut tick = tokio::time::interval(Duration::from_millis(100));
        loop {
            tick.tick().await;
            let Some(d) = DASHBOARD.get() else { continue };
            let snap = with(|s| {
                s.log();
                (!s.viewers.is_empty() && std::mem::take(&mut s.dirty)).then(|| s.snap.clone())
            })
            .flatten();
            if let Some(snap) = snap {
                let _ = d.app.emit("dashboard", snap);
            }
        }
    });
}

pub fn status(status: &TelemetryStatus) {
    if with(|s| s.status(status)) != Some(true) {
        return;
    }
    let Some(app) = DASHBOARD.get().map(|d| d.app.clone()) else { return };
    // A thread, as creating a window waits for the main one.
    std::thread::spawn(move || {
        if app.get_webview_window(WINDOW).is_none() {
            // The main window knows whether this one would cover it, see AppWindow.vue.
            if window::in_use(&app) {
                let _ = app.emit_to(window::WINDOW, "dashboard-with-game", ());
                return;
            }
            // The game keeps the focus.
            if let Err(e) = popout::create(&app, WINDOW, false) {
                eprintln!("[dashboard] {e}");
            }
        }
    });
}

/// Known before the status says "connected".
pub fn actions(list: Vec<String>) {
    with(|s| {
        s.snap.actions = list;
        s.dirty = true;
    });
}

pub fn frame(frame: &pb::TelemetryStreamResponse) {
    if let Some(vehicle) = frame.vehicle.as_ref().and_then(|v| v.state.as_ref()) {
        with(|s| s.travel(vehicle.quantum_travel.as_ref()));
    }
    if !busy() {
        return;
    }
    let Value::Object(sections) = inspector::to_json(frame, "TelemetryStreamResponse") else { return };
    let in_game = frame
        .game
        .as_ref()
        .is_none_or(|g| g.state == pb::GameState::InGame as i32 || g.state == pb::GameState::Unspecified as i32);
    let seated = frame
        .actor
        .as_ref()
        .map(|a| a.state.as_ref().is_some_and(|st| st.crew_role != pb::ActorCrewRole::Unspecified as i32));
    with(|s| s.update(sections, in_game, seated));
}

pub fn busy() -> bool {
    with(|s| !s.viewers.is_empty()).unwrap_or(false)
}

/// The window `label` no longer shows it.
pub fn leave(label: &str) {
    with(|s| s.leave(label));
}

/// A screen the dashboard can fill.
#[derive(Serialize)]
pub struct Screen {
    /// The system's name for it, or its place in the list when it has none.
    id: String,
    /// In physical pixels.
    width: u32,
    height: u32,
    /// CSS pixels to physical ones.
    scale: f64,
    primary: bool,
    /// The window that asks is on it.
    here: bool,
    /// The shape of a CORSAIR Xeneon Edge: "wide" or "tall".
    edge: Option<&'static str>,
}

/// The Xeneon Edge is 2560×720, mounted either way round.
pub fn edge(width: u32, height: u32) -> Option<&'static str> {
    match (width, height) {
        (2560, 720) => Some("wide"),
        (720, 2560) => Some("tall"),
        _ => None,
    }
}

pub fn screen_id(m: &Monitor, index: usize) -> String {
    m.name().cloned().unwrap_or_else(|| format!("screen-{}", index + 1))
}

#[tauri::command(async)]
pub fn dashboard_screens(window: WebviewWindow) -> Result<Vec<Screen>, String> {
    let w = window;
    let primary = w.primary_monitor().ok().flatten().map(|m| *m.position());
    let here = w.current_monitor().ok().flatten().map(|m| *m.position());
    let monitors = w.available_monitors().map_err(|e| e.to_string())?;
    Ok(monitors
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let size = m.size();
            Screen { id: screen_id(m, i), width: size.width, height: size.height, scale: m.scale_factor(), primary: primary.as_ref() == Some(m.position()), here: here.as_ref() == Some(m.position()), edge: edge(size.width, size.height) }
        })
        .collect())
}

/// Fills `screen` with the dashboard: a [`Screen`]'s id, or "current" for the
/// one it is on. None goes back to a window. Gives back the screen it fills.
#[tauri::command(async)]
pub fn dashboard_full_screen(app: AppHandle, screen: Option<String>) -> Result<Option<String>, String> {
    let w = app.get_webview_window(WINDOW).ok_or("the dashboard isn't open")?;
    let Some(screen) = screen else {
        w.set_fullscreen(false).map_err(|e| e.to_string())?;
        return Ok(None);
    };
    let monitors = w.available_monitors().map_err(|e| e.to_string())?;
    let at = if screen == "current" {
        let here = w.current_monitor().ok().flatten().ok_or("the dashboard is on no screen")?;
        monitors.iter().position(|m| m.position() == here.position())
    } else {
        monitors.iter().enumerate().position(|(i, m)| screen_id(m, i) == screen)
    };
    let at = at.ok_or("that screen isn't connected")?;
    let m = &monitors[at];
    // A window is moved onto the screen first: full screen fills the one it is on.
    let _ = w.set_fullscreen(false);
    let _ = w.unmaximize();
    let p = m.position();
    w.set_position(PhysicalPosition::new(p.x + 40, p.y + 40)).map_err(|e| e.to_string())?;
    w.set_fullscreen(true).map_err(|e| e.to_string())?;
    Ok(Some(screen_id(m, at)))
}

#[tauri::command]
pub fn dashboard_snapshot(window: WebviewWindow) -> Snapshot {
    with(|s| {
        s.viewers.insert(window.label().into());
        s.log();
        s.snap.clone()
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sections(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    fn keys(s: &State) -> Vec<&str> {
        s.snap.sections.keys().map(String::as_str).collect()
    }

    #[test]
    fn knows_the_xeneon_edge_either_way_round() {
        assert_eq!(edge(2560, 720), Some("wide"));
        assert_eq!(edge(720, 2560), Some("tall"));
        assert_eq!(edge(2560, 1440), None);
    }

    #[test]
    fn opens_once_each_time_the_game_starts() {
        let status = |state: &str| TelemetryStatus { state: state.into(), ..Default::default() };
        let mut s = State::default();
        assert!(!s.status(&status("connected")), "switched off");
        s.status(&status("no-game"));
        s.settings.with_game = true;
        let opens: Vec<bool> = ["no-game", "not-enabled", "connected", "error", "connected", "no-game", "passphrase"]
            .iter()
            .map(|state| s.status(&status(state)))
            .collect();
        assert_eq!(opens, [false, true, false, false, false, false, true]);
    }

    #[test]
    fn stays_live_until_the_last_window_leaves() {
        let mut s = State { viewers: ["app", "dashboard"].map(String::from).into(), ..Default::default() };
        s.update(sections(json!({"actor": {}})), true, None);
        s.leave("app");
        s.leave("app");
        assert_eq!((s.viewers.len(), keys(&s)), (1, vec!["actor"]));
        s.leave("dashboard");
        assert!(s.viewers.is_empty() && keys(&s).is_empty());
    }

    #[test]
    fn the_ship_goes_when_the_player_leaves_it() {
        let mut s = State::default();
        let flying = json!({"vehicle": {}, "weapons": {}, "actor": {}, "game": {}, "header": {}});
        s.update(sections(flying), true, Some(true));
        assert_eq!(keys(&s), ["actor", "game", "vehicle", "weapons"]);
        s.update(sections(json!({"game": {}})), true, None);
        assert_eq!(keys(&s).len(), 4);
        s.update(sections(json!({"actor": {}})), true, Some(false));
        assert_eq!(keys(&s), ["actor", "game"]);
        s.update(sections(json!({"game": {}})), false, None);
        assert_eq!(keys(&s), ["game"]);
        s.status(&TelemetryStatus { state: "no-game".into(), ..Default::default() });
        assert!(keys(&s).is_empty());
    }

    #[test]
    fn a_jump_keeps_its_length_until_it_ends() {
        let quantum = |state: pb::QuantumTravelState, left: f64| pb::VehicleQuantumTravel {
            state: state as i32,
            remaining_distance_m: Some(left),
            eta_seconds: Some(left as f32 / 100.0),
            ..Default::default()
        };
        use pb::QuantumTravelState::{Aligning, Cooldown, Traveling};
        let mut s = State::default();
        s.travel(Some(&quantum(Aligning, 1000.0)));
        assert_eq!(s.snap.jump, None);
        s.travel(Some(&quantum(Traveling, 900.0)));
        s.travel(Some(&quantum(Traveling, 300.0)));
        assert_eq!(s.snap.jump, Some(Jump { distance_m: 900.0, eta_seconds: 9.0 }));
        s.travel(Some(&quantum(Cooldown, 0.0)));
        assert_eq!(s.snap.jump, None);
        s.travel(Some(&quantum(Traveling, 200.0)));
        assert_eq!(s.snap.jump.unwrap().distance_m, 200.0);
    }

    #[test]
    fn the_balance_is_left_out() {
        let mut s = State::default();
        s.update(sections(json!({"actor": {"state": {"uec_balance": 5, "crime_stat": 1}}})), true, None);
        assert_eq!(s.snap.sections["actor"], json!({"state": {"crime_stat": 1}}));
    }
}
