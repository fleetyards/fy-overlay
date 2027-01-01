//! Markers: places the player saves, and the way back to them.
//!
//! The telemetry says what a place is called but not where the player is. Only
//! the chat command `/showlocation` does: the game answers by putting the
//! coordinates on the clipboard. On Windows the overlay types it, for the marker
//! keys and for its buttons (markers/chat.rs); on Linux the player does, while the
//! overlay watches the clipboard for the answer.
//!
//! In between, the way is followed from the ship's instruments (markers/reckon.rs).
//!
//! Each of the player's ships has one marker, which moves. Getting up from the
//! pilot seat (markers/chair.rs) is a reminder to move it, or does so by itself.
//!
//! The clipboard is only read in the moments after either, and only for that
//! answer. Markers are kept in `<config>/markers.json`. They leave this computer in
//! the codes the player copies and passes on, and to the connected Fleetyards
//! account (markers/cloud.rs), which shows single ones to the squad, friends or
//! fleets the player shares them with.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::hotkey::{self, Action};
use crate::telemetry::{pb, TelemetryStatus};
use crate::{notify, sync, vitals, window};

mod bodies;
mod book;
mod chair;
#[cfg(windows)]
mod chat;
pub mod cloud;
mod geo;
pub mod naming;
mod reckon;

use book::{Book, Change, Details, Sharing};
use chair::{Chair, Ship};
pub use geo::Spot;
use geo::Way;
use reckon::Reckoning;

/// A planet or moon.
pub struct Body {
    /// As the telemetry names it.
    pub id: &'static str,
    pub name: &'static str,
    pub system: &'static str,
    pub center: geo::Vec3,
    pub radius: f64,
    /// The length of a day; 0 for one that doesn't turn.
    pub hours: f64,
}

/// How long the player has to type the command themselves.
#[cfg(not(windows))]
const WAIT: Duration = Duration::from_secs(120);
/// How long the game may take to answer a typed command.
#[cfg(windows)]
const ANSWER: Duration = Duration::from_secs(4);
/// How long to try to move the ship's marker while something is in the way. The
/// player walks off meanwhile.
#[cfg(windows)]
const PATIENCE: Duration = Duration::from_secs(6);
#[cfg(windows)]
const CLIPBOARD_BUSY: Duration = Duration::from_millis(500);
/// The ground turns under the player: a late look is a wrong place.
const LOOK_EVERY: Duration = Duration::from_millis(if cfg!(windows) { 10 } else { 50 });
/// How often the HUD hears of a new heading.
const HEADING_EVERY: Duration = Duration::from_millis(200);

/// How often the windows hear of the way while the player flies.
const WAY_EVERY: Duration = Duration::from_millis(500);

/// What the telemetry last said about where the player is.
#[derive(Default, Clone)]
struct Here {
    system: Option<&'static str>,
    place: Option<String>,
    heading: Option<f32>,
    /// The game's clock and when it got there. It moves on once a second.
    clock: Option<(i64, Instant)>,
}

/// Where the player was last located.
#[derive(Clone)]
struct Fix {
    spot: Spot,
    near: Option<String>,
}

/// Why the last try to locate the player failed, and when.
#[derive(Clone)]
struct Problem {
    text: String,
    at: chrono::DateTime<Utc>,
}

/// What the player is told about their ship's marker, or one somebody shares.
#[derive(Serialize, Clone)]
struct Notice {
    /// Of the marker it is about.
    kind: String,
    title: String,
    text: String,
    at: chrono::DateTime<Utc>,
}

#[derive(Default)]
struct Live {
    here: Here,
    chair: Chair,
    notice: Option<Notice>,
    fix: Option<Fix>,
    /// Where the player got to since `fix`.
    reckoning: Option<Reckoning>,
    /// The marker guided to.
    target: Option<(String, Spot)>,
    told_way: Option<(Moving, Instant)>,
    /// "idle", "typing" (the overlay asks the game) or "waiting" (for the player to).
    state: &'static str,
    problem: Option<Problem>,
    told: Option<(i32, Instant)>,
}

/// The way as it changes while the player flies.
#[derive(Serialize, Clone, PartialEq)]
struct Moving {
    id: String,
    way: Way,
    estimated: bool,
}

impl Live {
    /// Where the player is, as far as the overlay can tell, and whether that is an estimate.
    fn position(&self) -> Option<(Spot, bool)> {
        let fix = &self.fix.as_ref()?.spot;
        Some(match self.reckoning.as_ref().filter(|r| r.starts_at(fix)) {
            Some(r) => (r.spot().clone(), r.estimated()),
            None => (fix.clone(), false),
        })
    }

    /// Follows the player; returns the way if the windows are to hear of it.
    fn follow(&mut self, frame: &pb::TelemetryStreamResponse, now: Instant) -> Option<Moving> {
        let fix = &self.fix.as_ref()?.spot;
        if !self.reckoning.as_ref().is_some_and(|r| r.starts_at(fix)) {
            self.reckoning = Some(Reckoning::new(fix));
        }
        self.reckoning.as_mut()?.frame(frame, now);
        if self.told_way.as_ref().is_some_and(|(_, at)| now.duration_since(*at) < WAY_EVERY) {
            return None;
        }
        let (spot, estimated) = self.position()?;
        let (id, target) = self.target.as_ref()?;
        let moving = Moving { id: id.clone(), way: geo::way(&spot, target), estimated };
        let news = self.told_way.as_ref().is_none_or(|(told, _)| *told != moving);
        self.told_way = Some((moving.clone(), now));
        news.then_some(moving)
    }
}

/// Keeps the marker guided to at hand, for every frame.
fn aim(book: &Book) {
    GUIDING.store(book.guiding.is_some(), Ordering::Relaxed);
    with(|l| l.target = book.target().map(|m| (m.id.clone(), m.spot.clone())));
}

struct Shared {
    app: AppHandle,
    live: Mutex<Live>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();
/// Several windows can change the markers; a change reads and writes the whole file.
static FILE: Mutex<()> = Mutex::new(());
/// One marker is guided to: the telemetry only matters to the HUD then.
static GUIDING: AtomicBool = AtomicBool::new(false);
/// Counts the watches of the clipboard; only the newest goes on.
static WATCH: AtomicU64 = AtomicU64::new(0);

fn with<R>(f: impl FnOnce(&mut Live) -> R) -> Option<R> {
    let mut live = SHARED.get()?.live.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(&mut live))
}

pub fn start(app: &AppHandle) {
    let _ = SHARED.set(Shared { app: app.clone(), live: Mutex::new(Live { state: "idle", ..Default::default() }) });
    if let Ok(book) = file(app).and_then(|f| read(&f)) {
        aim(&book);
    }
}

// ---- The file ---------------------------------------------------------------

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    sync::file(app, true, "markers.json").ok_or_else(|| "The settings folder is missing.".into())
}

/// An unreadable file is an error, not an empty list: the next change would overwrite it.
fn read(path: &Path) -> Result<Book, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("Could not read {}: {e}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Book::default()),
        Err(e) => Err(format!("Could not read {}: {e}", path.display())),
    }
}

/// Through a second file, so a crash while writing leaves the old markers.
fn write(path: &Path, book: &Book) -> Result<(), String> {
    let new = path.with_extension("json.new");
    let json = serde_json::to_vec_pretty(book).map_err(|e| e.to_string())?;
    std::fs::write(&new, json)
        .and_then(|()| std::fs::rename(&new, path))
        .map_err(|e| format!("Could not save the markers: {e}"))
}

fn update(app: &AppHandle, f: impl FnOnce(&mut Book) -> Result<(), String>) -> Result<Book, String> {
    let _lock = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let path = file(app)?;
    let before = read(&path)?;
    let mut book = before.clone();
    f(&mut book)?;
    if book != before {
        write(&path, &book)?;
        // Before another change can aim elsewhere.
        aim(&book);
    }
    Ok(book)
}

fn change(app: &AppHandle, f: impl FnOnce(&mut Book) -> Result<(), String>) -> Result<Status, String> {
    let book = update(app, f)?;
    if book.waiting() > 0 {
        cloud::wake();
    }
    let status = Status::new(book);
    let _ = app.emit("markers", &status);
    Ok(status)
}

/// What Fleetyards lacks of a marker of the player's own, and who sees it; an
/// error if it can't be shared.
fn shareable(app: &AppHandle, id: &str) -> Result<(Change, Sharing), String> {
    let _lock = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let book = read(&file(app)?)?;
    match book.markers.iter().find(|m| m.id == id) {
        None => Err("This marker is gone.".into()),
        Some(m) if m.helper => Err("This is where somebody waits for you. Only they can share it.".into()),
        Some(m) => Ok((m.change, m.sharing.clone())),
    }
}

// ---- For the beacons ---------------------------------------------------------

/// Where the player was last located.
pub fn last_fix() -> Option<Spot> {
    with(|l| l.fix.as_ref().map(|f| f.spot.clone())).flatten()
}

/// Saves somebody else's position as a marker and guides to it. Returns its id.
pub fn guide_to(app: &AppHandle, name: &str, note: &str, near: Option<String>, spot: Spot) -> Result<String, String> {
    let mut id = String::new();
    change(app, |book| {
        id = book.receive(name, note, near, spot, Utc::now())?;
        book.guide(Some(id.clone()))
    })?;
    Ok(id)
}

/// The markers of the beacons being answered, from before the overlay noted whose
/// they are. Before the first sync.
pub fn claim(app: &AppHandle, ids: &[String]) {
    let claimed = update(app, |book| {
        book.claim(ids);
        Ok(())
    });
    if let Err(e) = claimed {
        eprintln!("[markers] {e}");
    }
}

/// Removes a marker made by [`guide_to`], once nobody waits there any more.
/// Returns whether the player was being guided to it.
pub fn finish_guide(app: &AppHandle, id: &str) -> Result<bool, String> {
    let mut guided = false;
    let removed = change(app, |book| {
        guided = book.guiding.as_deref() == Some(id);
        book.remove(id);
        Ok(())
    });
    removed.inspect_err(|e| eprintln!("[markers] {e}")).map(|_| guided)
}

/// Guides to a marker unless the player is guided to another one.
pub fn resume_guide(app: &AppHandle, id: &str) {
    let resumed = change(app, |book| if book.guiding.is_none() { book.guide(Some(id.into())) } else { Ok(()) });
    if let Err(e) = resumed {
        eprintln!("[markers] {e}");
    }
}

// ---- What the windows get ---------------------------------------------------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Guide {
    id: String,
    name: String,
    kind: String,
    /// The place it was marked at.
    near: Option<String>,
    /// `None` until the player was located once.
    way: Option<Way>,
    /// Followed from the ship's instruments since then.
    estimated: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    #[serde(flatten)]
    book: Book,
    guide: Option<Guide>,
    /// When and where the player was last located.
    fix: Option<FixLabel>,
    state: &'static str,
    problem: Option<String>,
    /// Old news isn't worth a warning on the HUD.
    problem_at: Option<chrono::DateTime<Utc>>,
    heading: Option<f32>,
    notice: Option<Notice>,
    /// The overlay types the command by itself.
    types: bool,
    /// How it stands with Fleetyards: as `cloud::Link`.
    sync: &'static str,
    sync_problem: Option<String>,
}

#[derive(Serialize, Clone)]
struct FixLabel {
    at: chrono::DateTime<Utc>,
    near: Option<String>,
}

impl Status {
    fn new(book: Book) -> Self {
        let (fix, state, problem, heading, notice) = with(|l| (l.fix.clone(), l.state, l.problem.clone(), l.here.heading, l.notice.clone()))
            .unwrap_or((None, "idle", None, None, None));
        let position = with(|l| l.position()).flatten();
        let guide = book.target().map(|m| Guide {
            id: m.id.clone(),
            name: m.name.clone(),
            kind: m.kind.clone(),
            near: m.near.clone().filter(|n| *n != m.name),
            way: position.as_ref().map(|(spot, _)| geo::way(spot, &m.spot)),
            estimated: position.as_ref().is_some_and(|(_, estimated)| *estimated),
        });
        let fix = fix.map(|f| FixLabel { at: f.spot.at, near: f.near });
        let (problem, problem_at) = problem.map(|p| (p.text, p.at)).unzip();
        let link = cloud::link();
        Status { book, guide, fix, state, problem, problem_at, heading, notice, types: cfg!(windows), sync: link.state, sync_problem: link.problem }
    }
}

fn status(app: &AppHandle) -> Result<Status, String> {
    let _lock = FILE.lock().unwrap_or_else(|e| e.into_inner());
    Ok(Status::new(read(&file(app)?)?))
}

fn emit(app: &AppHandle) {
    if let Ok(status) = status(app) {
        let _ = app.emit("markers", status);
    }
}

fn set_state(app: &AppHandle, state: &'static str, problem: Option<String>) {
    let problem = problem.map(|text| Problem { text, at: Utc::now() });
    with(|l| (l.state, l.problem) = (state, problem));
    emit(app);
}

// ---- The telemetry ----------------------------------------------------------

/// "NyxSolarSystem", "Nyx1" → "nyx".
fn system(hierarchy: &[pb::LocationName]) -> Option<&'static str> {
    let id = hierarchy.first()?.id.to_ascii_lowercase();
    ["stanton", "pyro", "nyx"].into_iter().find(|s| id.starts_with(s))
}

pub fn telemetry(status: &TelemetryStatus) {
    if status.state != "connected" {
        with(|l| {
            l.here = Here::default();
            l.chair.lost();
            if let Some(r) = &mut l.reckoning {
                r.lose();
            }
        });
    }
}

pub fn frame(frame: &pb::TelemetryStreamResponse) {
    if with(|l| l.chair.frame(frame, Instant::now())) == Some(true) {
        if let Some(s) = SHARED.get() {
            let app = s.app.clone();
            std::thread::spawn(move || got_up(&app));
        }
    }
    let heading = with(|l| {
        if let Some(place) = frame.actor.as_ref().and_then(|a| a.state.as_ref()).and_then(|s| s.location.as_ref()) {
            l.here.system = system(&place.hierarchy);
            l.here.place = crate::vitals::place_label(&place.hierarchy);
        }
        if let Some(clock) = frame.game.as_ref().and_then(|g| g.debug.as_ref()).map(|d| d.universe_time_unix_ms).filter(|t| *t > 0) {
            if l.here.clock.is_none_or(|(before, _)| before != clock) {
                l.here.clock = Some((clock, Instant::now()));
            }
        }
        if let Some(flight) = frame.vehicle.as_ref().and_then(|v| v.state.as_ref()).and_then(|s| s.flight.as_ref()) {
            l.here.heading = flight.instruments.as_ref().map(|i| i.heading);
        }
        // On foot the game doesn't say which way the player looks.
        if frame.actor.as_ref().and_then(|a| a.state.as_ref()).is_some_and(|s| s.crew_role == pb::ActorCrewRole::Unspecified as i32) {
            l.here.heading = None;
        }
        let now = l.here.heading.map_or(-1, |h| h.round() as i32);
        let due = GUIDING.load(Ordering::Relaxed) && l.told.is_none_or(|(told, at)| told != now && at.elapsed() >= HEADING_EVERY);
        due.then(|| {
            l.told = Some((now, Instant::now()));
            l.here.heading
        })
    })
    .flatten();
    if let (Some(heading), Some(s)) = (heading, SHARED.get()) {
        let _ = s.app.emit("markers-heading", heading);
    }
    let way = with(|l| l.follow(frame, Instant::now())).flatten();
    if let (Some(way), Some(s)) = (way, SHARED.get()) {
        let _ = s.app.emit("markers-way", way);
    }
}

// ---- The player's ship --------------------------------------------------------

const NO_SHIP: &str = "Sit in the pilot seat of your ship once, so the overlay knows which one to mark.";

fn ship() -> Option<Ship> {
    with(|l| l.chair.ship().cloned()).flatten()
}

/// On the HUD, or in a notification without it. Can wait for the desktop.
fn tell(app: &AppHandle, kind: &str, title: String, text: String) {
    with(|l| l.notice = Some(Notice { kind: kind.into(), title: title.clone(), text: text.clone(), at: Utc::now() }));
    emit(app);
    if vitals::says() {
        return;
    }
    if let Err(e) = notify::show(app, &title, &text, &[("open", "Open")], |app, _| window::open(app, Some("markers"))) {
        eprintln!("[markers] notification: {e}");
    }
}

/// How to mark the ship by hand.
fn reminder(key: &str, marked: bool) -> String {
    let does = if marked { "moves its marker here" } else { "marks where you left it" };
    match key {
        "" => "Set a ship marker key on the Markers page, and one press marks where you left it.".into(),
        _ if cfg!(windows) => format!("{key} {does}."),
        _ => format!("{key}, then /showlocation in the chat, {does}."),
    }
}

/// The player has just left the pilot seat; not on the telemetry's thread.
fn got_up(app: &AppHandle) {
    let Some(ship) = ship() else { return };
    let book = {
        let _lock = FILE.lock().unwrap_or_else(|e| e.into_inner());
        file(app).and_then(|f| read(&f)).unwrap_or_default()
    };
    let marked = book.ship(&ship.class_name).is_some();
    let how = reminder(&hotkey::label_of(Action::Ship), marked);
    #[cfg(windows)]
    if marked && book.auto_ship {
        // Moved, it is told as after the key.
        if let Err(why) = follow(app) {
            tell(app, "ship", format!("{}: marker not updated", ship.name), format!("{why} {how}"));
        }
        return;
    }
    tell(app, "ship", format!("You left your {}", ship.name), how);
}

/// Moves the ship's marker without a key press, unless the player sits down again
/// or dies before it can.
#[cfg(windows)]
fn follow(app: &AppHandle) -> Result<(), String> {
    let end = Instant::now() + PATIENCE;
    loop {
        let (up, idle) = with(|l| (l.chair.up(), l.state == "idle")).unwrap_or_default();
        if !up {
            return Ok(());
        }
        let busy = || "The overlay was busy with another position.".to_string();
        let why = match TYPING.try_lock() {
            Ok(_typing) if idle => match ready() {
                Ok(ready) => return ask(app, ready, Then::Ship).map(|_| ()),
                Err(why) => why,
            },
            _ => busy(),
        };
        if Instant::now() >= end {
            return Err(why);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

// ---- Locating ---------------------------------------------------------------

fn clipboard() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// Tries again while another program, such as a clipboard manager, has the
/// clipboard open.
#[cfg(windows)]
fn patiently<T>(mut f: impl FnMut() -> Result<T, arboard::Error>) -> Result<T, arboard::Error> {
    let end = Instant::now() + CLIPBOARD_BUSY;
    loop {
        match f() {
            Err(arboard::Error::ClipboardOccupied) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            result => return result,
        }
    }
}

/// The text on the clipboard; `None` for anything else. An error if it can't be told.
#[cfg(windows)]
fn copied() -> Result<Option<String>, String> {
    match patiently(|| arboard::Clipboard::new()?.get_text()) {
        Ok(text) => Ok(Some(text)),
        Err(arboard::Error::ClipboardOccupied) => Err("The clipboard is in use. Try again.".into()),
        Err(_) => Ok(None),
    }
}

/// Changes with every copy; cheaper than reading the text, and it doesn't get in
/// the way of the game writing it.
#[cfg(windows)]
fn copies() -> u32 {
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

/// What to do with the position once the game has said it.
#[derive(Clone, PartialEq)]
enum Then {
    /// Save a marker there, unless the HUD guides to one: then only the way is
    /// worked out again.
    Decide,
    Save(Details),
    /// Save a marker there and ask for its name.
    Name,
    Guide,
    /// Move the marker of the player's ship there.
    Ship,
}

/// What a position means, seen at that moment.
fn spot_at(here: &Here, pos: geo::Vec3, seen: Instant, body: Option<&'static Body>) -> Result<Spot, String> {
    let system = body.map(|b| b.system).or(here.system).ok_or("The overlay can't tell which system this is in. Check the game connection.")?;
    Ok(Spot {
        system: system.into(),
        body: body.map(|b| b.id.into()),
        pos,
        at: Utc::now() - seen.elapsed(),
        // It runs six times as fast as ours since the last frame that told it.
        game_time: here.clock.map(|(ms, at)| ms + seen.saturating_duration_since(at).as_millis() as i64 * 6),
    })
}

/// Where the coordinates the player entered are. They can be somebody else's, from
/// another system: there is no telling apart only in open space.
fn entered(here: &Here, text: &str) -> Result<Spot, String> {
    let pos = geo::parse(&format!("coordinates {text}")).ok_or("These are no coordinates. Paste what /showlocation copies, with x:, y: and z:.")?;
    let body = geo::body_at(here.system, pos).or_else(|| geo::body_at(None, pos));
    spot_at(here, pos, Instant::now(), body)
}

fn located(app: &AppHandle, (pos, seen): (geo::Vec3, Instant), then: Then) -> Result<(), String> {
    let here = with(|l| l.here.clone()).unwrap_or_default();
    let body = geo::body_at(here.system, pos);
    let spot = spot_at(&here, pos, seen, body)?;
    let fix = Fix { spot, near: here.place };
    if then == Then::Ship {
        let ship = ship().ok_or(NO_SHIP)?;
        with(|l| (l.fix, l.state, l.problem) = (Some(fix.clone()), "idle", None));
        let mut moved = false;
        change(app, |book| {
            moved = book.mark_ship(&ship, fix.spot, fix.near.clone())?;
            Ok(())
        })?;
        tell(app, "ship", format!("{}: marker {}", ship.name, if moved { "updated" } else { "saved" }), fix.near.unwrap_or_default());
        return Ok(());
    }
    with(|l| (l.fix, l.state, l.problem) = (Some(fix.clone()), "idle", None));
    if then == Then::Name {
        // Saved before the player types, so it is where they pressed the key.
        let mut new = None;
        change(app, |book| {
            book.add(fix.spot, fix.near)?;
            new = book.markers.first().map(|m| (m.id.clone(), m.name.clone()));
            Ok(())
        })?;
        if let Some((id, name)) = new {
            naming::ask(app, id, name);
        }
    } else if let Then::Save(details) = &then {
        change(app, |book| book.add_as(fix.spot, fix.near, details))?;
    } else if then == Then::Decide && !GUIDING.load(Ordering::Relaxed) {
        change(app, |book| book.add(fix.spot, fix.near))?;
    } else {
        let mut found = None;
        change(app, |book| {
            found = arrive(book, &fix.spot);
            Ok(())
        })?;
        if let Some((kind, name)) = found {
            tell(app, &kind, "You're there".into(), name);
        }
    }
    Ok(())
}

/// Ends the guiding once the player is at the marker; returns its kind and name.
/// Not to somebody who sent a beacon: that ends with the beacon.
fn arrive(book: &mut Book, here: &Spot) -> Option<(String, String)> {
    let marker = book.target().filter(|m| !m.helper && matches!(geo::way(here, &m.spot), Way::There { .. }))?;
    let found = (marker.kind.clone(), marker.name.clone());
    book.guiding = None;
    Some(found)
}

/// Takes an earlier answer off the clipboard; returns what is there afterwards.
#[cfg(not(windows))]
fn forget_answer() -> Option<String> {
    if clipboard().is_some_and(|t| geo::parse(&t).is_some()) {
        let _ = arboard::Clipboard::new().and_then(|mut c| c.clear());
    }
    clipboard()
}

/// Puts a text on the clipboard without a trace in the clipboard history or on
/// other devices: it may be a password, and the player's own copy is there already
/// if they want it to be.
#[cfg(windows)]
fn put(text: &str) -> Result<(), arboard::Error> {
    use arboard::SetExtWindows;
    patiently(|| arboard::Clipboard::new()?.set().exclude_from_history().exclude_from_cloud().exclude_from_monitoring().text(text))
}

/// Waits for the game's answer on the clipboard; `None` once another watch took over.
/// What is there already doesn't count if it is `old`.
fn answer(watch: u64, old: bool, wait: Duration) -> Option<Result<(geo::Vec3, Instant), ()>> {
    let end = Instant::now() + wait;
    // Standing still, the game gives the same answer twice: only the count tells.
    #[cfg(windows)]
    let (mut last, before) = (old.then(copies), None::<String>);
    // Without a count, the old answer goes, so that the same one is new.
    #[cfg(not(windows))]
    let before = old.then(forget_answer).flatten();
    while Instant::now() < end {
        if WATCH.load(Ordering::Relaxed) != watch {
            return None;
        }
        let seen = Instant::now();
        #[cfg(windows)]
        let look = last != Some(copies());
        #[cfg(not(windows))]
        let look = true;
        if look {
            #[cfg(windows)]
            let copy = copies();
            let text = clipboard();
            // `None` while another program has the clipboard open, or for a picture.
            #[cfg(windows)]
            if text.is_some() {
                last = Some(copy);
            }
            if let Some(pos) = text.filter(|t| before.as_ref() != Some(t)).and_then(|t| geo::parse(&t)) {
                return Some(Ok((pos, seen)));
            }
        }
        std::thread::sleep(LOOK_EVERY);
    }
    Some(Err(()))
}

/// Whether the position came; not if another watch took over. Returns the problem
/// too, once the windows have it.
fn finish(app: &AppHandle, answer: Option<Result<(geo::Vec3, Instant), ()>>, then: Then, nothing: &str) -> Result<bool, String> {
    let result = match answer {
        None => return Ok(false),
        Some(Ok(pos)) => located(app, pos, then),
        Some(Err(())) => Err(nothing.to_string()),
    };
    result.map(|()| true).inspect_err(|problem| set_state(app, "idle", Some(problem.clone())))
}

/// The player types the command; blocks until they did.
#[cfg(not(windows))]
fn locate(app: &AppHandle, then: Then) -> Result<bool, String> {
    let watch = WATCH.fetch_add(1, Ordering::Relaxed) + 1;
    set_state(app, "waiting", None);
    finish(app, answer(watch, true, WAIT), then, "No position came. Type /showlocation into the game's chat and try again.")
}

/// Asks from one of the overlay's windows: the game comes to the front for it, and
/// the window comes back.
#[cfg(windows)]
fn locate(app: &AppHandle, then: Then) -> Result<bool, String> {
    let _typing = TYPING.try_lock().map_err(|_| "The overlay is asking the game already.")?;
    let asked = hotkey::GameInFront::bring().and_then(|front| Ok((ready()?, front)));
    match asked {
        Ok((ready, _front)) => ask(app, ready, then),
        Err(text) => {
            refuse(app, text.clone());
            Err(text)
        }
    }
}

/// Tells of a problem from before the game was asked; a watch goes on.
#[cfg(windows)]
fn refuse(app: &AppHandle, text: String) {
    with(|l| l.problem = Some(Problem { text, at: Utc::now() }));
    emit(app);
}

/// Held while the overlay asks the game: meanwhile, the clipboard holds the command.
#[cfg(windows)]
static TYPING: Mutex<()> = Mutex::new(());

/// What the key of `action` wants the position for.
fn purpose(action: Action) -> Then {
    match action {
        Action::Ship => Then::Ship,
        Action::Name => Then::Name,
        _ => Then::Decide,
    }
}

/// One of the marker keys; not on the main thread, it takes a second.
#[cfg(windows)]
pub fn hotkey(app: &AppHandle, action: Action) {
    let then = purpose(action);
    let Ok(_typing) = TYPING.try_lock() else { return };
    // First, so that a press for nothing leaves the clipboard alone, and a watch
    // for the player's own command goes on.
    let ready = if then == Then::Ship && ship().is_none() { Err(NO_SHIP.into()) } else { ready() };
    match ready {
        Ok(ready) => {
            let _ = ask(app, ready, then);
        }
        Err(text) => refuse(app, text),
    }
}

/// Whether the game can be asked now, and what the player had copied.
#[cfg(windows)]
fn ready() -> Result<(hotkey::Typing, Option<String>), String> {
    copied().and_then(|before| Ok((chat::ready()?, before)))
}

/// Types the command and takes the answer. Only with [`TYPING`] held.
#[cfg(windows)]
fn ask(app: &AppHandle, (typing, before): (hotkey::Typing, Option<String>), then: Then) -> Result<bool, String> {
    let watch = WATCH.fetch_add(1, Ordering::Relaxed) + 1;
    set_state(app, "typing", None);
    let asked = put(chat::COMMAND).map_err(|_| "The clipboard is in use. Try again.".to_string()).and_then(|()| chat::paste(typing));
    let answer = asked.map(|()| answer(watch, false, ANSWER));
    // The player's own text comes back, unless something else was copied meanwhile.
    match (before, copied().unwrap_or_default()) {
        (Some(text), Some(now)) if now == chat::COMMAND || geo::parse(&now).is_some() => {
            if let Err(e) = put(&text) {
                eprintln!("[markers] the copied text could not be put back: {e}");
            }
        }
        (None, Some(now)) if now == chat::COMMAND => {
            let _ = arboard::Clipboard::new().and_then(|mut c| c.clear());
        }
        _ => {}
    }
    match answer {
        Ok(answer) => finish(app, answer, then, "The game didn't answer. Check that its chat opens with Enter."),
        Err(problem) => {
            set_state(app, "idle", Some(problem.clone()));
            Err(problem)
        }
    }
}

#[cfg(not(windows))]
pub fn hotkey(app: &AppHandle, action: Action) {
    let then = purpose(action);
    if then == Then::Ship && ship().is_none() {
        return set_state(app, "idle", Some(NO_SHIP.into()));
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = locate(&app, then);
    });
}

// ---- Commands ---------------------------------------------------------------

#[tauri::command(async)]
pub fn markers_list(app: AppHandle) -> Result<Status, String> {
    cloud::look();
    status(&app)
}

/// Finds out where the player is: to save a marker with these details, or else for
/// the way. Returns whether the position came; not if the player cancelled.
#[tauri::command]
pub async fn markers_locate(app: AppHandle, details: Option<Details>) -> Result<bool, String> {
    let then = details.map_or(Then::Guide, Then::Save);
    tauri::async_runtime::spawn_blocking(move || locate(&app, then)).await.map_err(|e| e.to_string())?
}

/// Saves a marker at coordinates the player entered, as `/showlocation` gives them.
#[tauri::command(async)]
pub fn markers_create(app: AppHandle, details: Details, coordinates: String) -> Result<Status, String> {
    let here = with(|l| l.here.clone()).unwrap_or_default();
    let spot = entered(&here, &coordinates)?;
    change(&app, |book| book.place(spot, &details, Utc::now()))
}

#[tauri::command(async)]
pub fn markers_stop_waiting(app: AppHandle) {
    WATCH.fetch_add(1, Ordering::Relaxed);
    set_state(&app, "idle", None);
}

#[tauri::command(async)]
pub fn markers_edit(app: AppHandle, id: String, name: String, note: String, kind: String) -> Result<Status, String> {
    change(&app, |book| book.edit(&id, &name, &note, &kind))
}

/// Changes the name alone.
#[tauri::command(async)]
pub fn markers_rename(app: AppHandle, id: String, name: String) -> Result<Status, String> {
    change(&app, |book| book.rename(&id, &name))
}

#[tauri::command(async)]
pub fn markers_remove(app: AppHandle, id: String) -> Result<Status, String> {
    change(&app, |book| {
        book.remove(&id);
        Ok(())
    })
}

/// Chooses who sees a marker.
#[tauri::command]
pub async fn markers_share(app: AppHandle, id: String, to: cloud::Audience) -> Result<Status, String> {
    cloud::share(&app, &id, &to).await?;
    let status = status(&app)?;
    let _ = app.emit("markers", &status);
    Ok(status)
}

/// Saves somebody else's marker as one of the player's own.
#[tauri::command(async)]
pub fn markers_keep(app: AppHandle, id: String) -> Result<Status, String> {
    change(&app, |book| book.keep(&id))
}

/// Guides to a marker; without one, stops.
#[tauri::command(async)]
pub fn markers_guide(app: AppHandle, id: Option<String>) -> Result<Status, String> {
    change(&app, |book| book.guide(id))
}

#[tauri::command(async)]
pub fn markers_code(app: AppHandle, id: String) -> Result<String, String> {
    let _lock = FILE.lock().unwrap_or_else(|e| e.into_inner());
    read(&file(&app)?)?.code(&id)
}

#[tauri::command(async)]
pub fn markers_import(app: AppHandle, code: String) -> Result<Status, String> {
    change(&app, |book| book.import(&code, Utc::now()))
}

/// Whether a ship's marker moves by itself when the player leaves the pilot seat.
#[tauri::command(async)]
pub fn markers_auto_ship(app: AppHandle, on: bool) -> Result<Status, String> {
    change(&app, |book| {
        book.auto_ship = on;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_system_from_the_path() {
        let path = |id: &str| vec![pb::LocationName { id: id.into(), display_name: String::new() }];
        assert_eq!(system(&path("NyxSolarSystem")), Some("nyx"));
        assert_eq!(system(&path("Stanton2b")), Some("stanton"));
        assert_eq!(system(&path("Terra")), None);
        assert_eq!(system(&[]), None);
    }

    #[test]
    fn places_the_entered_coordinates() {
        let daymar = "x:-18930539539.5 y:-2610158765.5 z:295200.0";
        let stanton = Here { system: Some("stanton"), ..Here::default() };
        let pyro = Here { system: Some("pyro"), ..Here::default() };
        for here in [Here::default(), stanton.clone(), pyro] {
            let spot = entered(&here, &format!("Coordinates: {daymar}")).unwrap();
            assert_eq!((spot.system.as_str(), spot.body.as_deref()), ("stanton", Some("Stanton2b")));
        }
        assert!(entered(&stanton, daymar).is_ok());
        let space = "x: 5000000000 y: 0 z: 0";
        assert_eq!(entered(&stanton, space).unwrap().body, None);
        assert!(entered(&Here::default(), space).is_err());
        assert!(entered(&stanton, "Daymar").is_err());
    }

    #[test]
    fn guiding_ends_on_arrival() {
        let spot = |x: f64| Spot { system: "stanton".into(), body: None, pos: [x, 0.0, 0.0], at: Utc::now(), game_time: None };
        let mut book = Book::default();
        book.add(spot(5e9), Some("Wreck".into())).unwrap();
        let id = book.markers[0].id.clone();
        book.guide(Some(id.clone())).unwrap();
        assert_eq!(arrive(&mut book, &spot(5e9 + 1000.0)), None);
        assert_eq!(book.guiding, Some(id.clone()));
        assert_eq!(arrive(&mut book, &spot(5e9 + 10.0)).unwrap().1, "Wreck");
        assert_eq!(book.guiding, None);

        book.markers[0].helper = true;
        book.guide(Some(id.clone())).unwrap();
        assert_eq!(arrive(&mut book, &spot(5e9)), None);
        assert_eq!(book.guiding, Some(id));
    }

    #[test]
    fn the_reminder_names_the_key() {
        assert!(reminder("", false).contains("Set a ship marker key"));
        assert!(reminder("F7", false).starts_with("F7") && reminder("F7", false).ends_with("marks where you left it."));
        assert!(reminder("F7", true).ends_with("moves its marker here."));
    }

    #[test]
    fn a_broken_file_is_not_an_empty_one() {
        let path = std::env::temp_dir().join(format!("fy-overlay-markers-{}.json", std::process::id()));
        assert_eq!(read(&path).unwrap(), Book::default());
        std::fs::write(&path, "{").unwrap();
        assert!(read(&path).is_err());
        write(&path, &Book::default()).unwrap();
        assert_eq!(read(&path).unwrap(), Book::default());
        std::fs::remove_file(path).unwrap();
    }
}
