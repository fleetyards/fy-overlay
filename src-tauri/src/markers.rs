//! Markers: places the player saves, and the way back to them.
//!
//! The telemetry says what a place is called but not where the player is. Only
//! the chat command `/showlocation` does: the game answers by putting the
//! coordinates on the clipboard. On Windows the marker key types it
//! (markers/chat.rs); on Linux, or without the key, the player does, while the
//! overlay watches the clipboard for the answer.
//!
//! The clipboard is only read in the moments after either, and only for that
//! answer. Markers stay in `<config>/markers.json`; they leave this computer in
//! the codes the player copies and passes on.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::sync;
use crate::telemetry::{pb, TelemetryStatus};

mod bodies;
mod book;
#[cfg(windows)]
mod chat;
mod geo;

use book::Book;
pub use geo::Spot;
use geo::Way;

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
const WAIT: Duration = Duration::from_secs(120);
/// How long the game may take to answer a typed command.
#[cfg(windows)]
const ANSWER: Duration = Duration::from_secs(4);
#[cfg(windows)]
const CLIPBOARD_BUSY: Duration = Duration::from_millis(500);
/// The ground turns under the player: a late look is a wrong place.
const LOOK_EVERY: Duration = Duration::from_millis(if cfg!(windows) { 10 } else { 50 });
/// How often the HUD hears of a new heading.
const HEADING_EVERY: Duration = Duration::from_millis(200);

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

#[derive(Default)]
struct Live {
    here: Here,
    fix: Option<Fix>,
    /// "idle", "typing" (the overlay asks the game) or "waiting" (for the player to).
    state: &'static str,
    problem: Option<Problem>,
    told: Option<(i32, Instant)>,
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
        GUIDING.store(book.guiding.is_some(), Ordering::Relaxed);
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

fn change(app: &AppHandle, f: impl FnOnce(&mut Book) -> Result<(), String>) -> Result<Status, String> {
    let book = {
        let _lock = FILE.lock().unwrap_or_else(|e| e.into_inner());
        let path = file(app)?;
        let mut book = read(&path)?;
        f(&mut book)?;
        write(&path, &book)?;
        book
    };
    GUIDING.store(book.guiding.is_some(), Ordering::Relaxed);
    let status = Status::new(book);
    let _ = app.emit("markers", &status);
    Ok(status)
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
    /// The marker key types the command by itself.
    types: bool,
}

#[derive(Serialize, Clone)]
struct FixLabel {
    at: chrono::DateTime<Utc>,
    near: Option<String>,
}

impl Status {
    fn new(book: Book) -> Self {
        let (fix, state, problem, heading) =
            with(|l| (l.fix.clone(), l.state, l.problem.clone(), l.here.heading)).unwrap_or((None, "idle", None, None));
        let guide = book.target().map(|m| Guide {
            id: m.id.clone(),
            name: m.name.clone(),
            kind: m.kind.clone(),
            near: m.near.clone().filter(|n| *n != m.name),
            way: fix.as_ref().map(|f| geo::way(&f.spot, &m.spot)),
        });
        let fix = fix.map(|f| FixLabel { at: f.spot.at, near: f.near });
        let (problem, problem_at) = problem.map(|p| (p.text, p.at)).unzip();
        Status { book, guide, fix, state, problem, problem_at, heading, types: cfg!(windows) }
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
        with(|l| l.here = Here::default());
    }
}

pub fn frame(frame: &pb::TelemetryStreamResponse) {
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
#[derive(Clone, Copy, PartialEq)]
enum Then {
    /// Save a marker there, unless the HUD guides to one: then only the way is
    /// worked out again.
    Decide,
    Save,
    Guide,
}

fn located(app: &AppHandle, (pos, seen): (geo::Vec3, Instant), then: Then) -> Result<(), String> {
    let here = with(|l| l.here.clone()).unwrap_or_default();
    let body = geo::body_at(here.system, pos);
    let system = here.system.or(body.map(|b| b.system)).ok_or("The overlay can't tell which system you're in. Check the game connection.")?;
    let spot = Spot {
        system: system.into(),
        body: body.map(|b| b.id.into()),
        pos,
        at: Utc::now() - seen.elapsed(),
        // It runs six times as fast as ours since the last frame that told it.
        game_time: here.clock.map(|(ms, at)| ms + seen.saturating_duration_since(at).as_millis() as i64 * 6),
    };
    let fix = Fix { spot, near: here.place };
    with(|l| (l.fix, l.state, l.problem) = (Some(fix.clone()), "idle", None));
    if then == Then::Save || (then == Then::Decide && !GUIDING.load(Ordering::Relaxed)) {
        change(app, |book| book.add(fix.spot, fix.near))?;
    } else {
        emit(app);
    }
    Ok(())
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

fn finish(app: &AppHandle, answer: Option<Result<(geo::Vec3, Instant), ()>>, then: Then, nothing: &str) {
    let result = match answer {
        None => return,
        Some(Ok(pos)) => located(app, pos, then),
        Some(Err(())) => Err(nothing.to_string()),
    };
    if let Err(problem) = result {
        set_state(app, "idle", Some(problem));
    }
}

/// The player types the command; blocks until they did.
fn wait_for_player(app: &AppHandle, then: Then) {
    let watch = WATCH.fetch_add(1, Ordering::Relaxed) + 1;
    set_state(app, "waiting", None);
    finish(app, answer(watch, true, WAIT), then, "No position came. Type /showlocation into the game's chat and try again.");
}

/// The marker key; not on the main thread, it takes a second.
#[cfg(windows)]
pub fn hotkey(app: &AppHandle) {
    // Pressed again while the first is at it, the clipboard holds the command.
    static TYPING: Mutex<()> = Mutex::new(());
    let Ok(_typing) = TYPING.try_lock() else { return };
    // First, so that a press for nothing leaves the clipboard alone, and a watch
    // for the player's own command goes on.
    let ready = copied().and_then(|before| Ok((chat::ready()?, before)));
    let (typing, before) = match ready {
        Ok(ready) => ready,
        Err(text) => {
            with(|l| l.problem = Some(Problem { text, at: Utc::now() }));
            return emit(app);
        }
    };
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
        Ok(answer) => finish(app, answer, Then::Decide, "The game didn't answer. Check that its chat opens with Enter."),
        Err(problem) => set_state(app, "idle", Some(problem)),
    }
}

#[cfg(not(windows))]
pub fn hotkey(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || wait_for_player(&app, Then::Decide));
}

// ---- Commands ---------------------------------------------------------------

#[tauri::command(async)]
pub fn markers_list(app: AppHandle) -> Result<Status, String> {
    status(&app)
}

/// Watches for the player's own `/showlocation`: to save a marker, or to find the way.
#[tauri::command]
pub fn markers_wait(app: AppHandle, save: bool) {
    std::thread::spawn(move || wait_for_player(&app, if save { Then::Save } else { Then::Guide }));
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

#[tauri::command(async)]
pub fn markers_remove(app: AppHandle, id: String) -> Result<Status, String> {
    change(&app, |book| {
        book.remove(&id);
        Ok(())
    })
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
