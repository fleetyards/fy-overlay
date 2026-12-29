//! Beacons: calls for help to the squad and to fleets the player picks, with an
//! optional reward, and answering those of others.
//!
//! Everything goes through the REST API. `BeaconsChannel` only says that
//! something changed, and the overlay then loads the beacons again. It listens
//! while the game runs; otherwise the page asks when it is open.
//!
//! Where the player is only goes out in a beacon they send, and only if they
//! leave that switched on.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

use crate::markers::{self, Spot};
use crate::squad::{self, Frame, Place, BACKOFF, SILENCE};
use crate::{auth, notify, sync, vitals, window};

const SCOPE: &str = "game:beacons";
const KINDS: [&str; 7] = ["medical", "combat", "refuel", "transport", "cargo", "mining", "other"];
/// So long a new beacon stands on the HUD, and the beacon key answers it.
const ALERT_SECS: i64 = 30;
/// Several changes at once are one look: a beacon to three fleets says so three times.
const TICK: Duration = Duration::from_millis(400);
/// How old the player's position may be to go out with a beacon.
const FIX_MINUTES: i64 = 30;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct User {
    id: String,
    username: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Fleet {
    id: String,
    name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Beacon {
    id: String,
    /// One of [`KINDS`], or one a newer Fleetyards knows.
    kind: String,
    note: String,
    /// In aUEC, paid between the players in game.
    reward: Option<i64>,
    user: User,
    squad: bool,
    fleets: Vec<Fleet>,
    place: Option<Place>,
    /// Only for the caller and whoever is on the way.
    position: Option<Spot>,
    shard: Option<String>,
    helpers_wanted: u32,
    helpers: Vec<User>,
    helping: bool,
    /// The caller sent the player away.
    declined: bool,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

/// What `GET /v1/beacons` answers.
#[derive(Deserialize)]
struct Board {
    own: Option<Beacon>,
    beacons: Vec<Beacon>,
    fleets: Vec<Fleet>,
}

/// Something the HUD says for a moment.
#[derive(Serialize, Clone, Debug, PartialEq)]
struct Notice {
    text: String,
    at: DateTime<Utc>,
}

/// A new beacon the player could answer.
#[derive(Serialize, Clone, Debug, PartialEq)]
struct Alert {
    id: String,
    at: DateTime<Utc>,
}

/// The beacon the player answered, and the marker that leads there.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Helping {
    beacon: String,
    marker: String,
}

/// Kept in `beacons.json`.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Settings {
    /// Kinds the player doesn't want to hear about.
    muted: Vec<String>,
    /// Survives a restart, so the marker goes when the beacon does.
    helping: Option<Helping>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "unlinked", "no-scope" (connect the account again), "unavailable" (this
    /// Fleetyards has no beacons yet) or "ready".
    access: &'static str,
    /// Hears of new beacons at once: only while the game runs.
    live: bool,
    problem: Option<String>,
    own: Option<Beacon>,
    beacons: Vec<Beacon>,
    fleets: Vec<Fleet>,
    muted: Vec<String>,
    alert: Option<Alert>,
    notice: Option<Notice>,
    #[serde(skip)]
    helping: Option<Helping>,
    /// Beacons already told about; `None` until the first look, which isn't news.
    #[serde(skip)]
    known: Option<HashSet<String>>,
}

/// What a look at the board turned up.
#[derive(Debug, PartialEq)]
enum News {
    Called(Beacon),
    Said(String),
    /// The marker of a beacon the player helped with has done its job.
    Drop(String),
}

/// "Alex", "Alex and Bo", "Alex, Bo and Cy".
fn names(users: &[&User]) -> String {
    match users {
        [] => String::new(),
        [one] => one.username.clone(),
        [first @ .., last] => format!("{} and {}", first.iter().map(|u| u.username.as_str()).collect::<Vec<_>>().join(", "), last.username),
    }
}

impl Status {
    fn new(settings: Settings) -> Self {
        Status {
            access: "unlinked",
            live: false,
            problem: None,
            own: None,
            beacons: Vec::new(),
            fleets: Vec::new(),
            muted: settings.muted,
            alert: None,
            notice: None,
            helping: settings.helping,
            known: None,
        }
    }

    /// Takes over the board and says what is new on it.
    fn take(&mut self, board: Board, now: DateTime<Utc>) -> Vec<News> {
        let mut news = Vec::new();
        let first = self.known.is_none();
        let known = self.known.get_or_insert_default();
        for b in &board.beacons {
            let new = known.insert(b.id.clone());
            let open = !b.helping && !b.declined && (b.helpers.len() as u32) < b.helpers_wanted;
            if new && !first && open && !self.muted.contains(&b.kind) {
                news.push(News::Called(b.clone()));
            }
        }
        known.retain(|id| board.beacons.iter().any(|b| b.id == *id));

        if let (Some(new), Some(old)) = (&board.own, self.own.as_ref().filter(|o| board.own.as_ref().is_some_and(|n| n.id == o.id))) {
            let came: Vec<_> = new.helpers.iter().filter(|h| !old.helpers.contains(h)).collect();
            let left: Vec<_> = old.helpers.iter().filter(|h| !new.helpers.contains(h)).collect();
            if !came.is_empty() {
                news.push(News::Said(format!("{} {} on the way to you", names(&came), if came.len() == 1 { "is" } else { "are" })));
            }
            if !left.is_empty() {
                news.push(News::Said(format!("{} can't come after all", names(&left))));
            }
        }

        // Every beacon the player was on the way to and isn't any more, without having said so.
        for old in self.beacons.iter().filter(|b| b.helping) {
            match board.beacons.iter().find(|b| b.id == old.id) {
                Some(b) if b.helping => {}
                Some(b) if b.declined => news.push(News::Said(format!("{} doesn't need you any more", b.user.username))),
                Some(_) => {}
                None => news.push(News::Said(format!("{}'s beacon is over", old.user.username))),
            }
        }
        if let Some(h) = self.helping.take_if(|h| !board.beacons.iter().any(|b| b.id == h.beacon && b.helping)) {
            news.push(News::Drop(h.marker));
        }

        (self.own, self.beacons, self.fleets) = (board.own, board.beacons, board.fleets);
        for n in &news {
            match n {
                News::Called(b) => self.alert = Some(Alert { id: b.id.clone(), at: now }),
                News::Said(text) => self.notice = Some(Notice { text: text.clone(), at: now }),
                News::Drop(_) => {}
            }
        }
        news
    }

    fn clear(&mut self) {
        (self.own, self.alert, self.notice, self.known) = (None, None, None, None);
        self.beacons.clear();
        self.fleets.clear();
    }

    /// The beacon the key answers right now.
    fn answerable(&self, now: DateTime<Utc>) -> Option<String> {
        let alert = self.alert.as_ref().filter(|a| (now - a.at).num_seconds() < ALERT_SECS)?;
        self.beacons.iter().find(|b| b.id == alert.id && !b.helping && !b.declined && b.expires_at > now).map(|b| b.id.clone())
    }
}

struct Shared {
    app: AppHandle,
    status: Mutex<Status>,
    /// The account, the game or the squad changed.
    wake: Notify,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut Status) -> R) -> Option<R> {
    let mut status = SHARED.get()?.status.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(&mut status))
}

fn emit() {
    if let (Some(s), Some(status)) = (SHARED.get(), with(|s| s.clone())) {
        let _ = s.app.emit("beacons", status);
    }
}

fn save(app: &AppHandle) {
    let settings = with(|s| Settings { muted: s.muted.clone(), helping: s.helping.clone() });
    if let (Some(path), Some(settings)) = (sync::file(app, true, "beacons.json"), settings) {
        if let Err(e) = std::fs::write(path, serde_json::to_vec_pretty(&settings).unwrap_or_default()) {
            eprintln!("[beacons] settings: {e}");
        }
    }
}

// ---- The API ----------------------------------------------------------------

#[derive(Debug)]
enum Problem {
    Unlinked,
    NoScope,
    NotFound,
    Other(String),
}

impl Problem {
    fn text(self) -> String {
        match self {
            Problem::Unlinked => "Connect your Fleetyards account first.".into(),
            Problem::NoScope => "Your Fleetyards login doesn't include beacons yet.".into(),
            Problem::NotFound => "This beacon is over.".into(),
            Problem::Other(m) => m,
        }
    }
}

async fn token(app: &AppHandle, fresh: bool) -> Result<String, Problem> {
    match sync::token(app, fresh).await {
        Ok(t) if t.scopes.iter().any(|s| s == SCOPE) => Ok(t.access),
        Ok(_) => Err(Problem::NoScope),
        Err(sync::TokenError::Unlinked) => Err(Problem::Unlinked),
        Err(sync::TokenError::Other(m)) => Err(Problem::Other(m)),
    }
}

/// Notes what an error says about access.
fn note(p: &Problem) {
    with(|s| match p {
        Problem::Unlinked => {
            s.access = "unlinked";
            s.clear();
        }
        Problem::NoScope => {
            s.access = if auth::scopes().split(' ').any(|x| x == SCOPE) { "no-scope" } else { "unavailable" };
            s.clear();
        }
        _ => {}
    });
}

/// What Fleetyards says is wrong: the errors on the fields say more than the message.
fn refusal(body: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let errors: Vec<_> = json["errors"].as_array().into_iter().flatten().flat_map(|e| e["messages"].as_array().into_iter().flatten()).collect();
    let texts: Vec<_> = errors.iter().filter_map(|m| m["message"].as_str()).collect();
    if texts.is_empty() { json["message"].as_str().map(str::to_string) } else { Some(texts.join(". ")) }
}

/// One call; repeated once with a fresh token after a 401.
async fn call(app: &AppHandle, method: reqwest::Method, path: &str, body: Option<serde_json::Value>) -> Result<String, Problem> {
    let mut fresh = false;
    loop {
        let token = token(app, fresh).await.inspect_err(note)?;
        let mut req = reqwest::Client::new()
            .request(method.clone(), format!("{}/beacons{path}", auth::api_base()))
            .header("User-Agent", auth::user_agent())
            .bearer_auth(token)
            .timeout(Duration::from_secs(15));
        if let Some(body) = &body {
            req = req.json(body);
        }
        let res = req.send().await.map_err(|e| Problem::Other(format!("Fleetyards is not reachable: {e}")))?;
        let status = res.status().as_u16();
        let text = res.text().await.unwrap_or_default();
        return match status {
            200..=299 => Ok(text),
            401 if !fresh => {
                fresh = true;
                continue;
            }
            403 => {
                note(&Problem::NoScope);
                Err(Problem::NoScope)
            }
            404 => Err(Problem::NotFound),
            429 => Err(Problem::Other("Too many beacons. Please wait a while and try again.".into())),
            _ => Err(Problem::Other(refusal(&text).unwrap_or_else(|| format!("Fleetyards: HTTP {status}")))),
        };
    }
}

fn read<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, Problem> {
    serde_json::from_str(text).map_err(|e| Problem::Other(format!("unexpected answer from Fleetyards: {e}")))
}

/// Loads the board, and tells the player what is new on it.
async fn refresh(app: &AppHandle) -> Result<(), Problem> {
    // Two looks at once could take over the older answer last.
    static LOOKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _looking = LOOKING.lock().await;
    let result = match call(app, reqwest::Method::GET, "", None).await {
        Ok(text) => read::<Board>(&text),
        // The endpoint itself is missing.
        Err(Problem::NotFound) => {
            with(|s| {
                s.access = "unavailable";
                s.clear();
            });
            emit();
            return Err(Problem::NotFound);
        }
        Err(e) => Err(e),
    };
    let result = match result {
        Ok(board) => {
            let news = with(|s| {
                (s.access, s.problem) = ("ready", None);
                s.take(board, Utc::now())
            })
            .unwrap_or_default();
            tell(app, news);
            Ok(())
        }
        Err(e) => {
            if let Problem::Other(m) = &e {
                with(|s| s.problem = Some(m.clone()));
            }
            Err(e)
        }
    };
    emit();
    result
}

// ---- Telling the player -----------------------------------------------------

fn title(kind: &str) -> &'static str {
    match kind {
        "medical" => "needs medical help",
        "combat" => "needs backup",
        "refuel" => "needs fuel",
        "transport" => "needs a lift",
        "cargo" => "needs a hauler",
        "mining" => "needs a miner",
        _ => "needs help",
    }
}

/// 50000 → "50,000 aUEC".
fn money(amount: i64) -> String {
    let digits = amount.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out} aUEC")
}

fn details(b: &Beacon) -> String {
    let place = b.place.as_ref().and_then(|p| p.display_name.clone());
    let parts = [place, b.reward.map(money), Some(b.note.clone()).filter(|n| !n.is_empty())];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn tell(app: &AppHandle, news: Vec<News>) {
    // The HUD says it over the game; without it, a notification does.
    let hud = vitals::shown() && vitals::current().is_some();
    let mut dropped = false;
    for n in news {
        let shown = match n {
            News::Called(b) if !hud => {
                let button = format!("answer:{}", b.id);
                notify::show(app, &format!("{} {}", b.user.username, title(&b.kind)), &details(&b), &[(&button, "I'm on my way"), ("open", "Open")], chosen)
            }
            News::Said(text) if !hud => notify::show(app, "Beacon", &text, &[("open", "Open")], chosen),
            News::Drop(marker) => {
                dropped = true;
                markers::finish_guide(app, &marker);
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(e) = shown {
            eprintln!("[beacons] notification: {e}");
        }
    }
    if dropped {
        save(app);
    }
}

/// Answers a click on a notification.
fn chosen(app: &AppHandle, action: Option<&str>) {
    match action.and_then(|a| a.strip_prefix("answer:")) {
        Some(id) => answer(app, id.to_string()),
        None => window::open(app, Some("beacons")),
    }
}

/// Answers a beacon without a window to show a problem in.
fn answer(app: &AppHandle, id: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(problem) = respond(&app, &id).await {
            with(|s| s.notice = Some(Notice { text: problem.clone(), at: Utc::now() }));
            emit();
            if !(vitals::shown() && vitals::current().is_some()) {
                let _ = notify::show(&app, "Beacon", &problem, &[("open", "Open")], chosen);
            }
        }
    });
}

/// The beacon key: answers the beacon on the HUD, or opens the page.
pub fn hotkey(app: &AppHandle) {
    match with(|s| s.answerable(Utc::now())).flatten() {
        Some(id) => answer(app, id),
        None => window::open(app, Some("beacons")),
    }
}

/// Tells Fleetyards the player is coming, and lets the HUD guide them there.
async fn respond(app: &AppHandle, id: &str) -> Result<(), String> {
    if !safe(id) {
        return Err(Problem::NotFound.text());
    }
    let answer = call(app, reqwest::Method::POST, &format!("/{id}/response"), None).await;
    if let Err(Problem::NotFound | Problem::Other(_)) = &answer {
        // Full or over by now: show that.
        let _ = refresh(app).await;
    }
    let beacon: Beacon = answer.and_then(|t| read(&t)).map_err(Problem::text)?;
    if let Some(spot) = beacon.position.clone() {
        let near = beacon.place.as_ref().and_then(|p| p.display_name.clone());
        match markers::guide_to(app, &format!("{}'s beacon", beacon.user.username), &beacon.note, near, spot) {
            Ok(marker) => {
                let old = with(|s| s.helping.replace(Helping { beacon: beacon.id.clone(), marker })).flatten();
                if let Some(old) = old {
                    markers::finish_guide(app, &old.marker);
                }
                save(app);
            }
            Err(e) => eprintln!("[beacons] no way there: {e}"),
        }
    }
    let _ = refresh(app).await;
    Ok(())
}

/// Ids go into URLs.
fn safe(id: &str) -> bool {
    uuid::Uuid::try_parse(id).is_ok()
}

// ---- Listening --------------------------------------------------------------

enum End {
    Changed,
    Unauthorized,
    Lost(String),
}

fn lost(e: impl std::fmt::Display) -> End {
    eprintln!("[beacons] live channel: {e}");
    End::Lost("The live connection was lost. Trying again…".into())
}

/// Follows the channel until it ends. `live` is set once the subscription stood.
async fn follow(app: &AppHandle, fresh: bool, live: &mut bool) -> End {
    let token = match token(app, fresh).await.inspect_err(note) {
        Ok(t) => t,
        Err(Problem::Other(m)) => return End::Lost(m),
        Err(_) => return End::Changed,
    };
    let mut req = match squad::handshake(&token) {
        Ok(r) => r,
        Err(e) => return lost(e),
    };
    // Hearing of beacons is not a reason to show the player as online.
    req.headers_mut().insert("x-fleetyards-presence", tokio_tungstenite::tungstenite::http::HeaderValue::from_static("off"));
    let mut ws = match tokio::time::timeout(Duration::from_secs(15), tokio_tungstenite::connect_async(req)).await {
        Ok(Ok((ws, _))) => ws,
        Ok(Err(WsError::Http(r))) if r.status().as_u16() == 401 => return End::Unauthorized,
        Ok(Err(e)) => return lost(e),
        Err(_) => return lost("no answer"),
    };
    let id = serde_json::json!({ "channel": "BeaconsChannel" }).to_string();
    let mut deadline = Instant::now() + SILENCE;
    let mut dirty = false;
    let mut tick = tokio::time::interval(TICK);
    let wake = &SHARED.get().expect("started").wake;
    loop {
        let msg = tokio::select! {
            m = tokio::time::timeout_at(deadline, ws.next()) => match m {
                Err(_) => return lost("went silent"),
                Ok(None) => return lost("closed"),
                Ok(Some(Err(e))) => return lost(e),
                Ok(Some(Ok(m))) => m,
            },
            _ = wake.notified() => {
                if vitals::game() && sync::linked(app).await {
                    dirty = true;
                    continue;
                }
                let _ = ws.close(None).await;
                return End::Changed;
            }
            _ = tick.tick() => {
                // Nobody says when a beacon runs out.
                let now = Utc::now();
                let over = with(|s| s.own.iter().chain(&s.beacons).any(|b| b.expires_at <= now)).unwrap_or(false);
                if *live && (std::mem::take(&mut dirty) || over) {
                    match refresh(app).await {
                        Err(Problem::Unlinked | Problem::NoScope | Problem::NotFound) => return End::Changed,
                        // Not again at every tick.
                        Err(Problem::Other(m)) => return End::Lost(m),
                        Ok(()) => {}
                    }
                    // By this computer's clock it may be over a little before it is.
                    if over {
                        with(|s| {
                            s.own.take_if(|b| b.expires_at <= now);
                            s.beacons.retain(|b| b.expires_at > now);
                        });
                        emit();
                    }
                }
                continue;
            }
        };
        deadline = Instant::now() + SILENCE;
        let Message::Text(text) = msg else { continue };
        let Ok(frame) = serde_json::from_str::<Frame>(&text) else { continue };
        match (frame.kind.as_deref(), frame.message) {
            (Some("welcome"), _) => {
                let sub = serde_json::json!({ "command": "subscribe", "identifier": id }).to_string();
                if let Err(e) = ws.send(Message::text(sub)).await {
                    return lost(e);
                }
            }
            (Some("confirm_subscription"), _) => {
                // Whatever happened between the last look and now.
                (*live, dirty) = (true, true);
                with(|s| s.live = true);
            }
            (Some("reject_subscription"), _) => return lost("subscription rejected"),
            (Some("disconnect"), _) => {
                return match frame.reason.as_deref() {
                    Some("unauthorized") => End::Unauthorized,
                    r => lost(format!("closed by Fleetyards ({})", r.unwrap_or("no reason"))),
                }
            }
            (None, Some(_)) => dirty = true,
            _ => {}
        }
    }
}

async fn run(app: AppHandle) {
    let wake = &SHARED.get().expect("started").wake;
    let mut tries = 0usize;
    let mut fresh = false;
    let backoff = |tries: usize| Some(BACKOFF[tries.min(BACKOFF.len() - 1)]);
    loop {
        let wait = match refresh(&app).await {
            Ok(()) if vitals::game() => {
                let mut live = false;
                let end = follow(&app, fresh, &mut live).await;
                if live {
                    tries = 0;
                }
                fresh = matches!(end, End::Unauthorized);
                with(|s| {
                    s.live = false;
                    if let End::Lost(m) = &end {
                        s.problem = Some(m.clone());
                    }
                });
                emit();
                if matches!(end, End::Changed) {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    continue;
                }
                tries += 1;
                backoff(tries - 1)
            }
            Ok(()) => {
                tries = 0;
                None
            }
            Err(Problem::NotFound) => Some(30 * 60),
            Err(Problem::Other(_)) => {
                tries += 1;
                backoff(tries - 1)
            }
            Err(_) => None,
        };
        match wait {
            Some(s) => {
                let _ = tokio::time::timeout(Duration::from_secs(s), wake.notified()).await;
            }
            None => wake.notified().await,
        }
    }
}

/// The account, the game or the squad changed.
pub fn wake() {
    if let Some(s) = SHARED.get() {
        s.wake.notify_one();
    }
}

pub fn start(app: &AppHandle) {
    let settings: Settings = sync::load(sync::file(app, true, "beacons.json"));
    let _ = SHARED.set(Shared { app: app.clone(), status: Mutex::new(Status::new(settings)), wake: Notify::new() });
    tauri::async_runtime::spawn(run(app.clone()));
}

// ---- Commands ---------------------------------------------------------------

type Cmd = Result<Status, String>;

fn snapshot() -> Cmd {
    with(|s| s.clone()).ok_or_else(|| "The overlay is still starting.".to_string())
}

/// Loads the beacons again after a change, whatever came of it.
async fn after(app: &AppHandle, result: Result<String, Problem>) -> Cmd {
    let _ = refresh(app).await;
    result.map_err(Problem::text)?;
    snapshot()
}

#[tauri::command]
pub fn beacons_status() -> Cmd {
    snapshot()
}

/// The open page asks now and then while nothing else tells it.
#[tauri::command]
pub async fn beacons_refresh(app: AppHandle) -> Cmd {
    let _ = refresh(&app).await;
    snapshot()
}

/// What a beacon would say about where the player is.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Here {
    place: Option<String>,
    shard: Option<String>,
    /// When the player was last located to the metre, if that is recent enough to send.
    fix_at: Option<DateTime<Utc>>,
}

fn recent_fix(now: DateTime<Utc>) -> Option<Spot> {
    markers::last_fix().filter(|f| now - f.at < chrono::Duration::minutes(FIX_MINUTES))
}

#[tauri::command]
pub fn beacons_here() -> Here {
    let own = vitals::current();
    Here {
        place: own.as_ref().and_then(|o| o.place.as_ref()).map(|p| p.display_name.clone()).filter(|n| !n.is_empty()),
        shard: own.and_then(|o| o.shard),
        fix_at: recent_fix(Utc::now()).map(|f| f.at),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Call {
    kind: String,
    note: String,
    reward: Option<i64>,
    helpers_wanted: u32,
    squad: bool,
    fleet_ids: Vec<String>,
    /// Say which place the player is at ...
    place: bool,
    /// ... and where exactly, for whoever is on the way.
    exact: bool,
}

/// What goes to Fleetyards. Anything added here leaves the computer.
fn body(call: Call, own: Option<vitals::Own>, fix: Option<Spot>) -> serde_json::Value {
    let shard = own.as_ref().and_then(|o| o.shard.clone());
    let place = own.filter(|_| call.place).and_then(|o| o.place.map(|p| Place::with_path(p, o.path)));
    serde_json::json!({
        "kind": call.kind,
        "note": call.note.trim(),
        "reward": call.reward.filter(|r| *r > 0),
        "helpersWanted": call.helpers_wanted,
        "squad": call.squad,
        "fleetIds": call.fleet_ids,
        "place": place,
        "position": fix.filter(|_| call.place && call.exact),
        "shard": shard,
    })
}

#[tauri::command]
pub async fn beacons_send(app: AppHandle, call: Call) -> Cmd {
    if !KINDS.contains(&call.kind.as_str()) {
        return Err("Choose what you need help with.".into());
    }
    let body = body(call, vitals::current(), recent_fix(Utc::now()));
    let result = self::call(&app, reqwest::Method::POST, "", Some(body)).await;
    after(&app, result).await
}

#[tauri::command]
pub async fn beacons_close(app: AppHandle, id: String, done: bool) -> Cmd {
    if !safe(&id) {
        return snapshot();
    }
    let outcome = serde_json::json!({ "outcome": if done { "done" } else { "cancelled" } });
    let result = match call(&app, reqwest::Method::PUT, &format!("/{id}/close"), Some(outcome)).await {
        // Over already is what was asked for.
        Err(Problem::NotFound) => Ok(String::new()),
        r => r,
    };
    after(&app, result).await
}

#[tauri::command]
pub async fn beacons_respond(app: AppHandle, id: String) -> Cmd {
    respond(&app, &id).await?;
    snapshot()
}

#[tauri::command]
pub async fn beacons_withdraw(app: AppHandle, id: String) -> Cmd {
    if !safe(&id) {
        return snapshot();
    }
    let result = call(&app, reqwest::Method::DELETE, &format!("/{id}/response"), None).await;
    after(&app, result).await
}

/// Sends a helper away from the player's own beacon.
#[tauri::command]
pub async fn beacons_decline(app: AppHandle, id: String, user: String) -> Cmd {
    if !safe(&id) || !safe(&user) {
        return snapshot();
    }
    let result = call(&app, reqwest::Method::DELETE, &format!("/{id}/helpers/{user}"), None).await;
    after(&app, result).await
}

/// Which kinds the player hears about.
#[tauri::command]
pub fn beacons_mute(app: AppHandle, kind: String, on: bool) -> Cmd {
    with(|s| {
        s.muted.retain(|k| *k != kind && KINDS.contains(&k.as_str()));
        if on && KINDS.contains(&kind.as_str()) {
            s.muted.push(kind);
        }
    });
    save(&app);
    emit();
    snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::LocName;

    fn user(name: &str) -> User {
        User { id: name.into(), username: name.into() }
    }

    fn beacon(id: &str, kind: &str) -> Beacon {
        Beacon {
            id: id.into(),
            kind: kind.into(),
            note: String::new(),
            reward: None,
            user: user("Al"),
            squad: true,
            fleets: Vec::new(),
            place: None,
            position: None,
            shard: None,
            helpers_wanted: 1,
            helpers: Vec::new(),
            helping: false,
            declined: false,
            created_at: Utc::now(),
            expires_at: Utc::now() + chrono::Duration::hours(1),
        }
    }

    fn board(own: Option<Beacon>, beacons: Vec<Beacon>) -> Board {
        Board { own, beacons, fleets: Vec::new() }
    }

    fn status() -> Status {
        let mut s = Status::new(Settings { muted: vec!["mining".into()], helping: None });
        assert_eq!(s.take(board(None, vec![beacon("old", "medical")]), Utc::now()), [], "what was there at the start is no news");
        s
    }

    #[test]
    fn reads_what_fleetyards_answers() {
        let json = r#"{"own":null,"fleets":[{"id":"f","name":"Fleet","slug":"fleet"}],"beacons":[{
            "id":"b","kind":"medical","note":"","reward":50000,"user":{"id":"u","username":"Al","avatar":{"name":"a.png"}},
            "squad":false,"fleets":[{"id":"f","name":"Fleet","slug":"fleet"}],
            "place":{"id":"Nyx1","displayName":"Nyx I","hierarchy":[{"id":"NyxSolarSystem","displayName":"Nyx System"},{"id":"Nyx1","displayName":"Nyx I"}]},
            "position":{"system":"nyx","body":"Nyx1","at":"2026-12-29T10:00:00Z","gameTime":32244422057991,"pos":[1.0,2.0,3.0]},
            "shard":null,"helpersWanted":1,"helpers":[],"helping":true,"declined":false,
            "createdAt":"2026-12-29T10:00:00Z","expiresAt":"2026-12-29T11:00:00Z"}]}"#;
        let b: Board = serde_json::from_str(json).unwrap();
        let spot = b.beacons[0].position.as_ref().unwrap();
        assert_eq!((spot.system.as_str(), spot.game_time), ("nyx", Some(32244422057991)));
        assert_eq!(details(&b.beacons[0]), "Nyx I · 50,000 aUEC");
    }

    #[test]
    fn a_new_beacon_is_told_once_and_can_be_answered_for_a_moment() {
        let mut s = status();
        let now = Utc::now();
        let new = beacon("new", "medical");
        assert_eq!(s.take(board(None, vec![new.clone()]), now), [News::Called(new.clone())]);
        assert_eq!(s.take(board(None, vec![new.clone()]), now), []);
        assert_eq!(s.answerable(now).as_deref(), Some("new"));
        assert_eq!(s.answerable(now + chrono::Duration::seconds(ALERT_SECS)), None);
        // Gone meanwhile.
        s.take(board(None, Vec::new()), now);
        assert_eq!(s.answerable(now), None);
    }

    #[test]
    fn muted_full_and_refused_beacons_are_no_news() {
        let full = Beacon { helpers: vec![user("Bo")], ..beacon("a", "medical") };
        let declined = Beacon { declined: true, ..beacon("b", "medical") };
        assert_eq!(status().take(board(None, vec![beacon("c", "mining"), full, declined]), Utc::now()), []);
    }

    #[test]
    fn the_caller_hears_who_comes_and_who_does_not() {
        let mut s = status();
        let own = |helpers: &[&str]| Some(Beacon { helpers: helpers.iter().map(|n| user(n)).collect(), ..beacon("own", "medical") });
        assert_eq!(s.take(board(own(&["Bo"]), Vec::new()), Utc::now()), [], "a beacon seen for the first time");
        assert_eq!(s.take(board(own(&["Bo", "Cy", "Di"]), Vec::new()), Utc::now()), [News::Said("Cy and Di are on the way to you".into())]);
        assert_eq!(s.take(board(own(&["Cy", "Di"]), Vec::new()), Utc::now()), [News::Said("Bo can't come after all".into())]);
        assert_eq!(s.notice.unwrap().text, "Bo can't come after all");
    }

    #[test]
    fn the_marker_goes_with_the_beacon() {
        let helping = Beacon { helping: true, ..beacon("b", "medical") };
        let start = || {
            let mut s = status();
            s.take(board(None, vec![helping.clone()]), Utc::now());
            s.helping = Some(Helping { beacon: "b".into(), marker: "m".into() });
            assert_eq!(s.take(board(None, vec![helping.clone()]), Utc::now()), []);
            s
        };
        assert_eq!(start().take(board(None, Vec::new()), Utc::now()), [News::Said("Al's beacon is over".into()), News::Drop("m".into())]);
        let declined = Beacon { declined: true, ..beacon("b", "medical") };
        assert_eq!(start().take(board(None, vec![declined]), Utc::now()), [News::Said("Al doesn't need you any more".into()), News::Drop("m".into())]);
        // The player stepped back themselves.
        assert_eq!(start().take(board(None, vec![beacon("b", "medical")]), Utc::now()), [News::Drop("m".into())]);
        // After a restart.
        let mut s = Status::new(Settings { muted: Vec::new(), helping: Some(Helping { beacon: "b".into(), marker: "m".into() }) });
        assert_eq!(s.take(board(None, Vec::new()), Utc::now()), [News::Drop("m".into())]);
    }

    #[test]
    fn a_beacon_says_no_more_than_the_player_chose() {
        let name = |n: &str| LocName { id: n.into(), display_name: n.into() };
        let own = || {
            let vitals = vitals::Vitals { live: true, health: Some(vitals::Gauge { current: 5.0, max: 100.0 }), ..Default::default() };
            Some(vitals::Own { vitals, place: Some(name("Daymar")), path: vec![name("Stanton"), name("Daymar")], jump: None, shard: Some("pub_1".into()) })
        };
        let spot = Spot { system: "stanton".into(), body: None, pos: [1.0, 2.0, 3.0], at: Utc::now(), game_time: None };
        let send = |place, exact| {
            let call = Call { kind: "medical".into(), note: " hi ".into(), reward: Some(0), helpers_wanted: 1, squad: true, fleet_ids: vec![], place, exact };
            body(call, own(), Some(spot.clone()))
        };
        let all = send(true, true);
        let mut keys: Vec<_> = all.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["fleetIds", "helpersWanted", "kind", "note", "place", "position", "reward", "shard", "squad"]);
        assert_eq!((all["place"]["displayName"].as_str(), all["position"]["system"].as_str()), (Some("Daymar"), Some("stanton")));
        assert_eq!((all["note"].as_str(), all["reward"].is_null()), (Some("hi"), true));
        assert!(send(true, false)["position"].is_null());
        let none = send(false, true);
        assert!(none["place"].is_null() && none["position"].is_null());
    }

    #[test]
    fn says_why_fleetyards_refused() {
        let fields = r#"{"code":"validation_error.beacons.create","message":"Could not send the beacon","errors":[{"attribute":"base","messages":[{"code":"x","message":"needs a squad"}]}]}"#;
        assert_eq!(refusal(fields).as_deref(), Some("needs a squad"));
        assert_eq!(refusal(r#"{"code":"beacon_full","message":"Enough people."}"#).as_deref(), Some("Enough people."));
        assert_eq!(refusal("<html>"), None);
        assert!(!safe("../squads") && safe("0b0e7f3a-3b0c-4b8e-9d1a-0a4f0e6f0c11"));
        assert_eq!((money(5), money(1_234_567)), ("5 aUEC".into(), "1,234,567 aUEC".into()));
    }
}
