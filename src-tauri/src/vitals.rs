//! The vitals HUD: a small, click-through window over the game that shows the
//! player's own health, oxygen and state (ok, downed, dead), and the hull and
//! shields of the ship they sit in.
//!
//! [`Vitals`] is kept compact and free of anything identifying beyond the ship,
//! so the same structure can later be shared with a squad.
//!
//! Window settings (shown, position, size) live in `<config>/vitals.json`.
//!
//! The HUD hotkey unlocks it and gives it the keyboard, so it can be moved and
//! sized in game without a mouse cursor (arrow keys, + and −); pressed again,
//! it locks the HUD and gives the keyboard back to the game.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::session::LocName;
use crate::telemetry::{pb, TelemetryStatus};

pub const WINDOW: &str = "vitals";
const WIDTH: f64 = 280.0;
/// Until the page says how tall its content is. Positions saved by 0.4 and
/// older are the top of a window this tall, with the HUD at its bottom.
const HEIGHT: f64 = 230.0;
/// Gap to the screen edges in the default position.
const MARGIN: f64 = 8.0;
/// How far the HUD can be scaled down and up.
const MIN_SCALE: f64 = 0.6;
const MAX_SCALE: f64 = 2.0;
/// While downed or dead, a rise this many health points above the lowest value counts as back up.
const REVIVE_MARGIN: f32 = 10.0;
/// The first health values after a death can still be from before it.
const DEATH_SETTLES: chrono::Duration = chrono::Duration::seconds(5);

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

/// A running quantum jump. Times instead of what is left, so the countdown goes
/// on while the player is out of their seat and the game says nothing about it.
#[derive(Serialize, Clone, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Jump {
    pub destination: Option<LocName>,
    pub started: DateTime<Utc>,
    pub arrives: Option<DateTime<Utc>>,
}

/// What the HUD window gets: the vitals and what only the player themselves sees.
#[derive(Serialize, Clone, Default)]
pub struct Hud {
    #[serde(flatten)]
    vitals: Vitals,
    jump: Option<Jump>,
    /// The place and the one around it, "Area18 · ArcCorp".
    place: Option<String>,
}

/// What there is to share with a squad. The places in it need the player's consent.
#[derive(Clone, Default)]
pub struct Own {
    pub vitals: Vitals,
    pub place: Option<LocName>,
    /// From the system down to `place`, which comes last.
    pub path: Vec<LocName>,
    pub jump: Option<Jump>,
    /// The game server the player is on. Shared without the place switch: it
    /// tells who plays together, not where.
    pub shard: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Settings {
    shown: bool,
    x: Option<i32>,
    /// The anchored edge; for the bottom one minus [`HEIGHT`], as 0.4 saved it.
    y: Option<i32>,
    #[serde(default)]
    from_top: bool,
    #[serde(default)]
    hide_quantum: bool,
    #[serde(default)]
    show_place: bool,
    /// 1 is the HUD's own size; `None` from before it could be scaled.
    #[serde(default)]
    scale: Option<f64>,
}

/// Within the limits.
fn limit_scale(scale: f64) -> f64 {
    let s = if scale.is_finite() { scale } else { 1.0 };
    s.clamp(MIN_SCALE, MAX_SCALE)
}

/// Within the limits, in steps of 5 %, for the keys, buttons and wheel.
fn step_scale(scale: f64) -> f64 {
    (limit_scale(scale) * 20.0).round() / 20.0
}

#[derive(Default)]
struct State {
    vitals: Vitals,
    dirty: bool,
    /// Lowest health while downed or dead, to notice a revive the game sends no
    /// event for, or a respawn whose event didn't get here.
    lowest: f32,
    /// Spawned, but health hasn't been above zero yet: it is still the dead body's.
    spawning: bool,
    /// Highest raw hull and shield values seen per ship, for non-0–1 scales.
    hull_max: f32,
    shield_max: f32,
    locked: bool,
    anchor: Option<Anchor>,
    /// The innermost named place the player is in. Not part of [`Vitals`]:
    /// it only leaves this module for a squad the player shares it with.
    place: Option<LocName>,
    /// The path to it from the system, the place last.
    path: Vec<LocName>,
    /// The same place for the HUD, see [`Hud::place`].
    place_label: Option<String>,
    jump: Option<Jump>,
    /// The game server (shard) the player is on.
    shard: Option<String>,
    /// Star Citizen is running: the HUD only shows then.
    game: bool,
    settings: Settings,
    /// The corner of the unlocked HUD that is being pulled with the mouse.
    pull: Option<Pull>,
    /// The page's content height in CSS pixels, as it last said.
    content: f64,
    /// The window that had the keyboard before the HUD hotkey took it.
    #[cfg(windows)]
    gave_focus: Option<isize>,
}

/// How far the arrival has to move before the HUD hears of it.
const ARRIVAL_STEP: chrono::Duration = chrono::Duration::seconds(1);

pub(crate) fn place_label(hierarchy: &[pb::LocationName]) -> Option<String> {
    let mut names: Vec<&str> = hierarchy.iter().map(|n| n.display_name.trim()).filter(|n| !n.is_empty()).collect();
    names.dedup();
    let label: Vec<&str> = names.into_iter().rev().take(2).collect();
    (!label.is_empty()).then(|| label.join(" · "))
}

impl State {
    fn hud(&self) -> Hud {
        Hud {
            vitals: self.vitals.clone(),
            jump: self.jump.clone().filter(|_| !self.settings.hide_quantum),
            place: self.place_label.clone().filter(|_| self.settings.show_place),
        }
    }

    fn travel(&mut self, quantum: Option<&pb::VehicleQuantumTravel>, now: DateTime<Utc>) {
        let Some(q) = quantum else {
            // Out of the seat: on until it should be there.
            self.jump = self.jump.take().filter(|j| j.arrives.is_some_and(|at| now < at));
            return;
        };
        if q.state != pb::QuantumTravelState::Traveling as i32 {
            self.jump = None;
            return;
        }
        let jump = self.jump.get_or_insert_with(|| Jump { started: now, ..Default::default() });
        if let Some(d) = q.destination.as_ref().filter(|d| !d.display_name.is_empty()) {
            jump.destination = Some(LocName { id: d.id.clone(), display_name: d.display_name.clone() });
        }
        if let Some(eta) = q.eta_seconds.filter(|s| s.is_finite() && (0.0..86_400.0).contains(s)) {
            let at = now + chrono::Duration::milliseconds((eta * 1000.0) as i64);
            if jump.arrives.is_none_or(|old| (at - old).abs() >= ARRIVAL_STEP) {
                jump.arrives = Some(at);
            }
        }
    }

    fn set_condition(&mut self, condition: Condition, since: Option<DateTime<Utc>>) {
        if condition == Condition::Dead && self.vitals.condition != Condition::Dead {
            crate::injuries::died();
        }
        self.vitals.condition = condition;
        self.vitals.since = since;
    }

    /// Events first, then what health says. `health` is only what this frame
    /// brought, not an older value.
    fn update_condition(&mut self, events: &[i32], health: Option<Gauge>, now: DateTime<Utc>) {
        use pb::game_event::GameEventType as E;
        let mut fell = false;
        for &event in events {
            if event == E::ActorSpawn as i32 || event == E::ActorRespawn as i32 {
                self.set_condition(Condition::Ok, None);
                self.spawning = true;
                fell = false;
            } else if event == E::ActorDead as i32 {
                self.set_condition(Condition::Dead, Some(now));
                fell = true;
            } else if event == E::ActorDowned as i32 && self.vitals.condition != Condition::Dead {
                self.set_condition(Condition::Downed, Some(now));
                fell = true;
            }
        }
        if fell {
            self.spawning = false;
            self.lowest = health.map_or(f32::MAX, |h| h.current);
            return;
        }

        let Some(health) = health else { return };
        let up = health.current > 0.0;
        if up {
            self.spawning = false;
        }
        self.lowest = self.lowest.min(health.current);
        let risen = health.current >= self.lowest + REVIVE_MARGIN;
        match self.vitals.condition {
            Condition::Dead => {
                let settled = self.vitals.since.is_none_or(|at| now - at >= DEATH_SETTLES);
                if risen || (settled && health.current > health.max / 2.0) {
                    self.set_condition(Condition::Ok, None);
                }
            }
            _ if !up && !self.spawning => {
                self.set_condition(Condition::Dead, Some(now));
                self.lowest = health.current;
            }
            Condition::Downed if risen => self.set_condition(Condition::Ok, None),
            Condition::Unknown if up => self.set_condition(Condition::Ok, None),
            _ => {}
        }
    }
}

/// The edge of the HUD that stays put while its content grows and shrinks:
/// the bottom one, or the top one in the upper half of the screen.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Anchor {
    x: i32,
    /// In physical pixels, like `x`.
    edge: i32,
    from_top: bool,
}

impl Anchor {
    /// Where a window of `height` starts, kept between the screen's edges.
    fn top(&self, height: i32, screen: (i32, i32)) -> i32 {
        let y = if self.from_top { self.edge } else { self.edge - height };
        y.min(screen.1 - height).max(screen.0)
    }
}

/// A corner being pulled to size the HUD; the opposite corner stays put.
/// All in physical pixels, as they were when the pull began.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Pull {
    /// The pulled corner is a left one, a top one.
    left: bool,
    top: bool,
    cursor: (f64, f64),
    /// The corner that stays put.
    fixed: (i32, i32),
    size: (f64, f64),
    scale: f64,
}

impl Pull {
    /// The scale that keeps the corner nearest to the cursor. The HUD keeps its
    /// proportions, so only the way along its diagonal counts.
    fn scale(&self, cursor: (f64, f64)) -> f64 {
        let out = |by: f64, negative: bool| if negative { -by } else { by };
        let dx = out(cursor.0 - self.cursor.0, self.left);
        let dy = out(cursor.1 - self.cursor.1, self.top);
        let (w, h) = self.size;
        limit_scale(self.scale * (1.0 + (dx * w + dy * h) / (w * w + h * h)))
    }

    /// Where the HUD hangs from once it is `width` wide.
    fn anchor(&self, width: i32) -> Anchor {
        let x = if self.left { self.fixed.0 - width } else { self.fixed.0 };
        Anchor { x, edge: self.fixed.1, from_top: !self.top }
    }
}

/// Top and bottom of a monitor.
fn span(m: &Monitor) -> (i32, i32) {
    (m.position().y, m.position().y + m.size().height as i32)
}

fn from_top() -> bool {
    with(|s| s.anchor.is_some_and(|a| a.from_top)).unwrap_or(false)
}

/// The anchor for where the window is right now.
fn current_anchor(w: &WebviewWindow, from_top: bool) -> Option<Anchor> {
    let p = w.outer_position().ok()?;
    let height = w.outer_size().ok()?.height as i32;
    Some(Anchor { x: p.x, edge: if from_top { p.y } else { p.y + height }, from_top })
}

/// Makes the window as tall as its content, `height` CSS pixels.
fn fit(w: &WebviewWindow, height: f64) -> Option<()> {
    with(|s| s.content = height);
    // While it is being moved, the window itself says where it belongs.
    let anchor = if locked() { with(|s| s.anchor)? } else { current_anchor(w, from_top()) }?;
    place(w, anchor, height)
}

/// Puts the window at its anchor, `height` CSS pixels tall.
fn place(w: &WebviewWindow, anchor: Anchor, height: f64) -> Option<()> {
    let inside = if anchor.from_top { anchor.edge } else { anchor.edge - 1 };
    let monitor = w
        .monitor_from_point(anchor.x as f64, inside as f64)
        .ok()
        .flatten()
        .or_else(|| w.current_monitor().ok().flatten())
        .or_else(|| w.primary_monitor().ok().flatten())?;
    let factor = monitor.scale_factor() * scale();
    let px = |css: f64| (css * factor).round() as i32;
    let top = anchor.top(px(height), span(&monitor));
    put(w, anchor.x, top, px(WIDTH), px(height))
}

/// Size and position in one step, or the HUD would jump for a moment.
#[cfg(windows)]
fn put(w: &WebviewWindow, x: i32, y: i32, width: i32, height: i32) -> Option<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    let hwnd = w.hwnd().ok()?.0;
    unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE) };
    Some(())
}

#[cfg(target_os = "linux")]
fn put(w: &WebviewWindow, x: i32, y: i32, width: i32, height: i32) -> Option<()> {
    crate::linux::place(w, x, y, width, height);
    Some(())
}

/// Dragged into the other half of the screen, the HUD turns around.
pub fn moved(app: &AppHandle) {
    // Not under the cursor while a corner is pulled; it catches up afterwards.
    if locked() || with(|s| s.pull.is_some()).unwrap_or(false) {
        return;
    }
    let Some(w) = app.get_webview_window(WINDOW) else { return };
    // Being put in its place before it opens is no dragging.
    if !w.is_visible().unwrap_or(false) {
        return;
    }
    let (Ok(p), Ok(size), Ok(Some(m))) = (w.outer_position(), w.outer_size(), w.current_monitor()) else { return };
    let (top, bottom) = span(&m);
    let upper = p.y + size.height as i32 / 2 < (top + bottom) / 2;
    if upper != from_top() {
        let anchor = current_anchor(&w, upper);
        with(|s| s.anchor = anchor);
        let _ = app.emit_to(WINDOW, "vitals-from-top", upper);
    }
}

struct Window {
    app: AppHandle,
    state: Mutex<State>,
}

static HUD: OnceLock<Window> = OnceLock::new();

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
    let _ = HUD.set(Window {
        app: app.clone(),
        state: Mutex::new(State { locked: true, settings, content: HEIGHT, ..Default::default() }),
    });
    tauri::async_runtime::spawn(async {
        // At most 5 updates a second: enough for a bar, cheap for the webview.
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        loop {
            tick.tick().await;
            let Some(h) = HUD.get() else { continue };
            let v = with(|s| std::mem::take(&mut s.dirty).then(|| s.hud())).flatten();
            if let Some(v) = v {
                let _ = h.app.emit_to(WINDOW, "vitals", v);
            }
        }
    });
    #[cfg(target_os = "linux")]
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(1));
        if shown() && locked() && game() {
            crate::linux::raise_hud();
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
        crate::beacons::wake();
    }
    with(|s| {
        let live = status.state == "connected";
        if !live {
            s.vitals = Vitals { reason: Some(status.state.clone()), ..Default::default() };
            s.place = None;
            s.path.clear();
            s.place_label = None;
            s.jump = None;
            s.shard = None;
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
    let now = Utc::now();
    with(|s| {
        let before = (s.vitals.clone(), s.jump.clone(), s.place_label.clone());
        let v = &mut s.vitals;

        if let Some(g) = &frame.game {
            let in_game = g.state == pb::GameState::InGame as i32 || g.state == pb::GameState::Unspecified as i32;
            v.live = in_game;
            v.reason = (!in_game).then(|| "menu".to_string());
            // Not every frame has the debug block; the last shard holds until one does.
            if let Some(d) = &g.debug {
                s.shard = d.shard_id.as_deref().and_then(shard);
            }
        } else if v.reason.is_none() {
            v.live = true;
        }

        if let Some(actor) = &frame.actor {
            if let Some(l) = actor.state.as_ref().and_then(|st| st.location.as_ref()) {
                s.place_label = place_label(&l.hierarchy);
                s.path = l.hierarchy.iter().map(|n| LocName { id: n.id.clone(), display_name: n.display_name.clone() }).collect();
                s.place = s.path.last().cloned();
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

        if s.vitals.reason.as_deref() == Some("menu") {
            s.set_condition(Condition::Unknown, None);
        } else {
            let events: Vec<i32> = frame.events.iter().flat_map(|e| &e.events).map(|ev| ev.r#type).collect();
            let health = frame.actor.as_ref().and_then(|a| a.vitals.as_ref()).and_then(|v| v.health.as_ref());
            s.update_condition(&events, health.map(Gauge::from), now);
        }
        if s.vitals.live && s.vitals.condition != Condition::Dead {
            s.travel(frame.vehicle.as_ref().and_then(|f| f.state.as_ref()).and_then(|vs| vs.quantum_travel.as_ref()), now);
        } else {
            s.jump = None;
        }
        let v = &mut s.vitals;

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

        if (&s.vitals, &s.jump, &s.place_label) != (&before.0, &before.1, &before.2) {
            s.dirty = true;
        }
    });
}

fn scale_at(app: &AppHandle, x: i32, y: i32) -> f64 {
    let at = app.monitor_from_point(x as f64, y as f64).ok().flatten();
    at.or_else(|| app.primary_monitor().ok().flatten()).map_or(1.0, |m| m.scale_factor())
}

fn saved_anchor(app: &AppHandle) -> Option<Anchor> {
    let settings = with(|s| s.settings.clone())?;
    if let (Some(x), Some(y)) = (settings.x, settings.y) {
        let offset = if settings.from_top { 0 } else { (HEIGHT * scale_at(app, x, y)).round() as i32 };
        return Some(Anchor { x, edge: y + offset, from_top: settings.from_top });
    }
    // Default: the bottom left corner of the primary monitor.
    let m = app.primary_monitor().ok().flatten()?;
    let margin = (MARGIN * m.scale_factor()) as i32;
    Some(Anchor { x: m.position().x + margin, edge: span(&m).1 - margin, from_top: false })
}

fn save_anchor(app: &AppHandle, a: Anchor) {
    let offset = if a.from_top { 0 } else { (HEIGHT * scale_at(app, a.x, a.edge - 1)).round() as i32 };
    with(|s| {
        s.anchor = Some(a);
        s.settings.x = Some(a.x);
        s.settings.y = Some(a.edge - offset);
        s.settings.from_top = a.from_top;
    });
    save_settings();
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
    #[cfg(target_os = "linux")]
    crate::linux::float(&w, locked());
    // Zoom scales everything on the page alike; the window is sized to match.
    let _ = w.set_zoom(scale());
    let anchor = saved_anchor(app);
    with(|s| s.anchor = anchor);
    if let Some(anchor) = anchor {
        place(&w, anchor, HEIGHT);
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

/// The player's state, while they are in game.
pub fn current() -> Option<Own> {
    with(|s| {
        s.vitals.live.then(|| Own {
            vitals: s.vitals.clone(),
            place: s.place.clone(),
            path: s.path.clone(),
            jump: s.jump.clone(),
            shard: s.shard.clone(),
        })
    })
    .flatten()
}

/// A server's ID, as the squad gets it. The menu runs on a shard of its own,
/// "local_shard", which says nothing about where the player will be.
fn shard(id: &str) -> Option<String> {
    let ok = !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    (ok && id != "local_shard").then(|| id.to_string())
}

pub fn shown() -> bool {
    with(|s| s.settings.shown).unwrap_or(false)
}

pub fn locked() -> bool {
    with(|s| s.locked).unwrap_or(true)
}

/// How much bigger than its own size the HUD is drawn.
pub fn scale() -> f64 {
    limit_scale(with(|s| s.settings.scale).flatten().unwrap_or(1.0))
}

/// Draws the HUD `scale` times its own size; remembered across starts.
pub fn set_scale(app: &AppHandle, scale: f64) -> f64 {
    let scale = step_scale(scale);
    with(|s| s.settings.scale = Some(scale));
    save_settings();
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.set_zoom(scale);
        let anchor = if locked() { with(|s| s.anchor).flatten() } else { current_anchor(&w, from_top()) };
        if let (Some(anchor), Some(content)) = (anchor, with(|s| s.content)) {
            place(&w, anchor, content);
        }
    }
    let _ = app.emit_to(WINDOW, "vitals-scale", scale);
    crate::window::changed(app);
    scale
}

/// The HUD hotkey: unlocks the HUD and gives it the keyboard, or locks it again.
pub fn hotkey(app: &AppHandle) {
    if !shown() {
        return;
    }
    if !locked() {
        return set_locked(app, true);
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        let before = unsafe { GetForegroundWindow() } as isize;
        with(|s| s.gave_focus = (before != 0).then_some(before));
    }
    set_locked(app, false);
    if let Some(w) = app.get_webview_window(WINDOW) {
        crate::hotkey::take_focus(&w);
        let _ = w.set_focus();
    }
}

/// Back to the window the HUD hotkey took the keyboard from, the game.
fn give_focus_back(w: &WebviewWindow) {
    #[cfg(windows)]
    if let Some(before) = with(|s| s.gave_focus.take()).flatten() {
        use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
        // Only while the HUD still has it: the player may have gone elsewhere.
        if crate::hotkey::is_foreground(w) {
            unsafe { SetForegroundWindow(before as _) };
        }
    }
    #[cfg(not(windows))]
    let _ = w;
}

/// The HUD is on screen when it is switched on and the game is running, or
/// while it is being moved. Creates a window, so not for the main thread.
fn sync_window(app: &AppHandle) {
    if with(|s| s.settings.shown && (s.game || !s.locked)).unwrap_or(false) {
        let _ = open(app);
    } else if let Some(w) = app.get_webview_window(WINDOW) {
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

pub fn quantum_shown() -> bool {
    with(|s| !s.settings.hide_quantum).unwrap_or(true)
}

pub fn set_quantum_shown(on: bool) {
    with(|s| {
        s.settings.hide_quantum = !on;
        s.dirty = true;
    });
    save_settings();
}

pub fn place_shown() -> bool {
    with(|s| s.settings.show_place).unwrap_or(false)
}

pub fn set_place_shown(on: bool) {
    with(|s| {
        s.settings.show_place = on;
        s.dirty = true;
    });
    save_settings();
}

/// Unlocked, the HUD takes the mouse so it can be dragged; locked, clicks go to the game.
pub fn set_locked(app: &AppHandle, locked: bool) {
    let was_locked = with(|s| {
        s.pull = None;
        std::mem::replace(&mut s.locked, locked)
    })
    .unwrap_or(true);
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.set_ignore_cursor_events(locked);
        if locked && !was_locked {
            if let Some(anchor) = current_anchor(&w, from_top()) {
                save_anchor(app, anchor);
            }
            give_focus_back(&w);
        }
        #[cfg(target_os = "linux")]
        if locked != was_locked {
            crate::linux::float(&w, locked);
            if let (Some(anchor), Ok(size), Ok(scale)) = (with(|s| s.anchor).flatten(), w.outer_size(), w.scale_factor()) {
                place(&w, anchor, size.height as f64 / scale);
            }
        }
    }
    let _ = app.emit_to(WINDOW, "vitals-locked", locked);
    sync_window(app);
}

#[tauri::command]
pub fn vitals_snapshot() -> Hud {
    with(|s| s.hud()).unwrap_or_default()
}

#[tauri::command]
pub fn vitals_locked() -> bool {
    locked()
}

/// The HUD's content is `height` CSS pixels tall now.
#[tauri::command]
pub fn vitals_fit(app: AppHandle, height: f64) {
    if let Some(w) = app.get_webview_window(WINDOW) {
        fit(&w, height.clamp(1.0, 1200.0));
    }
}

/// Whether the HUD hangs from its top edge and grows downwards.
#[tauri::command]
pub fn vitals_from_top() -> bool {
    from_top()
}

#[tauri::command(async)]
pub fn vitals_lock(app: AppHandle) {
    set_locked(&app, true);
}

#[tauri::command]
pub fn vitals_scale() -> f64 {
    scale()
}

#[tauri::command(async)]
pub fn vitals_set_scale(app: AppHandle, scale: f64) -> f64 {
    set_scale(&app, scale)
}

/// A corner of the unlocked HUD was grabbed with the mouse.
#[tauri::command(async)]
pub fn vitals_pull_start(app: AppHandle, left: bool, top: bool) {
    if locked() {
        return;
    }
    let Some(w) = app.get_webview_window(WINDOW) else { return };
    let (Ok(p), Ok(size), Ok(cursor)) = (w.outer_position(), w.outer_size(), app.cursor_position()) else { return };
    let (width, height) = (size.width as i32, size.height as i32);
    let pull = Pull {
        left,
        top,
        cursor: (cursor.x, cursor.y),
        fixed: (if left { p.x + width } else { p.x }, if top { p.y + height } else { p.y }),
        size: (width.max(1) as f64, height.max(1) as f64),
        scale: scale(),
    };
    with(|s| s.pull = (!s.locked).then_some(pull));
}

/// Sizes the HUD to where the cursor is now. Asked of the system: the page's own
/// mouse coordinates change with its zoom. Saved when the corner is let go.
#[tauri::command(async)]
pub fn vitals_pull(app: AppHandle) -> f64 {
    let (Some(pull), Some(w)) = (with(|s| s.pull).flatten(), app.get_webview_window(WINDOW)) else { return scale() };
    let (Ok(cursor), Ok(factor)) = (app.cursor_position(), w.scale_factor()) else { return scale() };
    let scale = pull.scale((cursor.x, cursor.y));
    let content = with(|s| {
        s.settings.scale = Some(scale);
        s.content
    });
    let _ = w.set_zoom(scale);
    if let Some(content) = content {
        place(&w, pull.anchor((WIDTH * factor * scale).round() as i32), content);
    }
    scale
}

/// The corner was let go.
#[tauri::command(async)]
pub fn vitals_pull_end(app: AppHandle) {
    if with(|s| s.pull.take()).flatten().is_none() {
        return;
    }
    save_settings();
    moved(&app);
    crate::window::changed(&app);
}

/// Moves the unlocked HUD by `dx`, `dy` CSS pixels, for the arrow keys.
#[tauri::command]
pub fn vitals_nudge(app: AppHandle, dx: f64, dy: f64) {
    if locked() {
        return;
    }
    let Some(w) = app.get_webview_window(WINDOW) else { return };
    let (Ok(p), Ok(factor)) = (w.outer_position(), w.scale_factor()) else { return };
    let step = |css: f64| (css.clamp(-500.0, 500.0) * factor).round() as i32;
    let _ = w.set_position(tauri::PhysicalPosition::new(p.x + step(dx), p.y + step(dy)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use pb::game_event::GameEventType as E;

    /// Feeds one frame a second and says what the HUD shows after each.
    fn conditions(frames: &[(&[E], Option<f32>)]) -> Vec<Condition> {
        let mut s = State::default();
        let start = Utc::now();
        let step = |(i, (events, health)): (usize, &(&[E], Option<f32>))| {
            let events: Vec<i32> = events.iter().map(|e| *e as i32).collect();
            let health = health.map(|current| Gauge { current, max: 100.0 });
            s.update_condition(&events, health, start + chrono::Duration::seconds(i as i64));
            assert_eq!(s.vitals.since.is_some(), matches!(s.vitals.condition, Condition::Dead | Condition::Downed));
            s.vitals.condition
        };
        frames.iter().enumerate().map(step).collect()
    }

    use Condition::{Dead, Downed, Ok as Up, Unknown};

    #[test]
    fn a_pulled_corner_follows_the_cursor() {
        let pull = |left, top| Pull { left, top, cursor: (500.0, 500.0), fixed: (400, 300), size: (280.0, 200.0), scale: 1.0 };
        // Along the diagonal, away from the corner that stays: bigger, whichever corner it is.
        assert!((pull(false, false).scale((640.0, 600.0)) - 1.5).abs() < 1e-9);
        assert!((pull(true, true).scale((360.0, 400.0)) - 1.5).abs() < 1e-9);
        assert!((pull(false, true).scale((640.0, 400.0)) - 1.5).abs() < 1e-9);
        assert!((pull(true, false).scale((570.0, 450.0)) - 0.75).abs() < 1e-9);
        assert_eq!(pull(false, false).scale((500.0, 500.0)), 1.0);
        assert_eq!(pull(false, false).scale((5000.0, 5000.0)), MAX_SCALE);
        assert_eq!(pull(false, false).scale((-5000.0, -5000.0)), MIN_SCALE);
    }

    #[test]
    fn the_corner_across_from_a_pulled_one_stays() {
        let pull = |left, top| Pull { left, top, cursor: (0.0, 0.0), fixed: (400, 300), size: (280.0, 200.0), scale: 1.0 };
        assert_eq!(pull(false, false).anchor(420), Anchor { x: 400, edge: 300, from_top: true });
        assert_eq!(pull(true, true).anchor(420), Anchor { x: -20, edge: 300, from_top: false });
    }

    #[test]
    fn names_only_real_servers() {
        assert_eq!(shard("ptu_use1b_13459838_010").as_deref(), Some("ptu_use1b_13459838_010"));
        assert_eq!(shard("local_shard"), None);
        assert_eq!(shard(""), None);
        assert_eq!(shard("evil\n"), None);
    }

    #[test]
    fn a_respawn_ends_dead_without_its_event() {
        assert_eq!(conditions(&[(&[], Some(80.0)), (&[], Some(0.0)), (&[], Some(0.0)), (&[], Some(100.0))]), [Up, Dead, Dead, Up]);
        // The health from before the death comes along with the event.
        let late = [(&[E::ActorDead][..], Some(100.0)), (&[], Some(100.0)), (&[], Some(0.0)), (&[], Some(100.0))];
        assert_eq!(conditions(&late), [Dead, Dead, Dead, Up]);
    }

    #[test]
    fn a_respawn_ends_dead_if_health_never_showed_the_death() {
        let mut frames: Vec<(&[E], Option<f32>)> = vec![(&[E::ActorDead], Some(100.0))];
        frames.extend([(&[][..], None); 5]);
        frames.push((&[], Some(100.0)));
        let seen = conditions(&frames);
        assert!(seen[..6].iter().all(|c| *c == Dead));
        assert_eq!(seen[6], Up);
    }

    #[test]
    fn leftover_zero_health_is_no_second_death() {
        let frames = [(&[E::ActorDead][..], Some(0.0)), (&[E::ActorRespawn], Some(0.0)), (&[], Some(0.0)), (&[], Some(100.0)), (&[], Some(0.0))];
        assert_eq!(conditions(&frames), [Dead, Up, Up, Up, Dead]);
    }

    #[test]
    fn the_last_event_of_a_frame_counts() {
        assert_eq!(conditions(&[(&[E::ActorDead, E::ActorRespawn], Some(100.0))]), [Up]);
        assert_eq!(conditions(&[(&[E::ActorRespawn, E::ActorDead], Some(0.0))]), [Dead]);
    }

    #[test]
    fn downed_ends_with_a_revive_or_death() {
        let revived = [(&[][..], None), (&[E::ActorDowned], Some(12.0)), (&[], Some(8.0)), (&[], Some(15.0)), (&[], Some(18.0))];
        assert_eq!(conditions(&revived), [Unknown, Downed, Downed, Downed, Up]);
        assert_eq!(conditions(&[(&[E::ActorDowned], Some(9.0)), (&[], Some(0.0)), (&[E::ActorDowned], Some(0.0))]), [Downed, Dead, Dead]);
    }

    fn quantum(state: pb::QuantumTravelState, eta: Option<f32>) -> pb::VehicleQuantumTravel {
        let destination = Some(pb::LocationName { id: "x".into(), display_name: "Baijini Point".into() });
        pb::VehicleQuantumTravel { state: state as i32, eta_seconds: eta, destination, ..Default::default() }
    }

    #[test]
    fn a_jump_counts_on_without_the_seat() {
        use pb::QuantumTravelState::{Aligning, Cooldown, Traveling};
        let start = Utc::now();
        let at = |s: i64| start + chrono::Duration::seconds(s);
        let mut s = State::default();
        s.travel(Some(&quantum(Aligning, Some(60.0))), at(0));
        assert_eq!(s.jump, None);
        s.travel(Some(&quantum(Traveling, Some(60.0))), at(0));
        s.travel(Some(&quantum(Traveling, Some(49.5))), at(10));
        let jump = Jump { destination: Some(LocName { id: "x".into(), display_name: "Baijini Point".into() }), started: at(0), arrives: Some(at(60)) };
        assert_eq!(s.jump, Some(jump.clone()));
        s.travel(Some(&quantum(Traveling, Some(45.0))), at(20));
        assert_eq!(s.jump, Some(Jump { arrives: Some(at(65)), ..jump }));
        s.travel(None, at(64));
        assert!(s.jump.is_some());
        s.travel(None, at(65));
        assert_eq!(s.jump, None);
        s.travel(Some(&quantum(Traveling, None)), at(70));
        assert!(s.jump.is_some());
        s.travel(Some(&quantum(Cooldown, None)), at(71));
        assert_eq!(s.jump, None);
    }

    #[test]
    fn jump_and_place_follow_their_settings() {
        let old: Settings = serde_json::from_str(r#"{"shown":true,"x":1,"y":2}"#).unwrap();
        let mut s = State { settings: old, place_label: Some("Area18".into()), jump: Some(Jump::default()), ..Default::default() };
        assert_eq!((s.hud().jump.is_some(), s.hud().place), (true, None));
        s.settings.hide_quantum = true;
        s.settings.show_place = true;
        assert_eq!((s.hud().jump, s.hud().place.as_deref()), (None, Some("Area18")));
        let json = serde_json::to_value(s.hud()).unwrap();
        assert_eq!((&json["condition"], &json["place"]), (&"unknown".into(), &"Area18".into()));
    }

    #[test]
    fn names_the_place_and_the_one_around_it() {
        let label = |names: &[&str]| place_label(&names.iter().map(|n| pb::LocationName { display_name: n.to_string(), ..Default::default() }).collect::<Vec<_>>());
        assert_eq!(label(&["Stanton", "ArcCorp", "Area18"]).as_deref(), Some("Area18 · ArcCorp"));
        assert_eq!(label(&["Stanton", "", "Stanton"]).as_deref(), Some("Stanton"));
        assert_eq!(label(&[]), None);
    }

    #[test]
    fn scales_in_steps_within_limits() {
        assert_eq!(step_scale(1.0), 1.0);
        assert_eq!(step_scale(1.13), 1.15);
        assert_eq!(step_scale(0.1), MIN_SCALE);
        assert_eq!(step_scale(9.0), MAX_SCALE);
        assert_eq!(step_scale(f64::NAN), 1.0);
    }

    #[test]
    fn the_anchored_edge_stays_put() {
        let screen = (0, 1440);
        let bottom = Anchor { x: 8, edge: 1428, from_top: false };
        assert_eq!((bottom.top(120, screen), bottom.top(480, screen)), (1308, 948));
        let top = Anchor { x: 8, edge: 0, from_top: true };
        assert_eq!((top.top(120, screen), top.top(480, screen)), (0, 0));
        // Never past the edges, also on a monitor above the primary one.
        assert_eq!(Anchor { edge: 100, ..bottom }.top(480, screen), 0);
        assert_eq!(Anchor { edge: 1300, ..top }.top(480, screen), 960);
        assert_eq!(Anchor { edge: -600, ..bottom }.top(700, (-1080, 0)), -1080);
    }
}
