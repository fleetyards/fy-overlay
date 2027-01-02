//! The vitals HUD: a small, click-through window over the game that shows the
//! player's own health, oxygen and state (ok, downed, dead), and the hull and
//! shields of the ship they sit in.
//!
//! [`Vitals`] is kept compact and free of anything identifying beyond the ship,
//! so the same structure can later be shared with a squad.
//!
//! The squad list is a second window of the same kind with a place and size of
//! its own. The vitals are as big as their content; the squad list has a frame
//! the player sizes, and shows as much as fits.
//!
//! What needs saying right now is in a third one, see [`toasts`]. It is sized with
//! the vitals, and stays at the top of their screen until the player moves it.
//!
//! Window settings (shown, position, size) live in `<config>/vitals.json`.
//!
//! The HUD hotkey unlocks them and gives them the keyboard, so they can be moved
//! and sized in game without a mouse cursor (arrow keys, + and −, Tab for the
//! next one); pressed again, it locks them and gives the keyboard back to the game.

pub mod toasts;

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::session::LocName;
use crate::telemetry::{pb, TelemetryStatus};

pub const WINDOW: &str = "vitals";
pub const SQUAD_WINDOW: &str = "squad";
const WIDTH: f64 = 280.0;
/// Until the page says how tall its content is. Positions saved by 0.4 and
/// older are the top of a window this tall, with the HUD at its bottom.
const HEIGHT: f64 = 230.0;
/// Gap to the screen edges in the default position.
const MARGIN: f64 = 8.0;
/// Between the vitals and the squad list, until that has a place of its own.
const GAP: f64 = 12.0;
/// The squad list's frame until the player sizes it; its height is a share of the screen's.
const SQUAD_WIDTH: f64 = 340.0;
const SQUAD_HEIGHT: f64 = 0.75;
/// ... but no more than a squad of 40 needs.
const SQUAD_ENOUGH: f64 = 1200.0;
/// How far that frame can be sized, in CSS pixels before the scale.
const SQUAD_WIDTHS: (f64, f64) = (180.0, 900.0);
const SQUAD_HEIGHTS: (f64, f64) = (120.0, 2400.0);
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
    /// Why not live: "no-game", "starting", "not-enabled", "error", "menu".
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
#[serde(rename_all = "camelCase")]
pub struct Hud {
    #[serde(flatten)]
    vitals: Vitals,
    jump: Option<Jump>,
    /// The place and the one around it, "Area18 · ArcCorp".
    place: Option<String>,
    /// Whether the helmet is on; `None` if the game's log hasn't told.
    helmet: Option<bool>,
    /// When the player last got up from a seat, while they are up.
    left_seat: Option<DateTime<Utc>>,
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

/// One of the HUD's windows. Each can be moved, and all but the notifications sized.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Vitals,
    Squad,
    Toasts,
}

impl Part {
    const ALL: [Part; 3] = [Part::Vitals, Part::Squad, Part::Toasts];

    fn label(self) -> &'static str {
        match self {
            Part::Vitals => WINDOW,
            Part::Squad => SQUAD_WINDOW,
            Part::Toasts => toasts::WINDOW,
        }
    }

    pub fn of(label: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|p| p.label() == label)
    }

    fn window(self, app: &AppHandle) -> Option<WebviewWindow> {
        app.get_webview_window(self.label())
    }
}

/// Where the squad list is and how big; `None` until the player says.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct SquadFrame {
    x: Option<i32>,
    /// The anchored edge.
    edge: Option<i32>,
    from_top: bool,
    /// In CSS pixels, before the scale.
    width: Option<f64>,
    height: Option<f64>,
    scale: Option<f64>,
}

/// How big one of the windows is, for its page.
#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
pub struct Size {
    scale: f64,
    /// In CSS pixels, before the scale.
    width: f64,
    /// The most there is room for.
    height: f64,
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
    #[serde(default)]
    hide_squad: bool,
    #[serde(default)]
    squad: SquadFrame,
    /// Where the notifications are; `None` until the player moves them.
    #[serde(default)]
    toasts: Option<Anchor>,
}

impl Settings {
    fn scale_of(&mut self, part: Part) -> &mut Option<f64> {
        match part {
            Part::Vitals | Part::Toasts => &mut self.scale,
            Part::Squad => &mut self.squad.scale,
        }
    }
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

/// What is known about one of the windows while it is open.
#[derive(Default)]
struct Frame {
    anchor: Option<Anchor>,
    /// The corner of the unlocked window that is being pulled with the mouse.
    pull: Option<Pull>,
    /// The page's content height in CSS pixels, as it last said.
    content: f64,
    /// Where it was last put. Anywhere else, the player moved it.
    put: Option<(i32, i32)>,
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
    frames: [Frame; 3],
    /// The innermost named place the player is in. Not part of [`Vitals`]:
    /// it only leaves this module for a squad the player shares it with.
    place: Option<LocName>,
    /// The path to it from the system, the place last.
    path: Vec<LocName>,
    /// The same place for the HUD, see [`Hud::place`].
    place_label: Option<String>,
    jump: Option<Jump>,
    helmet: Option<bool>,
    seated: bool,
    left_seat: Option<DateTime<Utc>>,
    /// The game server (shard) the player is on.
    shard: Option<String>,
    /// Star Citizen is running: the HUD only shows then.
    game: bool,
    /// Others in the squad share a status: there is something to list.
    mates: bool,
    settings: Settings,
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
    fn frame(&mut self, part: Part) -> &mut Frame {
        &mut self.frames[part as usize]
    }

    /// Whether the window belongs on the screen.
    fn wants(&self, part: Part) -> bool {
        let on = self.settings.shown && (self.game || !self.locked);
        on && (part != Part::Squad || (!self.settings.hide_squad && (self.mates || !self.locked)))
    }

    fn hud(&self) -> Hud {
        Hud {
            vitals: self.vitals.clone(),
            jump: self.jump.clone().filter(|_| !self.settings.hide_quantum),
            place: self.place_label.clone().filter(|_| self.settings.show_place),
            helmet: self.helmet,
            left_seat: self.left_seat,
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

    /// Notes when the player gets up from a seat, a bed's too. Dying in one doesn't count.
    fn sit(&mut self, locomotion: i32, now: DateTime<Utc>) {
        use pb::ActorLocomotionState as L;
        if self.vitals.condition == Condition::Dead {
            (self.seated, self.left_seat) = (false, None);
        } else if locomotion == L::Seated as i32 {
            (self.seated, self.left_seat) = (true, None);
        } else if locomotion != L::Unspecified as i32 && std::mem::take(&mut self.seated) {
            self.left_seat = Some(now);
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
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
struct Anchor {
    /// The left edge; the middle of the notifications, which stays when they are scaled.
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

    /// How far it can grow before it meets the end of the screen.
    fn room(&self, screen: (i32, i32)) -> i32 {
        let room = if self.from_top { screen.1 - self.edge } else { self.edge - screen.0 };
        room.min(screen.1 - screen.0).max(1)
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

    /// The size that puts the corner under the cursor, for the squad list. In CSS
    /// pixels, each of them `unit` physical ones.
    fn frame(&self, cursor: (f64, f64), unit: f64) -> (f64, f64) {
        let dx = (cursor.0 - self.cursor.0) * if self.left { -1.0 } else { 1.0 };
        let dy = (cursor.1 - self.cursor.1) * if self.top { -1.0 } else { 1.0 };
        (within((self.size.0 + dx) / unit, SQUAD_WIDTHS), within((self.size.1 + dy) / unit, SQUAD_HEIGHTS))
    }

    /// Where the HUD hangs from once it is `width` wide.
    fn anchor(&self, width: i32) -> Anchor {
        let x = if self.left { self.fixed.0 - width } else { self.fixed.0 };
        Anchor { x, edge: self.fixed.1, from_top: !self.top }
    }
}

fn within(v: f64, (min, max): (f64, f64)) -> f64 {
    v.clamp(min, max).round()
}

/// Top and bottom of a monitor.
fn span(m: &Monitor) -> (i32, i32) {
    (m.position().y, m.position().y + m.size().height as i32)
}

fn from_top(part: Part) -> bool {
    // Until they are moved, the notifications are at the top.
    with(|s| s.frame(part).anchor.map_or(part == Part::Toasts, |a| a.from_top)).unwrap_or(false)
}

/// From the left edge of a window `width` wide to the `x` of its anchor.
fn lead(part: Part, width: i32) -> i32 {
    if part == Part::Toasts { width / 2 } else { 0 }
}

/// The anchor for where the window is right now.
fn current_anchor(w: &WebviewWindow, part: Part, from_top: bool) -> Option<Anchor> {
    let p = w.outer_position().ok()?;
    let size = w.outer_size().ok()?;
    let height = size.height as i32;
    Some(Anchor { x: p.x + lead(part, size.width as i32), edge: if from_top { p.y } else { p.y + height }, from_top })
}

/// Where the window belongs. While it is being moved, it says so itself.
fn anchor(app: &AppHandle, part: Part) -> Option<Anchor> {
    let known = with(|s| s.frame(part).anchor).flatten();
    // Not moved yet, they go where the vitals are.
    if part == Part::Toasts && known.is_none() {
        return saved_anchor(app, part);
    }
    let here = || part.window(app).and_then(|w| current_anchor(&w, part, from_top(part)));
    if locked() { known } else { here().or(known) }.or_else(|| saved_anchor(app, part))
}

fn monitor(app: &AppHandle, anchor: Anchor) -> Option<Monitor> {
    let inside = if anchor.from_top { anchor.edge } else { anchor.edge - 1 };
    let at = app.monitor_from_point(anchor.x as f64, inside as f64).ok().flatten();
    at.or_else(|| app.primary_monitor().ok().flatten())
}

/// How wide the window is, in CSS pixels before the scale.
fn width(part: Part) -> f64 {
    match part {
        Part::Vitals => WIDTH,
        Part::Toasts => toasts::WIDTH,
        Part::Squad => within(with(|s| s.settings.squad.width).flatten().unwrap_or(SQUAD_WIDTH), SQUAD_WIDTHS),
    }
}

fn size(app: &AppHandle, part: Part) -> Size {
    let scale = scale(part);
    let chosen = with(|s| s.settings.squad.height).flatten().filter(|_| part == Part::Squad);
    let height = anchor(app, part).and_then(|a| {
        let m = monitor(app, a)?;
        let px = m.scale_factor() * scale;
        let height = within(chosen.unwrap_or((m.size().height as f64 * SQUAD_HEIGHT / px).min(SQUAD_ENOUGH)), SQUAD_HEIGHTS);
        Some(height.min((a.room(span(&m)) as f64 / px).floor()))
    });
    Size { scale, width: width(part), height: height.or(chosen).unwrap_or(HEIGHT) }
}

/// Makes the window as tall as its content, `height` CSS pixels.
fn fit(w: &WebviewWindow, part: Part, height: f64) -> Option<()> {
    let pulled = with(|s| {
        let f = s.frame(part);
        f.content = height;
        f.pull.is_some()
    })?;
    // The corner has it; this follows once it is let go.
    if pulled {
        return None;
    }
    place(w, part, anchor(w.app_handle(), part)?, height)
}

/// Puts the window at its anchor, `height` CSS pixels tall.
fn place(w: &WebviewWindow, part: Part, anchor: Anchor, height: f64) -> Option<()> {
    let monitor = monitor(w.app_handle(), anchor)?;
    let factor = monitor.scale_factor() * scale(part);
    let px = |css: f64| (css * factor).round() as i32;
    let top = anchor.top(px(height), span(&monitor));
    let width = px(width(part));
    let x = anchor.x - lead(part, width);
    with(|s| s.frame(part).put = Some((x, top)));
    put(w, x, top, width, px(height))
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

/// Dragged into the other half of the screen, the window turns around.
pub fn moved(app: &AppHandle, part: Part) {
    // Not under the cursor while a corner is pulled; it catches up afterwards.
    if locked() || with(|s| s.frame(part).pull.is_some()).unwrap_or(false) {
        return;
    }
    let Some(w) = part.window(app) else { return };
    // Being put in its place before it opens is no dragging.
    if !w.is_visible().unwrap_or(false) {
        return;
    }
    let (Ok(p), Ok(size), Ok(Some(m))) = (w.outer_position(), w.outer_size(), w.current_monitor()) else { return };
    let (top, bottom) = span(&m);
    let upper = p.y + size.height as i32 / 2 < (top + bottom) / 2;
    let turned = upper != from_top(part);
    if part == Part::Toasts {
        let put = with(|s| s.frame(part).put).flatten();
        if put.is_some_and(|put| !elsewhere(put, (p.x, p.y))) {
            return;
        }
        let anchor = current_anchor(&w, part, upper);
        with(|s| s.frame(part).anchor = anchor);
    }
    if turned {
        let anchor = current_anchor(&w, part, upper);
        with(|s| s.frame(part).anchor = anchor);
        let _ = app.emit_to(part.label(), "vitals-from-top", upper);
    }
}

/// Whether a window isn't where it was put, give or take what rounding makes of it.
fn elsewhere(put: (i32, i32), now: (i32, i32)) -> bool {
    (put.0 - now.0).abs() > 2 || (put.1 - now.1).abs() > 2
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
        state: Mutex::new(State {
            locked: true,
            settings,
            frames: Part::ALL.map(|p| Frame { content: if p == Part::Toasts { 1.0 } else { HEIGHT }, ..Default::default() }),
            ..Default::default()
        }),
    });
    tauri::async_runtime::spawn(async {
        // At most 5 updates a second: enough for a bar, cheap for the webview.
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        loop {
            tick.tick().await;
            let Some(h) = HUD.get() else { continue };
            let v = with(|s| std::mem::take(&mut s.dirty).then(|| s.hud())).flatten();
            if let Some(v) = v {
                // For the vitals and the notifications.
                let _ = h.app.emit("vitals", v);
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
    if status.state != "connected" {
        crate::theme::ship(None);
    }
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
            (s.seated, s.left_seat) = (false, None);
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
    let helmet = crate::injuries::helmet();
    with(|s| {
        let before = (s.vitals.clone(), s.jump.clone(), s.place_label.clone(), s.helmet, s.left_seat);
        s.helmet = helmet;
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
        if !s.vitals.live {
            (s.seated, s.left_seat) = (false, None);
        } else if let Some(state) = frame.actor.as_ref().and_then(|a| a.state.as_ref()) {
            s.sit(state.locomotion, now);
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

        if (&s.vitals, &s.jump, &s.place_label, s.helmet, s.left_seat) != (&before.0, &before.1, &before.2, before.3, before.4) {
            s.dirty = true;
        }
    });
    crate::theme::ship(with(|s| s.vitals.ship.as_ref().map(|sh| sh.class_name.clone())).flatten().as_deref());
}

fn scale_at(app: &AppHandle, x: i32, y: i32) -> f64 {
    let at = app.monitor_from_point(x as f64, y as f64).ok().flatten();
    at.or_else(|| app.primary_monitor().ok().flatten()).map_or(1.0, |m| m.scale_factor())
}

fn saved_anchor(app: &AppHandle, part: Part) -> Option<Anchor> {
    let settings = with(|s| s.settings.clone())?;
    if part == Part::Toasts {
        return toasts::saved(app).or_else(|| toasts::usual(app));
    }
    if part == Part::Squad {
        let f = &settings.squad;
        if let (Some(x), Some(edge)) = (f.x, f.edge) {
            return Some(Anchor { x, edge, from_top: f.from_top });
        }
        // Default: beside the vitals, where neither gets in the other's way.
        let vitals = with(|s| s.frame(Part::Vitals).anchor).flatten().or_else(|| saved_anchor(app, Part::Vitals))?;
        let m = monitor(app, vitals)?;
        let px = |css: f64| (css * m.scale_factor()).round() as i32;
        let screen = (m.position().x, m.position().x + m.size().width as i32);
        let widths = (px(WIDTH * scale(Part::Vitals)), px(width(Part::Squad) * scale(Part::Squad)));
        return Some(Anchor { x: beside(vitals.x, widths, px(GAP), screen), ..vitals });
    }
    if let (Some(x), Some(y)) = (settings.x, settings.y) {
        let offset = if settings.from_top { 0 } else { (HEIGHT * scale_at(app, x, y)).round() as i32 };
        return Some(Anchor { x, edge: y + offset, from_top: settings.from_top });
    }
    // Default: the bottom left corner of the primary monitor.
    let m = app.primary_monitor().ok().flatten()?;
    let margin = (MARGIN * m.scale_factor()) as i32;
    Some(Anchor { x: m.position().x + margin, edge: span(&m).1 - margin, from_top: false })
}

/// Where a second window goes next to one at `x`: right of it, or left if the
/// screen ends there. `widths` are the first one's and the second one's.
fn beside(x: i32, widths: (i32, i32), gap: i32, screen: (i32, i32)) -> i32 {
    let right = x + widths.0 + gap;
    if right + widths.1 <= screen.1 { right } else { (x - gap - widths.1).max(screen.0) }
}

fn keep_anchor(app: &AppHandle, part: Part, a: Anchor) {
    let offset = if a.from_top { 0 } else { (HEIGHT * scale_at(app, a.x, a.edge - 1)).round() as i32 };
    with(|s| {
        s.frame(part).anchor = Some(a);
        match part {
            Part::Vitals => {
                s.settings.x = Some(a.x);
                s.settings.y = Some(a.edge - offset);
                s.settings.from_top = a.from_top;
            }
            Part::Squad => {
                s.settings.squad.x = Some(a.x);
                s.settings.squad.edge = Some(a.edge);
                s.settings.squad.from_top = a.from_top;
            }
            Part::Toasts => s.settings.toasts = Some(a),
        }
    });
}

fn open(app: &AppHandle, part: Part) -> Result<(), String> {
    if let Some(w) = part.window(app) {
        if part == Part::Toasts {
            toasts::follow(app);
        }
        return w.show().map_err(|e| e.to_string());
    }
    let title = match part {
        Part::Vitals => "Fleetyards Overlay · Vitals",
        Part::Squad => "Fleetyards Overlay · Squad",
        Part::Toasts => "Fleetyards Overlay · Notifications",
    };
    let content = with(|s| s.frame(part).content).unwrap_or(HEIGHT);
    let w = WebviewWindowBuilder::new(app, part.label(), WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(width(part), content)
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
    let _ = w.set_zoom(scale(part));
    let anchor = saved_anchor(app, part);
    // Only the player's own place for the notifications: they follow the vitals otherwise.
    let known = if part == Part::Toasts { toasts::saved(app) } else { anchor };
    with(|s| s.frame(part).anchor = known);
    if let Some(anchor) = anchor {
        place(&w, part, anchor, content);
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

/// The HUD says what's new over the game; without it, a notification has to.
pub fn says() -> bool {
    shown() && current().is_some()
}

pub fn locked() -> bool {
    with(|s| s.locked).unwrap_or(true)
}

/// How much bigger than its own size the window's content is drawn.
pub fn scale(part: Part) -> f64 {
    limit_scale(with(|s| *s.settings.scale_of(part)).flatten().unwrap_or(1.0))
}

/// Draws the content `scale` times its own size; remembered across starts.
pub fn set_scale(app: &AppHandle, part: Part, scale: f64) -> Size {
    let scale = step_scale(scale);
    // Before the size changes: the window tells where it is.
    let anchor = anchor(app, part);
    with(|s| *s.settings.scale_of(part) = Some(scale));
    save_settings();
    let size = size(app, part);
    if let Some(w) = part.window(app) {
        let _ = w.set_zoom(scale);
        if let (Some(anchor), Some(content)) = (anchor, with(|s| s.frame(part).content)) {
            place(&w, part, anchor, content.min(size.height));
        }
    }
    toasts::follow(app);
    let _ = app.emit_to(part.label(), "vitals-size", size);
    crate::window::changed(app);
    size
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
fn give_focus_back(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(before) = with(|s| s.gave_focus.take()).flatten() {
        use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
        // Only while the HUD still has it: the player may have gone elsewhere.
        if Part::ALL.iter().filter_map(|p| p.window(app)).any(|w| crate::hotkey::is_foreground(&w)) {
            unsafe { SetForegroundWindow(before as _) };
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

/// The HUD is on screen when it is switched on and the game is running, or
/// while it is being moved. Creates windows, so not for the main thread.
fn sync_window(app: &AppHandle) {
    for part in Part::ALL {
        if with(|s| s.wants(part)).unwrap_or(false) {
            let _ = open(app, part);
        } else if let Some(w) = part.window(app) {
            let _ = w.hide();
        }
    }
    crate::update_tray_vitals(app);
}

/// From the squad: whether others in it share a status.
pub fn squad_mates(app: &AppHandle, mates: bool) {
    if with(|s| std::mem::replace(&mut s.mates, mates) != mates) == Some(true) {
        let app = app.clone();
        std::thread::spawn(move || sync_window(&app));
    }
}

pub fn squad_shown() -> bool {
    with(|s| !s.settings.hide_squad).unwrap_or(true)
}

pub fn set_squad_shown(app: &AppHandle, on: bool) {
    with(|s| s.settings.hide_squad = !on);
    save_settings();
    sync_window(app);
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
        s.frames.iter_mut().for_each(|f| f.pull = None);
        std::mem::replace(&mut s.locked, locked)
    })
    .unwrap_or(true);
    for part in Part::ALL {
        let Some(w) = part.window(app) else { continue };
        let _ = w.set_ignore_cursor_events(locked);
        // Hidden, it wasn't moved.
        if locked && !was_locked && w.is_visible().unwrap_or(false) {
            let moved = part != Part::Toasts || with(|s| s.frame(part).anchor.is_some()).unwrap_or(false);
            if let Some(anchor) = current_anchor(&w, part, from_top(part)).filter(|_| moved) {
                keep_anchor(app, part, anchor);
            }
        }
        #[cfg(target_os = "linux")]
        if locked != was_locked {
            crate::linux::float(&w, locked);
            if let Some((Some(anchor), content)) = with(|s| (s.frame(part).anchor, s.frame(part).content)) {
                place(&w, part, anchor, content);
            }
        }
    }
    if locked && !was_locked {
        save_settings();
        give_focus_back(app);
    }
    for part in Part::ALL {
        let _ = app.emit_to(part.label(), "vitals-locked", locked);
    }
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

/// The content of the calling window is `height` CSS pixels tall now.
#[tauri::command]
pub fn vitals_fit(window: WebviewWindow, height: f64) {
    if let Some(part) = Part::of(window.label()) {
        fit(&window, part, height.clamp(1.0, SQUAD_HEIGHTS.1));
    }
}

/// Whether the calling window hangs from its top edge and grows downwards.
#[tauri::command]
pub fn vitals_from_top(window: WebviewWindow) -> bool {
    Part::of(window.label()).is_some_and(from_top)
}

#[tauri::command(async)]
pub fn vitals_lock(app: AppHandle) {
    set_locked(&app, true);
}

/// How big the calling window is.
#[tauri::command(async)]
pub fn vitals_size(app: AppHandle, window: WebviewWindow) -> Size {
    size(&app, Part::of(window.label()).unwrap_or(Part::Vitals))
}

/// `squad`: the squad list instead of the vitals.
#[tauri::command(async)]
pub fn vitals_set_scale(app: AppHandle, squad: bool, scale: f64) -> Size {
    set_scale(&app, if squad { Part::Squad } else { Part::Vitals }, scale)
}

/// A corner of the unlocked window was grabbed with the mouse.
#[tauri::command(async)]
pub fn vitals_pull_start(app: AppHandle, window: WebviewWindow, left: bool, top: bool) {
    let Some(part) = Part::of(window.label()).filter(|p| *p != Part::Toasts && !locked()) else { return };
    let (Ok(p), Ok(size), Ok(cursor)) = (window.outer_position(), window.outer_size(), app.cursor_position()) else { return };
    let (width, height) = (size.width as i32, size.height as i32);
    let pull = Pull {
        left,
        top,
        cursor: (cursor.x, cursor.y),
        fixed: (if left { p.x + width } else { p.x }, if top { p.y + height } else { p.y }),
        size: (width.max(1) as f64, height.max(1) as f64),
        scale: scale(part),
    };
    with(|s| s.frame(part).pull = (!s.locked).then_some(pull));
}

/// Sizes the calling window to where the cursor is now: the vitals grow as a
/// whole, the squad list gets more room. Asked of the system: the page's own
/// mouse coordinates change with its zoom. Saved when the corner is let go.
#[tauri::command(async)]
pub fn vitals_pull(app: AppHandle, window: WebviewWindow) -> Size {
    let part = Part::of(window.label()).unwrap_or(Part::Vitals);
    let Some(pull) = with(|s| s.frame(part).pull).flatten() else { return size(&app, part) };
    let (Ok(cursor), Ok(factor)) = (app.cursor_position(), window.scale_factor()) else { return size(&app, part) };
    let cursor = (cursor.x, cursor.y);
    let unit = factor * scale(part);
    let content = with(|s| match part {
        // The notifications have no corners to pull.
        Part::Vitals | Part::Toasts => {
            s.settings.scale = Some(pull.scale(cursor));
            s.frame(part).content
        }
        Part::Squad => {
            let (width, height) = pull.frame(cursor, unit);
            s.settings.squad.width = Some(width);
            s.settings.squad.height = Some(height);
            s.frame(part).content = height;
            height
        }
    })
    .unwrap_or(HEIGHT);
    let scale = scale(part);
    if part == Part::Vitals {
        let _ = window.set_zoom(scale);
    }
    let width = width(part);
    place(&window, part, pull.anchor((width * factor * scale).round() as i32), content);
    Size { scale, width, height: content }
}

/// The corner was let go.
#[tauri::command(async)]
pub fn vitals_pull_end(app: AppHandle, window: WebviewWindow) {
    let Some(part) = Part::of(window.label()) else { return };
    if with(|s| s.frame(part).pull.take()).flatten().is_none() {
        return;
    }
    save_settings();
    moved(&app, part);
    if let Some(content) = with(|s| s.frame(part).content) {
        fit(&window, part, content);
    }
    toasts::follow(&app);
    crate::window::changed(&app);
}

/// Gives the squad list `dx`, `dy` CSS pixels more room, for the keyboard.
#[tauri::command(async)]
pub fn vitals_widen(app: AppHandle, dx: f64, dy: f64) {
    let part = Part::Squad;
    let (Some(w), Some(anchor)) = (part.window(&app).filter(|_| !locked()), anchor(&app, part)) else { return };
    let now = size(&app, part);
    with(|s| {
        s.settings.squad.width = Some(within(now.width + dx, SQUAD_WIDTHS));
        s.settings.squad.height = Some(within(now.height + dy, SQUAD_HEIGHTS));
    });
    let size = size(&app, part);
    place(&w, part, anchor, size.height);
    let _ = app.emit_to(part.label(), "vitals-size", size);
}

/// Hands the keyboard from the calling window to the next one on screen.
#[tauri::command(async)]
pub fn vitals_other(app: AppHandle, window: WebviewWindow) {
    let Some(part) = Part::of(window.label()).filter(|_| !locked()) else { return };
    let others = (1..Part::ALL.len()).map(|i| Part::ALL[(part as usize + i) % Part::ALL.len()]);
    if let Some(w) = others.filter_map(|p| p.window(&app)).find(|w| w.is_visible().unwrap_or(false)) {
        crate::hotkey::take_focus(&w);
        let _ = w.set_focus();
    }
}

/// Moves the calling window by `dx`, `dy` CSS pixels, for the arrow keys.
#[tauri::command]
pub fn vitals_nudge(window: WebviewWindow, dx: f64, dy: f64) {
    if locked() || Part::of(window.label()).is_none() {
        return;
    }
    let (Ok(p), Ok(factor)) = (window.outer_position(), window.scale_factor()) else { return };
    let step = |css: f64| (css.clamp(-500.0, 500.0) * factor).round() as i32;
    let _ = window.set_position(tauri::PhysicalPosition::new(p.x + step(dx), p.y + step(dy)));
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
    fn a_pulled_squad_list_gets_more_room() {
        let pull = |left, top| Pull { left, top, cursor: (500.0, 500.0), fixed: (0, 0), size: (600.0, 800.0), scale: 1.0 };
        assert_eq!(pull(false, false).frame((600.0, 460.0), 2.0), (350.0, 380.0));
        assert_eq!(pull(true, true).frame((600.0, 460.0), 2.0), (250.0, 420.0));
        assert_eq!(pull(false, false).frame((-9000.0, 9000.0), 1.0), (SQUAD_WIDTHS.0, SQUAD_HEIGHTS.1));
    }

    #[test]
    fn the_squad_list_starts_beside_the_vitals() {
        assert_eq!(beside(8, (280, 340), 12, (0, 1920)), 300);
        assert_eq!(beside(1600, (280, 340), 12, (0, 1920)), 1248);
        assert_eq!(beside(100, (280, 340), 12, (0, 600)), 0);
    }

    #[test]
    fn the_squad_list_ends_with_the_screen() {
        let from = |edge, from_top| Anchor { x: 0, edge, from_top }.room((0, 1440));
        assert_eq!((from(1000, false), from(400, true)), (1000, 1040));
        assert_eq!((from(1500, false), from(-20, true)), (1440, 1440));
    }

    #[test]
    fn the_squad_list_shows_with_mates_or_to_be_moved() {
        let old: Settings = serde_json::from_str(r#"{"shown":true,"x":1,"y":2}"#).unwrap();
        let mut s = State { settings: old, locked: true, game: true, ..Default::default() };
        assert_eq!((s.wants(Part::Vitals), s.wants(Part::Squad)), (true, false));
        s.mates = true;
        assert!(s.wants(Part::Squad));
        s.game = false;
        assert!(!s.wants(Part::Squad));
        (s.mates, s.locked) = (false, false);
        assert!(s.wants(Part::Squad));
        s.settings.hide_squad = true;
        assert_eq!((s.wants(Part::Vitals), s.wants(Part::Squad)), (true, false));
    }

    #[test]
    fn the_notifications_come_and_go_with_the_vitals() {
        let mut s = State { locked: true, game: true, ..Default::default() };
        assert!(!s.wants(Part::Toasts));
        s.settings.shown = true;
        assert!(s.wants(Part::Toasts));
        s.game = false;
        assert!(!s.wants(Part::Toasts));
        s.locked = false;
        assert!(s.wants(Part::Toasts));
    }

    #[test]
    fn keeps_where_the_notifications_were_moved() {
        let old: Settings = serde_json::from_str(r#"{"shown":true,"x":1,"y":2}"#).unwrap();
        assert_eq!(old.toasts, None);
        let at = Anchor { x: -960, edge: 700, from_top: false };
        let saved = serde_json::to_string(&Settings { toasts: Some(at), ..old }).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&saved).unwrap().toasts, Some(at));
    }

    #[test]
    fn a_rounded_place_is_not_moved() {
        assert!(!elsewhere((790, 10), (790, 10)));
        assert!(!elsewhere((790, 10), (791, 9)));
        assert!(elsewhere((790, 10), (800, 10)));
        assert!(elsewhere((790, 10), (790, 0)));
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
    fn getting_up_is_noted_but_not_dying_in_a_seat() {
        use pb::ActorLocomotionState as L;
        let now = Utc::now();
        let mut s = State::default();
        s.sit(L::OnFoot as i32, now);
        assert_eq!(s.left_seat, None);
        s.sit(L::Seated as i32, now);
        s.sit(L::Unspecified as i32, now);
        assert_eq!(s.left_seat, None);
        s.sit(L::Eva as i32, now);
        s.sit(L::OnFoot as i32, now + chrono::Duration::seconds(3));
        assert_eq!(s.left_seat, Some(now));
        s.sit(L::Seated as i32, now);
        assert_eq!(s.left_seat, None);
        s.vitals.condition = Condition::Dead;
        s.sit(L::Seated as i32, now);
        s.vitals.condition = Condition::Ok;
        s.sit(L::OnFoot as i32, now);
        assert_eq!(s.left_seat, None);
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
