//! The map: a page of the main window, or a window of its own (see
//! [`crate::popout`]), with the systems and their places from Fleetyards, what is
//! known of them there, and where the player is among them.
//!
//! The telemetry only names places, so the page finds the player by name.
//! Nothing here is uploaded.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::hangar::{call, public, Problem};
use crate::telemetry::{pb, TelemetryStatus};
use crate::{auth, holo};

pub const WINDOW: &str = "map";
const UNREADABLE: &str = "Fleetyards sent a map this version can't read.";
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
    /// The windows that show it.
    viewers: HashSet<String>,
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
            let here = with(|s| (!s.viewers.is_empty() && std::mem::take(&mut s.dirty)).then(|| s.here.clone())).flatten();
            if let (Some(here), Some(m)) = (here, MAP.get()) {
                let _ = m.app.emit("map-here", here);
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
    with(|s| !s.viewers.is_empty()).unwrap_or(false)
}

/// The window `label` no longer shows it.
pub fn leave(label: &str) {
    with(|s| s.viewers.remove(label));
}

#[tauri::command]
pub fn map_here(window: WebviewWindow) -> Here {
    with(|s| {
        s.viewers.insert(window.label().into());
        s.here.clone()
    })
    .unwrap_or_default()
}

// ---- What Fleetyards knows --------------------------------------------------

async fn download(path: &str) -> Result<String, String> {
    let url = format!("{}/{path}", auth::api_base());
    let client = reqwest::Client::builder().timeout(PATIENCE).build().map_err(|e| e.to_string())?;
    let res = client.get(&url).header("User-Agent", auth::user_agent()).send().await.and_then(|r| r.error_for_status());
    let mut res = res.map_err(|e| format!("The map could not be loaded: {}", e.without_url()))?;
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| e.without_url().to_string())? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_BYTES {
            return Err("The map is too large.".into());
        }
    }
    String::from_utf8(bytes).map_err(|_| UNREADABLE.into())
}

fn cached(path: &Path, max_age: Option<Duration>, valid: fn(&str) -> bool) -> Option<String> {
    if let Some(max) = max_age {
        // A file from the future counts as old.
        let age = std::fs::metadata(path).ok()?.modified().ok()?.elapsed().ok()?;
        if age > max {
            return None;
        }
    }
    std::fs::read_to_string(path).ok().filter(|json| valid(json))
}

/// From the disk while it is fresh, then anew. An old map beats none.
async fn kept(app: &AppHandle, name: &str, valid: fn(&str) -> bool, load: impl Future<Output = Result<String, String>>) -> Result<String, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("starmap");
    let path = dir.join(format!("{name}.json"));
    if let Some(json) = cached(&path, Some(FRESH), valid) {
        return Ok(json);
    }
    match load.await.and_then(|json| valid(&json).then_some(json).ok_or_else(|| UNREADABLE.into())) {
        Ok(json) => {
            // Renamed into place, so a file cut short is never read.
            let part = path.with_extension("part");
            let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&part, &json)).and_then(|_| std::fs::rename(&part, &path));
            Ok(json)
        }
        Err(e) => cached(&path, None, valid).ok_or(e),
    }
}

/// Only to see that it is what the map can show; the window reads the rest.
#[derive(Deserialize)]
struct Starmap {
    #[serde(rename = "system")]
    _system: serde::de::IgnoredAny,
    places: Vec<serde::de::IgnoredAny>,
}

fn has_places(json: &str) -> bool {
    serde_json::from_str::<Starmap>(json).is_ok_and(|map| !map.places.is_empty())
}

/// A system and its places as Fleetyards' API sends them, as JSON.
#[tauri::command]
pub async fn map_places(app: AppHandle, system: String) -> Result<String, String> {
    if !holo::valid_slug(&system) {
        return Err("There is no map of this system.".into());
    }
    let path = format!("locations/{system}/starmap");
    kept(&app, &system, has_places, download(&path)).await
}

/// The systems, the jump points between them, and each system's star by its id.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Systems {
    systems: Vec<Value>,
    jump_points: Vec<Value>,
    stars: HashMap<String, Star>,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Star {
    color: Option<String>,
    unstable: bool,
}

fn star_of(tree: &Value) -> Option<(String, Star)> {
    let star = tree["children"].as_array()?.iter().map(|c| &c["location"]).find(|l| l["kind"] == "star")?;
    let star = Star { color: star["color"].as_str().map(str::to_string), unstable: star["unstable"].as_bool().unwrap_or(false) };
    Some((tree["location"]["id"].as_str()?.to_string(), star))
}

fn has_systems(json: &str) -> bool {
    serde_json::from_str::<Systems>(json).is_ok_and(|s| !s.systems.is_empty())
}

async fn load_systems() -> Result<String, String> {
    let found = tokio::try_join!(public("locations", &[("q[kindEq]", "system")]), public("locations/jump-points", &[]));
    let (mut systems, jump_points) = found.map_err(Problem::text)?;
    let systems: Vec<Value> = serde_json::from_value(systems["items"].take()).map_err(|_| UNREADABLE)?;
    let jump_points: Vec<Value> = serde_json::from_value(jump_points).map_err(|_| UNREADABLE)?;
    let mut stars = HashMap::new();
    for slug in systems.iter().filter_map(|s| s["slug"].as_str()).filter(|s| holo::valid_slug(s)) {
        // Without its colour a star is a plain yellow one.
        if let Ok(tree) = public(&format!("locations/{slug}/tree"), &[]).await {
            stars.extend(star_of(&tree));
        }
    }
    serde_json::to_string(&Systems { systems, jump_points, stars }).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn map_systems(app: AppHandle) -> Result<String, String> {
    kept(&app, "systems", has_systems, load_systems()).await
}

/// All that Fleetyards knows of a place.
#[tauri::command]
pub async fn map_location(slug: String) -> Result<Value, String> {
    if !holo::valid_slug(&slug) {
        return Err("unknown place".into());
    }
    public(&format!("locations/{slug}"), &[]).await.map_err(Problem::text)
}

/// Without an account, or one whose login doesn't include it, there is simply nothing to show.
fn or_nothing(found: Result<Value, Problem>) -> Result<Option<Value>, String> {
    match found {
        Ok(v) => Ok(Some(v)),
        Err(Problem::Unlinked | Problem::NoScope) => Ok(None),
        Err(e) => Err(e.text()),
    }
}

/// Where the player's ships are, and where their last flight ended.
#[tauri::command]
pub async fn map_hangar(app: AppHandle) -> Result<Option<Value>, String> {
    or_nothing(call(&app, Method::GET, "hangar/starmap", None).await)
}

/// Where the player's friends and fleet mates are, as far as they say.
#[tauri::command]
pub async fn map_people(app: AppHandle) -> Result<Option<Value>, String> {
    or_nothing(call(&app, Method::GET, "locations/people?limit=200", None).await)
}

/// What a route needs to know of a ship: how much quantum fuel it takes, and its
/// slots, which hold its quantum drive.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ship {
    name: Value,
    slug: String,
    metrics: Tank,
    hardpoints: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Tank {
    quantum_fuel_tank_size: Value,
}

#[tauri::command]
pub async fn map_ship(slug: String) -> Result<Ship, String> {
    if !holo::valid_slug(&slug) {
        return Err("unknown ship".into());
    }
    let (model, hardpoints) = (format!("models/{slug}"), format!("models/{slug}/hardpoints"));
    let (mut model, hardpoints) = tokio::try_join!(public(&model, &[]), public(&hardpoints, &[("source", "game_files")])).map_err(Problem::text)?;
    let metrics = Tank { quantum_fuel_tank_size: model["metrics"]["quantumFuelTankSize"].take() };
    Ok(Ship { name: model["name"].take(), slug, metrics, hardpoints })
}

/// A recipe, which says what the quality of its materials changes.
#[tauri::command]
pub async fn map_blueprint(slug: String) -> Result<Value, String> {
    if !holo::valid_slug(&slug.to_lowercase()) {
        return Err("unknown blueprint".into());
    }
    public(&format!("blueprints/{slug}"), &[]).await.map_err(Problem::text)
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
        assert!(has_places(r#"{"system":{},"places":[{"id":"a"}]}"#));
        for bad in ["{}", "<html>", r#"{"system":{},"places":[]}"#, r#"{"places":[{"id":"a"}]}"#] {
            assert!(!has_places(bad));
        }
        assert!(has_systems(r#"{"systems":[{"id":"a"}],"jumpPoints":[],"stars":{"a":{"color":null,"unstable":false}}}"#));
        for bad in ["{}", "<html>", r#"{"systems":[],"jumpPoints":[],"stars":{}}"#] {
            assert!(!has_systems(bad));
        }
    }

    #[test]
    fn the_star_of_a_system() {
        let star = |l: Value| serde_json::json!({ "location": { "id": "a", "kind": "system" }, "children": [{ "location": { "kind": "station" } }, { "location": l }] });
        let red = Star { color: Some("#f00".into()), unstable: true };
        assert_eq!(star_of(&star(serde_json::json!({ "kind": "star", "color": "#f00", "unstable": true }))), Some(("a".into(), red)));
        assert_eq!(star_of(&star(serde_json::json!({ "kind": "star" }))), Some(("a".into(), Star { color: None, unstable: false })));
        assert_eq!(star_of(&star(serde_json::json!({ "kind": "planet" }))), None);
    }

    #[test]
    fn without_an_account_there_is_nothing_to_show() {
        assert_eq!(or_nothing(Err(Problem::Unlinked)), Ok(None));
        assert_eq!(or_nothing(Err(Problem::NoScope)), Ok(None));
        assert!(or_nothing(Err(Problem::Other("down".into()))).is_err());
    }

    #[tokio::test]
    #[ignore = "needs the network"]
    async fn reads_what_fleetyards_sends() {
        let systems = load_systems().await.unwrap();
        assert!(has_systems(&systems));
        let systems: Systems = serde_json::from_str(&systems).unwrap();
        assert_eq!((systems.stars.len(), systems.jump_points.is_empty()), (systems.systems.len(), false));
        assert!(has_places(&download("locations/stanton-system/starmap").await.unwrap()));
        assert_eq!(map_location("orison".into()).await.unwrap()["slug"], "orison");
        let ship = map_ship("drak-cutlass-black".into()).await.unwrap();
        assert!(ship.metrics.quantum_fuel_tank_size.is_number() && ship.hardpoints.is_array());
    }
}
