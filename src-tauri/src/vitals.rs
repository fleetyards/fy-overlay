//! The vitals HUD: a small, click-through window over the game that shows the
//! player's own health, oxygen and state (ok, downed, dead), and the hull and
//! shields of the ship they sit in.
//!
//! [`Vitals`] is kept compact and free of anything identifying beyond the ship,
//! so the same structure can later be shared with a squad.
//!
//! Window settings (shown, position) live in `<config>/vitals.json`.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::session::LocName;
use crate::telemetry::{pb, TelemetryStatus};

pub const WINDOW: &str = "vitals";
const WIDTH: f64 = 280.0;
const HEIGHT: f64 = 230.0;
/// Gap to the screen edges in the default position.
const MARGIN: f64 = 8.0;
/// While downed, a rise this many health points above the lowest value counts as revived.
const REVIVE_MARGIN: f32 = 10.0;

#[derive(Serialize, Clone, Copy, Default, PartialEq, Debug)]
pub struct Gauge {
    pub current: f32,
    pub max: f32,
}

impl From<&pb::Gauge> for Gauge {
    fn from(g: &pb::Gauge) -> Self {
        Gauge { current: g.current, max: g.max }
    }
}

#[derive(Serialize, Clone, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Ship {
    pub class_name: String,
    /// 0–1 (confirmed on 5.0.205); values above 1 are taken relative to the
    /// highest seen for this ship, in case a build changes the scale.
    pub hull: Option<f32>,
    /// 0–1, same as the hull.
    pub shields: Option<f32>,
    /// Last time the ship's "hit" annunciator was lit. The game sends no hit
    /// events, and the light blinks, so the HUD holds "under fire" for a few
    /// seconds after this.
    pub last_hit: Option<DateTime<Utc>>,
}

#[derive(Serialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Condition {
    #[default]
    Unknown,
    Ok,
    Downed,
    Dead,
}

#[derive(Serialize, Clone, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Vitals {
    /// Telemetry connected and the player in game.
    pub live: bool,
    /// Why not live: "no-game", "not-enabled", "error", "menu".
    pub reason: Option<String>,
    pub condition: Condition,
    /// When the player went down or died.
    pub since: Option<DateTime<Utc>>,
    pub health: Option<Gauge>,
    pub oxygen: Option<Gauge>,
    pub hunger: Option<Gauge>,
    pub thirst: Option<Gauge>,
    pub body_temperature: Option<Gauge>,
    pub heart_rate: Option<f32>,
    pub breathable: Option<bool>,
    pub radiation: Option<f32>,
    pub ship: Option<Ship>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Settings {
    shown: bool,
    x: Option<i32>,
    y: Option<i32>,
}

#[derive(Default)]
struct State {
    vitals: Vitals,
    dirty: bool,
    /// Lowest health while downed, to notice a revive the game sends no event for.
    downed_low: f32,
    /// Highest raw hull and shield values seen per ship, for non-0–1 scales.
    hull_max: f32,
    shield_max: f32,
    locked: bool,
    /// How much taller the squad's cards make the window.
    extra: Extra,
    /// The innermost named place the player is in. Not part of [`Vitals`]:
    /// it only leaves this module for a squad the player shares it with.
    place: Option<LocName>,
    /// Star Citizen is running: the HUD only shows then.
    game: bool,
    settings: Settings,
}

/// The window without the squad's cards keeps its place; they are added above
/// it, or below when the screen ends there.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Extra {
    /// In CSS pixels.
    height: f64,
    /// Physical pixels the window starts higher because of it.
    up: i32,
}

impl Extra {
    /// `base_y`: the top of the window without cards; `top`: of the monitor.
    fn new(height: f64, scale: f64, base_y: i32, top: i32) -> Self {
        let px = (height * scale).round() as i32;
        Extra { height, up: if base_y - px >= top { px } else { 0 } }
    }

    fn above(&self) -> bool {
        self.height == 0.0 || self.up > 0
    }
}

/// Where the window would be without the squad's cards.
fn base_position(w: &WebviewWindow) -> Option<PhysicalPosition<i32>> {
    let p = w.outer_position().ok()?;
    let up = with(|s| s.extra.up).unwrap_or(0);
    Some(PhysicalPosition::new(p.x, p.y + up))
}

/// Makes room for cards of `height`; returns whether they go above.
fn extend(w: &WebviewWindow, height: f64) -> Option<bool> {
    let base = base_position(w)?;
    let monitor = w.current_monitor().ok().flatten().or_else(|| w.primary_monitor().ok().flatten())?;
    let extra = Extra::new(height, monitor.scale_factor(), base.y, monitor.position().y);
    if with(|s| std::mem::replace(&mut s.extra, extra)) != Some(extra) {
        let _ = w.set_size(LogicalSize::new(WIDTH, HEIGHT + height));
        let _ = w.set_position(PhysicalPosition::new(base.x, base.y - extra.up));
    }
    Some(extra.above())
}

struct Hud {
    app: AppHandle,
    state: Mutex<State>,
}

static HUD: OnceLock<Hud> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let h = HUD.get()?;
    let mut s = h.state.lock().ok()?;
    Some(f(&mut s))
}

fn settings_file(app: &AppHandle) -> Option<PathBuf> {
    crate::sync::file(app, true, "vitals.json")
}

fn save_settings() {
    let Some(h) = HUD.get() else { return };
    let Some(settings) = with(|s| s.settings.clone()) else { return };
    if let Some(file) = settings_file(&h.app) {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, serde_json::to_string_pretty(&settings).unwrap_or_default());
    }
}

pub fn start(app: &AppHandle) {
    let settings: Settings = settings_file(app)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let _ = HUD.set(Hud {
        app: app.clone(),
        state: Mutex::new(State { locked: true, settings, ..Default::default() }),
    });
    tauri::async_runtime::spawn(async {
        // At most 5 updates a second: enough for a bar, cheap for the webview.
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        loop {
            tick.tick().await;
            let Some(h) = HUD.get() else { continue };
            let v = with(|s| std::mem::take(&mut s.dirty).then(|| s.vitals.clone())).flatten();
            if let Some(v) = v {
                let _ = h.app.emit_to(WINDOW, "vitals", v);
            }
        }
    });
}

/// Connection state from the telemetry client.
pub fn status(status: &TelemetryStatus) {
    let game = status.state != "no-game";
    if with(|s| std::mem::replace(&mut s.game, game) != game) == Some(true) {
        if let Some(h) = HUD.get() {
            sync_window(&h.app);
        }
        crate::squad::game_changed(game);
    }
    with(|s| {
        let live = status.state == "connected";
        if !live {
            s.vitals = Vitals { reason: Some(status.state.clone()), ..Default::default() };
            s.place = None;
            s.dirty = true;
        } else if s.vitals.reason.as_deref() != Some("menu") && !s.vitals.live {
            s.vitals.live = true;
            s.vitals.reason = None;
            s.dirty = true;
        }
    });
}

fn ratio(raw: f32, max_seen: &mut f32) -> f32 {
    *max_seen = max_seen.max(raw);
    if *max_seen <= 1.0001 {
        raw.clamp(0.0, 1.0)
    } else {
        (raw / *max_seen).clamp(0.0, 1.0)
    }
}

pub fn frame(frame: &pb::TelemetryStreamResponse) {
    use pb::game_event::GameEventType as E;
    let now = Utc::now();
    let has = |t: E| frame.events.as_ref().is_some_and(|e| e.events.iter().any(|ev| ev.r#type == t as i32));
    with(|s| {
        let before = s.vitals.clone();
        let v = &mut s.vitals;

        if let Some(g) = &frame.game {
            let in_game = g.state == pb::GameState::InGame as i32 || g.state == pb::GameState::Unspecified as i32;
            v.live = in_game;
            v.reason = (!in_game).then(|| "menu".to_string());
        } else if v.reason.is_none() {
            v.live = true;
        }

        if let Some(actor) = &frame.actor {
            if let Some(l) = actor.state.as_ref().and_then(|st| st.location.as_ref()) {
                s.place = l.hierarchy.last().map(|n| LocName { id: n.id.clone(), display_name: n.display_name.clone() });
            }
            if let Some(vit) = &actor.vitals {
                v.health = vit.health.as_ref().map(Gauge::from);
                v.oxygen = vit.oxygen.as_ref().map(Gauge::from);
                v.hunger = vit.hunger.as_ref().map(Gauge::from);
                v.thirst = vit.thirst.as_ref().map(Gauge::from);
                v.body_temperature = vit.body_temperature.as_ref().map(Gauge::from);
                v.heart_rate = Some(vit.heart_rate);
            }
            if let Some(env) = &actor.environment {
                v.breathable = Some(env.breathable_atmosphere);
                v.radiation = Some(env.ambient_radiation_rate);
            }
        }

        // Condition: events first, then what health says.
        let health = v.health.map(|g| g.current);
        if has(E::ActorSpawn) || has(E::ActorRespawn) {
            v.condition = Condition::Ok;
            v.since = None;
        }
        if has(E::ActorDead) {
            v.condition = Condition::Dead;
            v.since = Some(now);
        } else if has(E::ActorDowned) && v.condition != Condition::Dead {
            v.condition = Condition::Downed;
            v.since = Some(now);
            s.downed_low = health.unwrap_or(0.0);
        } else {
            match (v.condition, health) {
                (Condition::Downed, Some(h)) => {
                    s.downed_low = s.downed_low.min(h);
                    if h >= s.downed_low + REVIVE_MARGIN {
                        v.condition = Condition::Ok;
                        v.since = None;
                    }
                }
                (Condition::Unknown, Some(h)) if h > 0.0 => v.condition = Condition::Ok,
                _ => {}
            }
            if health.is_some_and(|h| h <= 0.0) && v.condition != Condition::Dead {
                v.condition = Condition::Dead;
                v.since = Some(now);
            }
        }

        let seated = frame
            .actor
            .as_ref()
            .and_then(|a| a.state.as_ref())
            .is_some_and(|st| st.crew_role != pb::ActorCrewRole::Unspecified as i32);
        match frame.vehicle.as_ref().and_then(|f| f.state.as_ref()).filter(|_| seated) {
            Some(vs) if !vs.class_name.is_empty() => {
                if v.ship.as_ref().map(|sh| sh.class_name.as_str()) != Some(vs.class_name.as_str()) {
                    s.hull_max = 0.0;
                    s.shield_max = 0.0;
                }
                use pb::vehicle_annunciator::AnnunciatorState as A;
                let lit = vs.annunciators.as_ref().is_some_and(|a| {
                    matches!(a.hit(), A::MinorFlashing | A::MinorOn | A::MajorFlashing | A::MajorOn)
                });
                let last_hit = if lit {
                    Some(now)
                } else {
                    v.ship.as_ref().filter(|sh| sh.class_name == vs.class_name).and_then(|sh| sh.last_hit)
                };
                v.ship = Some(Ship {
                    last_hit,
                    class_name: vs.class_name.clone(),
                    hull: vs.health.map(|h| ratio(h, &mut s.hull_max)),
                    shields: vs.shields.as_ref().map(|sh| ratio(sh.level, &mut s.shield_max)),
                });
            }
            _ if frame.actor.is_some() => v.ship = None,
            _ => {}
        }

        if *v != before {
            s.dirty = true;
        }
    });
}

fn place(app: &AppHandle) -> Option<PhysicalPosition<i32>> {
    let (x, y) = with(|s| (s.settings.x, s.settings.y))?;
    if let (Some(x), Some(y)) = (x, y) {
        return Some(PhysicalPosition::new(x, y));
    }
    // Default: the bottom left corner of the primary monitor. The panel sits at
    // the bottom of its window, so it hugs the corner whatever it shows.
    let m = app.primary_monitor().ok().flatten()?;
    let scale = m.scale_factor();
    Some(PhysicalPosition::new(
        m.position().x + (MARGIN * scale) as i32,
        m.position().y + m.size().height as i32 - ((HEIGHT + MARGIN) * scale) as i32,
    ))
}

fn open(app: &AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(WINDOW) {
        return w.show().map_err(|e| e.to_string());
    }
    let w = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Fleetyards Overlay · Vitals")
        .inner_size(WIDTH, HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    if let Some(p) = place(app) {
        let _ = w.set_position(p);
    }
    // Locked: clicks pass through to the game.
    let locked = with(|s| s.locked).unwrap_or(true);
    let _ = w.set_ignore_cursor_events(locked);
    w.show().map_err(|e| e.to_string())?;
    with(|s| s.dirty = true);
    Ok(())
}

/// Star Citizen is running.
pub fn game() -> bool {
    with(|s| s.game).unwrap_or(false)
}

/// The player's vitals and place, while they are in game.
pub fn current() -> Option<(Vitals, Option<LocName>)> {
    with(|s| s.vitals.live.then(|| (s.vitals.clone(), s.place.clone()))).flatten()
}

pub fn shown() -> bool {
    with(|s| s.settings.shown).unwrap_or(false)
}

/// On screen: switched on and the game is running.
pub fn visible() -> bool {
    with(|s| s.settings.shown && s.game).unwrap_or(false)
}

pub fn locked() -> bool {
    with(|s| s.locked).unwrap_or(true)
}

/// The HUD is on screen when it is switched on and the game is running.
fn sync_window(app: &AppHandle) {
    let (shown, game) = with(|s| (s.settings.shown, s.game)).unwrap_or((false, false));
    if shown && game {
        let _ = open(app);
    } else if let Some(w) = app.get_webview_window(WINDOW) {
        if !locked() {
            set_locked(app, true);
        }
        let _ = w.hide();
    }
    crate::update_tray_vitals(app);
}

/// Switches the HUD on or off; remembered across starts.
pub fn set_shown(app: &AppHandle, on: bool) {
    with(|s| s.settings.shown = on);
    if !on {
        set_locked(app, true);
    }
    sync_window(app);
    save_settings();
}

/// Unlocked, the HUD takes the mouse so it can be dragged; locked, clicks go to the game.
pub fn set_locked(app: &AppHandle, locked: bool) {
    with(|s| s.locked = locked);
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.set_ignore_cursor_events(locked);
        if locked {
            // Moved to another part of the screen, the cards may have to change sides.
            let height = with(|s| s.extra.height).unwrap_or(0.0);
            if let Some(above) = extend(&w, height) {
                let _ = app.emit_to(WINDOW, "vitals-squad-above", above);
            }
            if let Some(p) = base_position(&w) {
                with(|s| {
                    s.settings.x = Some(p.x);
                    s.settings.y = Some(p.y);
                });
                save_settings();
            }
        }
    }
    let _ = app.emit_to(WINDOW, "vitals-locked", locked);
    crate::update_tray_vitals(app);
}

#[tauri::command]
pub fn vitals_snapshot() -> Vitals {
    with(|s| s.vitals.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn vitals_locked() -> bool {
    locked()
}

/// The squad's cards are `height` CSS pixels tall now. Returns whether they
/// belong above the vitals.
#[tauri::command]
pub fn vitals_extend(app: AppHandle, height: f64) -> bool {
    let height = height.clamp(0.0, 1000.0);
    app.get_webview_window(WINDOW).and_then(|w| extend(&w, height)).unwrap_or(true)
}

#[tauri::command]
pub fn vitals_lock(app: AppHandle) {
    set_locked(&app, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squad_cards_go_above_unless_the_screen_ends() {
        // Bottom left of a 1440p screen at 150 %.
        let e = Extra::new(100.0, 1.5, 1083, 0);
        assert_eq!((e.up, e.above()), (150, true));
        // At the top: the window grows downwards instead.
        let e = Extra::new(100.0, 1.5, 149, 0);
        assert_eq!((e.up, e.above()), (0, false));
        // A monitor that starts above the primary one.
        assert!(Extra::new(100.0, 1.0, -500, -1080).above());
        assert_eq!(Extra::new(0.0, 1.5, 0, 0), Extra::default());
    }
}
