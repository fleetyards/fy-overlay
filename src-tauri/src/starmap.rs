//! The map: a window with the places of a system from Fleetyards, and where the
//! player is among them.
//!
//! The telemetry only names places, so the window finds the player by name.
//! Nothing here is uploaded.

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::auth;
use crate::telemetry::{pb, TelemetryStatus};

pub const WINDOW: &str = "map";
const SYSTEMS: [&str; 3] = ["stanton", "pyro", "nyx"];
/// The places only change with a game patch.
const FRESH: Duration = Duration::from_secs(12 * 3600);
/// Then an old map has to do.
const PATIENCE: Duration = Duration::from_secs(20);
/// A jump nothing was heard of for so long is over: the player left the seat, or
/// the ship is gone.
const JUMP_SILENCE: Duration = Duration::from_secs(5);
/// Nyx, the largest, is about half a megabyte.
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct Place {
    id: String,
    display_name: String,
}

impl From<&pb::LocationName> for Place {
    fn from(n: &pb::LocationName) -> Self {
        Place { id: n.id.clone(), display_name: n.display_name.clone() }
    }
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct Jump {
    destination: Option<Place>,
    remaining_m: Option<f64>,
}

#[derive(Serialize, Clone, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Here {
    /// The game sends its telemetry.
    connected: bool,
    /// The system first, the place the player is at last.
    path: Vec<Place>,
    /// Only while travelling.
    jump: Option<Jump>,
}

#[derive(Default)]
struct State {
    open: bool,
    dirty: bool,
    here: Here,
    /// When the ship last said that it is travelling.
    jumped: Option<Instant>,
}

impl State {
    fn set(&mut self, here: Here) {
        self.dirty |= here != self.here;
        self.here = here;
    }

    fn frame(&mut self, frame: &pb::TelemetryStreamResponse, now: Instant) {
        // In the menu the player is nowhere.
        let playing = [pb::GameState::InGame, pb::GameState::Unspecified].map(|s| s as i32);
        if frame.game.as_ref().is_some_and(|g| !playing.contains(&g.state)) {
            return self.set(Here { connected: true, ..Default::default() });
        }
        let mut here = Here { connected: true, ..self.here.clone() };
        if let Some(actor) = frame.actor.as_ref().and_then(|a| a.state.as_ref()) {
            if let Some(location) = &actor.location {
                here.path = location.hierarchy.iter().map(Place::from).collect();
            }
        }
        if let Some(vehicle) = frame.vehicle.as_ref().and_then(|v| v.state.as_ref()) {
            let travelling = vehicle.quantum_travel.as_ref().filter(|q| q.state == pb::QuantumTravelState::Traveling as i32);
            here.jump = travelling.map(|q| Jump { destination: q.destination.as_ref().map(Place::from), remaining_m: q.remaining_distance_m });
            self.jumped = here.jump.as_ref().map(|_| now);
        } else if self.jumped.is_some_and(|at| now.duration_since(at) > JUMP_SILENCE) {
            here.jump = None;
        }
        self.set(here);
    }
}

struct Map {
    app: AppHandle,
    state: Mutex<State>,
}

static MAP: OnceLock<Map> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut s = MAP.get()?.state.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(&mut s))
}

pub fn start(app: &AppHandle) {
    let _ = MAP.set(Map { app: app.clone(), state: Mutex::default() });
    tauri::async_runtime::spawn(async {
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        loop {
            tick.tick().await;
            let here = with(|s| (s.open && std::mem::take(&mut s.dirty)).then(|| s.here.clone())).flatten();
            if let (Some(here), Some(m)) = (here, MAP.get()) {
                let _ = m.app.emit_to(WINDOW, "map-here", here);
            }
        }
    });
}

pub fn status(status: &TelemetryStatus) {
    if status.state != "connected" {
        with(|s| s.set(Here::default()));
    }
}

pub fn frame(frame: &pb::TelemetryStreamResponse) {
    with(|s| s.frame(frame, Instant::now()));
}

pub fn busy() -> bool {
    with(|s| s.open).unwrap_or(false)
}

pub fn window_closed() {
    with(|s| s.open = false);
}

/// Async on purpose: creating a window in a synchronous command freezes the app on Windows.
#[tauri::command(async)]
pub fn map_open(app: AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.unminimize();
        let _ = w.show();
        return w.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Fleetyards Overlay · Map")
        .inner_size(1100.0, 780.0)
        .min_inner_size(520.0, 400.0)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn map_here() -> Here {
    with(|s| {
        s.open = true;
        s.here.clone()
    })
    .unwrap_or_default()
}

// ---- The places -------------------------------------------------------------

/// Only to see that it is what the map can show; the window reads the rest.
#[derive(Deserialize)]
struct Starmap {
    places: Vec<serde::de::IgnoredAny>,
}

fn valid(bytes: &[u8]) -> Option<String> {
    let map: Starmap = serde_json::from_slice(bytes).ok()?;
    (!map.places.is_empty()).then(|| String::from_utf8(bytes.to_vec()).ok())?
}

async fn download(system: &str) -> Result<String, String> {
    let url = format!("{}/locations/{system}/starmap", auth::api_base());
    let client = reqwest::Client::builder().timeout(PATIENCE).build().map_err(|e| e.to_string())?;
    let res = client.get(&url).send().await.and_then(|r| r.error_for_status());
    let mut res = res.map_err(|e| format!("The map could not be loaded: {}", e.without_url()))?;
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| e.without_url().to_string())? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_BYTES {
            return Err("The map is too large.".into());
        }
    }
    valid(&bytes).ok_or_else(|| "Fleetyards sent a map this version can't read.".into())
}

fn cached(path: &Path, max_age: Option<Duration>) -> Option<String> {
    if let Some(max) = max_age {
        // A file from the future counts as old.
        let age = std::fs::metadata(path).ok()?.modified().ok()?.elapsed().ok()?;
        if age > max {
            return None;
        }
    }
    valid(&std::fs::read(path).ok()?)
}

/// The places of a system as Fleetyards' API sends them, as JSON.
#[tauri::command]
pub async fn map_places(app: AppHandle, system: String) -> Result<String, String> {
    if !SYSTEMS.contains(&system.as_str()) {
        return Err("There is no map of this system.".into());
    }
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("starmap");
    let path = dir.join(format!("{system}.json"));
    if let Some(json) = cached(&path, Some(FRESH)) {
        return Ok(json);
    }
    match download(&system).await {
        Ok(json) => {
            // Renamed into place, so a file cut short is never read.
            let part = path.with_extension("part");
            let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&part, &json)).and_then(|_| std::fs::rename(&part, &path));
            Ok(json)
        }
        // An old map beats none.
        Err(e) => cached(&path, None).ok_or(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl State {
        fn frame_now(&mut self, frame: &pb::TelemetryStreamResponse) {
            self.frame(frame, Instant::now());
        }
    }

    fn name(id: &str) -> pb::LocationName {
        pb::LocationName { id: id.into(), display_name: id.to_uppercase() }
    }

    fn actor(path: &[&str]) -> pb::TelemetryStreamResponse {
        let location = pb::ActorLocation { hierarchy: path.iter().map(|p| name(p)).collect(), ..Default::default() };
        let state = pb::ActorState { location: Some(location), ..Default::default() };
        pb::TelemetryStreamResponse { actor: Some(pb::ActorFrame { state: Some(state), ..Default::default() }), ..Default::default() }
    }

    fn vehicle(quantum: Option<pb::VehicleQuantumTravel>) -> pb::TelemetryStreamResponse {
        let state = pb::VehicleState { quantum_travel: quantum, ..Default::default() };
        pb::TelemetryStreamResponse { vehicle: Some(pb::VehicleFrame { state: Some(state), ..Default::default() }), ..Default::default() }
    }

    #[test]
    fn follows_the_player() {
        let mut s = State::default();
        s.frame_now(&actor(&["nyx", "nyx1"]));
        assert_eq!(s.here.path.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["nyx", "nyx1"]);
        assert!(std::mem::take(&mut s.dirty));
        // Nothing new, nothing to tell; a frame about something else keeps the place.
        s.frame_now(&actor(&["nyx", "nyx1"]));
        s.frame_now(&pb::TelemetryStreamResponse::default());
        assert!(!s.dirty);
        assert_eq!(s.here.path.len(), 2);
    }

    #[test]
    fn a_jump_is_only_there_while_travelling() {
        let quantum = |state: pb::QuantumTravelState| {
            Some(pb::VehicleQuantumTravel { state: state as i32, destination: Some(name("nyx1")), remaining_distance_m: Some(5.0), ..Default::default() })
        };
        let mut s = State::default();
        s.frame_now(&vehicle(quantum(pb::QuantumTravelState::Aligning)));
        assert_eq!(s.here.jump, None);
        s.frame_now(&vehicle(quantum(pb::QuantumTravelState::Traveling)));
        assert_eq!(s.here.jump.as_ref().unwrap().remaining_m, Some(5.0));
        s.frame_now(&vehicle(None));
        assert_eq!(s.here.jump, None);

        // Out of the seat, no frame has a ship any more.
        let start = Instant::now();
        s.frame(&vehicle(quantum(pb::QuantumTravelState::Traveling)), start);
        s.frame(&actor(&["nyx"]), start + JUMP_SILENCE);
        assert!(s.here.jump.is_some());
        s.frame(&actor(&["nyx"]), start + JUMP_SILENCE * 2);
        assert_eq!(s.here.jump, None);
    }

    #[test]
    fn nobody_is_anywhere_in_the_menu() {
        let mut s = State::default();
        s.frame_now(&actor(&["stanton", "area18"]));
        let game = pb::GameFrame { state: pb::GameState::FrontEnd as i32, ..Default::default() };
        s.frame_now(&pb::TelemetryStreamResponse { game: Some(game), ..Default::default() });
        assert_eq!(s.here, Here { connected: true, ..Default::default() });
    }

    #[test]
    fn only_takes_a_map_with_places() {
        assert!(valid(br#"{"system":{},"places":[{"id":"a"}]}"#).is_some());
        for bad in [&b"{}"[..], b"<html>", br#"{"places":[]}"#] {
            assert!(valid(bad).is_none());
        }
    }
}
