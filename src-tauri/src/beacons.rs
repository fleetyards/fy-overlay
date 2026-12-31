//! Beacons: calls for help to the squad, to friends and to fleets the player
//! picks, with an optional reward, and answering those of others.
//!
//! Everything goes through the REST API. `BeaconsChannel` only says that
//! something changed, and the overlay then loads the beacons again. It listens
//! while the game runs; otherwise the page asks when it is open.
//!
//! Where the player is only goes out in a beacon they send, and only if they
//! leave that switched on.

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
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
/// So long a new beacon stands among the HUD's notifications, and the beacon key answers it.
const ALERT_SECS: i64 = 30;
/// So long the key does nothing for a new one: the press was for what stood there before.
const READ_MS: i64 = 1500;
/// How often to look after a beacon the player is on the way to without the game.
const HELPING_LOOK: u64 = 60;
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
    /// Sent to friends, and the player is one of them or the caller.
    #[serde(default)]
    friends: bool,
    fleets: Vec<Fleet>,
    place: Option<Place>,
    /// Only for the caller and whoever is on the way.
    position: Option<Spot>,
    shard: Option<String>,
    helpers_wanted: u32,
    /// Everybody for the caller, otherwise the player and those they know.
    helpers: Vec<User>,
    helper_count: u32,
    helping: bool,
    /// The caller sent the player away.
    declined: bool,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

impl Beacon {
    fn open(&self, now: DateTime<Utc>) -> bool {
        self.expires_at > now && !self.helping && !self.declined && self.helper_count < self.helpers_wanted
    }
}

/// What the place is called, or the innermost one around it with a name.
fn named(place: &Place) -> Option<String> {
    let around = place.hierarchy.iter().rev().filter_map(|p| p.display_name.clone());
    place.display_name.clone().into_iter().chain(around).find(|n| !n.is_empty())
}

/// What `GET /v1/beacons` answers.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Board {
    own: Option<Beacon>,
    beacons: Vec<Beacon>,
    fleets: Vec<Fleet>,
    #[serde(default)]
    friend_count: u32,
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

/// A beacon the player answered, and the marker that leads there; `None` if it
/// couldn't be made.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Helping {
    beacon: String,
    marker: Option<String>,
}

/// Kept in `beacons.json`.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Settings {
    /// Kinds the player doesn't want to hear about.
    muted: Vec<String>,
    /// Survives a restart, so the markers go when the beacons do.
    helping: Vec<Helping>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "loading" (nothing heard yet), "unlinked", "no-scope" (connect the account again), "unavailable" (this
    /// Fleetyards has no beacons yet) or "ready".
    access: &'static str,
    /// Hears of new beacons at once: only while the game runs.
    live: bool,
    problem: Option<String>,
    own: Option<Beacon>,
    beacons: Vec<Beacon>,
    fleets: Vec<Fleet>,
    friend_count: u32,
    muted: Vec<String>,
    alert: Option<Alert>,
    notice: Option<Notice>,
    /// New ones that get their turn on the HUD after the alert.
    #[serde(skip)]
    waiting: VecDeque<String>,
    #[serde(skip)]
    helping: Vec<Helping>,
    /// Beacons already told about, as long as they take helpers; `None` until the first look, which isn't news.
    #[serde(skip)]
    known: Option<HashSet<String>>,
}

/// What a look at the board turned up.
#[derive(Debug, PartialEq)]
enum News {
    Called(Beacon),
    Said(String),
    /// The marker of a beacon the player helped with has done its job.
    Drop(Option<String>),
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
            access: "loading",
            live: false,
            problem: None,
            own: None,
            beacons: Vec::new(),
            fleets: Vec::new(),
            friend_count: 0,
            muted: settings.muted,
            alert: None,
            notice: None,
            waiting: VecDeque::new(),
            helping: settings.helping,
            known: None,
        }
    }

    /// Takes over the board and says what is new on it.
    fn take(&mut self, mut board: Board, now: DateTime<Utc>) -> Vec<News> {
        // By this computer's clock a beacon may be over a little before it is on
        // Fleetyards, and nobody says so when it is.
        board.own.take_if(|b| b.expires_at <= now);
        board.beacons.retain(|b| b.expires_at > now);
        let mut news = Vec::new();
        let first = self.known.is_none();
        let known = self.known.get_or_insert_default();
        for b in &board.beacons {
            // A helper may drop out of a full one: then it is news again.
            if !b.open(now) && !b.helping && !b.declined {
                known.remove(&b.id);
                continue;
            }
            let new = known.insert(b.id.clone());
            if new && !first && b.open(now) && !self.muted.contains(&b.kind) {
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
        self.helping.retain_mut(|h| {
            let going = board.beacons.iter().any(|b| b.id == h.beacon && b.helping);
            if !going {
                news.push(News::Drop(h.marker.take()));
            }
            going
        });

        (self.own, self.beacons, self.fleets, self.friend_count) = (board.own, board.beacons, board.fleets, board.friend_count);
        let mut said = Vec::new();
        for n in &news {
            match n {
                News::Called(b) => self.waiting.push_back(b.id.clone()),
                News::Said(text) => said.push(text.as_str()),
                News::Drop(_) => {}
            }
        }
        if !said.is_empty() {
            self.notice = Some(Notice { text: said.join(". "), at: now });
        }
        self.advance(now);
        news
    }

    /// Whether the HUD may still ask the player about this beacon.
    fn asks(&self, id: &str, now: DateTime<Utc>) -> bool {
        self.beacons.iter().any(|b| b.id == id && b.open(now) && !self.muted.contains(&b.kind))
    }

    /// Each new beacon has the HUD for itself, one after the other, so that the
    /// key can't answer another one than the player just read. Returns whether
    /// that changed.
    fn advance(&mut self, now: DateTime<Utc>) -> bool {
        if self.asking(now).is_some() {
            return false;
        }
        let had = self.alert.take().is_some();
        while let Some(id) = self.waiting.pop_front() {
            if self.asks(&id, now) {
                self.alert = Some(Alert { id, at: now });
                return true;
            }
        }
        had
    }

    /// Beacons the player is on the way to, with a position and no marker yet.
    fn unmarked(&self) -> Vec<Beacon> {
        let marked = |b: &Beacon| self.helping.iter().any(|h| h.beacon == b.id);
        self.beacons.iter().filter(|b| b.helping && b.position.is_some() && !marked(b)).cloned().collect()
    }

    fn clear(&mut self) {
        (self.own, self.alert, self.notice, self.known) = (None, None, None, None);
        self.beacons.clear();
        self.fleets.clear();
        self.friend_count = 0;
        self.waiting.clear();
    }

    /// The beacon on the HUD.
    fn asking(&self, now: DateTime<Utc>) -> Option<String> {
        let alert = self.alert.as_ref().filter(|a| (now - a.at).num_seconds() < ALERT_SECS)?;
        self.asks(&alert.id, now).then(|| alert.id.clone())
    }

    /// The beacon the key answers: one the player has had the time to read.
    fn answerable(&self, now: DateTime<Utc>) -> Option<String> {
        self.asking(now).filter(|_| self.alert.as_ref().is_some_and(|a| (now - a.at).num_milliseconds() >= READ_MS))
    }

    /// When to look again although nobody says that anything changed, in seconds.
    fn next_look(&self, now: DateTime<Utc>) -> Option<u64> {
        if !self.helping.is_empty() {
            return Some(HELPING_LOOK);
        }
        let first = self.own.iter().chain(&self.beacons).map(|b| b.expires_at).min()?;
        Some((first - now).num_seconds().max(0) as u64 + 1)
    }
}

struct Shared {
    app: AppHandle,
    status: Mutex<Status>,
    /// The login, the game or the squad changed.
    wake: Notify,
}

static SHARED: OnceLock<Shared> = OnceLock::new();
/// Counts logins and logouts: what one account was told isn't for the next.
static LOGIN: AtomicU64 = AtomicU64::new(0);
/// Held while the board is loaded, and while an answer is sent: an older board
/// must not be taken over after a newer one, nor after the answer.
static LOOKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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
    match p {
        Problem::Unlinked => forget(Some("unlinked")),
        Problem::NoScope => forget(Some(if auth::scopes().split(' ').any(|x| x == SCOPE) { "no-scope" } else { "unavailable" })),
        _ => {}
    }
}

/// Without access, nothing says any more when a beacon ends, so somebody else's
/// position doesn't stay here either.
fn forget(access: Option<&'static str>) {
    let Some(app) = SHARED.get().map(|s| &s.app) else { return };
    let helping = with(|s| {
        if let Some(access) = access {
            s.access = access;
        }
        s.clear();
        std::mem::take(&mut s.helping)
    })
    .unwrap_or_default();
    if helping.is_empty() {
        return;
    }
    let kept: Vec<_> = helping.into_iter().filter(|h| h.marker.as_ref().is_some_and(|m| markers::finish_guide(app, m).is_err())).collect();
    with(|s| s.helping.extend(kept));
    save(app);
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
    let _looking = LOOKING.lock().await;
    look(app).await
}

/// As [`refresh`], for whoever already holds [`LOOKING`].
async fn look(app: &AppHandle) -> Result<(), Problem> {
    let login = LOGIN.load(Ordering::Relaxed);
    let result = match call(app, reqwest::Method::GET, "", None).await {
        Ok(text) => read::<Board>(&text),
        Err(e) => Err(e),
    };
    if login != LOGIN.load(Ordering::Relaxed) {
        return Ok(());
    }
    let result = match result {
        Ok(board) => {
            let (news, before) = with(|s| {
                s.problem = None;
                (s.take(board, Utc::now()), std::mem::replace(&mut s.access, "ready"))
            })
            .unwrap_or_default();
            lead(app, &news);
            emit();
            tell(app, news);
            if before != "ready" {
                // The live channel may have given up until something changes.
                wake();
            }
            return Ok(());
        }
        // The endpoint itself is missing.
        Err(Problem::NotFound) => {
            forget(Some("unavailable"));
            Err(Problem::NotFound)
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

/// Keeps one marker for each beacon the player is on the way to.
fn lead(app: &AppHandle, news: &[News]) {
    let dropped: Vec<_> = news.iter().filter_map(|n| if let News::Drop(marker) = n { Some(marker) } else { None }).collect();
    let mut guided = false;
    for marker in dropped.iter().copied().flatten() {
        match markers::finish_guide(app, marker) {
            Ok(was) => guided |= was,
            // The next look tries again: this is where somebody else is.
            Err(_) => {
                with(|s| s.helping.push(Helping { beacon: String::new(), marker: Some(marker.clone()) }));
            }
        }
    }
    let unmarked = with(|s| s.unmarked()).unwrap_or_default();
    for b in &unmarked {
        let Some(spot) = b.position.clone() else { continue };
        let near = b.place.as_ref().and_then(named);
        let made = markers::guide_to(app, &format!("{}'s beacon", b.user.username), &b.note, near, spot);
        with(|s| {
            if let Err(e) = &made {
                s.notice = Some(Notice { text: format!("No marker for {}'s beacon: {e}", b.user.username), at: Utc::now() });
            }
            s.helping.push(Helping { beacon: b.id.clone(), marker: made.ok() });
        });
    }
    if guided {
        // On to the one before, unless the player is guided somewhere else.
        if let Some(marker) = with(|s| s.helping.iter().rev().find_map(|h| h.marker.clone())).flatten() {
            markers::resume_guide(app, &marker);
        }
    }
    if !dropped.is_empty() || !unmarked.is_empty() {
        save(app);
    }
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
    let place = b.place.as_ref().and_then(named);
    let parts = [place, b.reward.map(money), Some(b.note.clone()).filter(|n| !n.is_empty())];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn notification(app: &AppHandle, title: String, text: String, answer: Option<String>) {
    let app = app.clone();
    // Waits for the desktop, on Linux for up to ten seconds.
    tauri::async_runtime::spawn_blocking(move || {
        let mut buttons = vec![("open", "Open")];
        if let Some(answer) = &answer {
            buttons.insert(0, (answer, "I'm on my way"));
        }
        if let Err(e) = notify::show(&app, &title, &text, &buttons, chosen) {
            eprintln!("[beacons] notification: {e}");
        }
    });
}

fn tell(app: &AppHandle, news: Vec<News>) {
    if vitals::says() {
        return;
    }
    for n in news {
        match n {
            News::Called(b) => notification(app, format!("{} {}", b.user.username, title(&b.kind)), details(&b), Some(format!("answer:{}", b.id))),
            News::Said(text) => notification(app, "Beacon".into(), text, None),
            News::Drop(_) => {}
        }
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
            if !vitals::says() {
                notification(&app, "Beacon".into(), problem, None);
            }
        }
    });
}

/// The beacon key: answers the beacon on the HUD, or opens the page.
pub fn hotkey(app: &AppHandle) {
    let now = Utc::now();
    let (asking, ready) = with(|s| (s.asking(now), s.answerable(now))).unwrap_or_default();
    match ready {
        Some(id) if vitals::says() => answer(app, id),
        // Not read yet.
        None if asking.is_some() && vitals::says() => {}
        _ => window::open(app, Some("beacons")),
    }
}

/// Tells Fleetyards the player is coming. The board then has the caller's
/// position, and [`lead`] the way there.
async fn respond(app: &AppHandle, id: &str) -> Result<(), String> {
    if !safe(id) {
        return Err(Problem::NotFound.text());
    }
    let _looking = LOOKING.lock().await;
    let answer = call(app, reqwest::Method::POST, &format!("/{id}/response"), None).await;
    if !matches!(answer, Err(Problem::Unlinked | Problem::NoScope)) {
        // Also when it failed: full or over by now, or only the reply got lost.
        let _ = look(app).await;
        if with(|s| s.beacons.iter().any(|b| b.id == id && b.helping)) == Some(true) {
            return Ok(());
        }
    }
    answer.map(|_| ()).map_err(Problem::text)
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
    let login = LOGIN.load(Ordering::Relaxed);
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
    // The markers use the same connection, but it is fine without them: an older
    // Fleetyards or login doesn't have them.
    let markers_id = serde_json::json!({ "channel": "MarkersChannel" }).to_string();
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
                if login == LOGIN.load(Ordering::Relaxed) && vitals::game() && sync::linked(app).await {
                    dirty = true;
                    continue;
                }
                let _ = ws.close(None).await;
                return End::Changed;
            }
            _ = tick.tick() => {
                // Nobody says when a beacon runs out.
                let now = Utc::now();
                let (over, next) = with(|s| (s.own.iter().chain(&s.beacons).any(|b| b.expires_at <= now), s.advance(now))).unwrap_or_default();
                if next {
                    emit();
                }
                if *live && (std::mem::take(&mut dirty) || over) {
                    match refresh(app).await {
                        Err(Problem::Unlinked | Problem::NoScope | Problem::NotFound) => return End::Changed,
                        // Not again at every tick.
                        Err(Problem::Other(m)) => return End::Lost(m),
                        Ok(()) => {}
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
                for id in [&id, &markers_id] {
                    let sub = serde_json::json!({ "command": "subscribe", "identifier": id }).to_string();
                    if let Err(e) = ws.send(Message::text(sub)).await {
                        return lost(e);
                    }
                }
            }
            // Something changed, or may have before the subscription stood.
            (Some("confirm_subscription") | None, _) if frame.identifier.as_ref() == Some(&markers_id) => markers::cloud::wake(),
            (Some("reject_subscription"), _) if frame.identifier.as_ref() == Some(&markers_id) => {}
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
                with(|s| s.next_look(Utc::now())).flatten()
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

/// Another account, the same one with other permissions, or none any more.
pub fn relogin() {
    LOGIN.fetch_add(1, Ordering::Relaxed);
    forget(None);
    emit();
    wake();
}

/// The game or the squad changed.
pub fn wake() {
    if let Some(s) = SHARED.get() {
        s.wake.notify_one();
    }
}

pub fn start(app: &AppHandle) {
    let settings: Settings = sync::load(sync::file(app, true, "beacons.json"));
    markers::claim(app, &settings.helping.iter().filter_map(|h| h.marker.clone()).collect::<Vec<_>>());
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
        place: own.as_ref().and_then(|o| Some(Place::with_path(o.place.clone()?, o.path.clone()))).as_ref().and_then(named),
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
    friends: bool,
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
        "friends": call.friends,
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
    let _looking = LOOKING.lock().await;
    let result = call(&app, reqwest::Method::DELETE, &format!("/{id}/helpers/{user}"), None).await;
    if result.is_ok() {
        // So that the next board doesn't make it look as if they had stepped back.
        with(|s| s.own.iter_mut().for_each(|b| b.helpers.retain(|h| h.id != user)));
    }
    let _ = look(&app).await;
    result.map_err(Problem::text)?;
    snapshot()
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
            friends: false,
            fleets: Vec::new(),
            place: None,
            position: None,
            shard: None,
            helpers_wanted: 1,
            helpers: Vec::new(),
            helper_count: 0,
            helping: false,
            declined: false,
            created_at: Utc::now(),
            expires_at: Utc::now() + chrono::Duration::hours(1),
        }
    }

    fn board(own: Option<Beacon>, beacons: Vec<Beacon>) -> Board {
        Board { own, beacons, fleets: Vec::new(), friend_count: 0 }
    }

    fn status() -> Status {
        let mut s = Status::new(Settings { muted: vec!["mining".into()], helping: Vec::new() });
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
            "shard":null,"helpersWanted":1,"helpers":[],"helperCount":0,"helping":true,"declined":false,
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
        assert_eq!(s.asking(now).as_deref(), Some("new"));
        assert_eq!(s.answerable(now), None, "nobody reads that fast");
        assert_eq!(s.answerable(now + chrono::Duration::seconds(2)).as_deref(), Some("new"));
        assert_eq!(s.answerable(now + chrono::Duration::seconds(ALERT_SECS)), None);
        // Gone meanwhile.
        s.take(board(None, Vec::new()), now);
        assert_eq!(s.asking(now), None);
    }

    #[test]
    fn muted_full_and_refused_beacons_are_no_news() {
        let full = Beacon { helper_count: 1, ..beacon("a", "medical") };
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
            assert_eq!(s.unmarked().len(), 0, "no position, nowhere to lead");
            s.helping = vec![Helping { beacon: "b".into(), marker: Some("m".into()) }];
            assert_eq!(s.take(board(None, vec![helping.clone()]), Utc::now()), []);
            s
        };
        assert_eq!(start().take(board(None, Vec::new()), Utc::now()), [News::Said("Al's beacon is over".into()), News::Drop(Some("m".into()))]);
        let declined = Beacon { declined: true, ..beacon("b", "medical") };
        assert_eq!(start().take(board(None, vec![declined]), Utc::now()), [News::Said("Al doesn't need you any more".into()), News::Drop(Some("m".into()))]);
        // The player stepped back themselves.
        assert_eq!(start().take(board(None, vec![beacon("b", "medical")]), Utc::now()), [News::Drop(Some("m".into()))]);
        // After a restart.
        let mut s = Status::new(Settings { muted: Vec::new(), helping: vec![Helping { beacon: "b".into(), marker: Some("m".into()) }] });
        assert_eq!(s.take(board(None, Vec::new()), Utc::now()), [News::Drop(Some("m".into()))]);
    }

    #[test]
    fn new_beacons_take_turns_on_the_hud() {
        let mut s = status();
        let now = Utc::now();
        let later = |secs| now + chrono::Duration::seconds(secs);
        let (a, b, c) = (beacon("a", "medical"), beacon("b", "medical"), beacon("c", "medical"));
        s.take(board(None, vec![a.clone(), c.clone()]), now);
        s.take(board(None, vec![b.clone(), a.clone(), c.clone()]), later(5));
        assert_eq!(s.answerable(later(29)).as_deref(), Some("a"), "a later one doesn't take its place");
        assert!(!s.advance(later(29)) && s.advance(later(30)));
        assert_eq!(s.answerable(later(32)).as_deref(), Some("c"));
        // Somebody else was faster: on to the next at once.
        let full = Beacon { helper_count: 1, ..c };
        s.take(board(None, vec![b, a, full]), later(32));
        assert_eq!((s.answerable(later(33)), s.answerable(later(34)).as_deref()), (None, Some("b")));
        assert!(s.advance(later(62)) && s.alert.is_none());
    }

    #[test]
    fn a_full_beacon_that_opens_again_is_news() {
        let full = Beacon { helper_count: 1, ..beacon("a", "medical") };
        let mut s = Status::new(Settings::default());
        assert_eq!(s.take(board(None, vec![full]), Utc::now()), []);
        assert!(matches!(&s.take(board(None, vec![beacon("a", "medical")]), Utc::now())[..], [News::Called(_)]));
        // Not for whoever stepped back themselves.
        let mut s = Status::new(Settings::default());
        s.take(board(None, vec![Beacon { helping: true, helpers: vec![user("me")], ..beacon("a", "medical") }]), Utc::now());
        assert_eq!(s.take(board(None, vec![beacon("a", "medical")]), Utc::now()), []);
    }

    #[test]
    fn looks_again_by_itself_only_while_there_is_something_to_end() {
        let now = Utc::now();
        let mut s = Status::new(Settings::default());
        assert_eq!(s.next_look(now), None);
        s.take(board(None, vec![Beacon { expires_at: now + chrono::Duration::seconds(90), ..beacon("a", "medical") }]), now);
        assert_eq!(s.next_look(now), Some(91));
        s.helping.push(Helping { beacon: "a".into(), marker: None });
        assert_eq!(s.next_look(now), Some(HELPING_LOOK));
    }

    #[test]
    fn a_place_without_a_name_is_called_after_the_one_around_it() {
        let step = |name: Option<&str>| Place { id: "x".into(), display_name: name.map(str::to_string), hierarchy: Vec::new() };
        let place = Place { hierarchy: vec![step(Some("Stanton")), step(Some("Daymar")), step(None)], ..step(None) };
        assert_eq!(named(&place).as_deref(), Some("Daymar"));
        assert_eq!(named(&step(None)), None);
    }

    #[test]
    fn every_answered_beacon_has_a_marker() {
        let spot = Spot { system: "nyx".into(), body: None, pos: [1.0, 2.0, 3.0], at: Utc::now(), game_time: None };
        let going = |id: &str| Beacon { helping: true, position: Some(spot.clone()), ..beacon(id, "medical") };
        let mut s = status();
        s.take(board(None, vec![going("a"), going("b")]), Utc::now());
        assert_eq!(s.unmarked().len(), 2);
        s.helping.push(Helping { beacon: "a".into(), marker: Some("m".into()) });
        // One that couldn't be made isn't tried again at every look.
        s.helping.push(Helping { beacon: "b".into(), marker: None });
        assert_eq!(s.unmarked(), []);
        assert!(s.take(board(None, vec![going("b")]), Utc::now()).contains(&News::Drop(Some("m".into()))));
        assert_eq!(s.helping.len(), 1);
    }

    #[test]
    fn a_beacon_ends_by_this_clock_too() {
        let mut s = status();
        let going = Beacon { helping: true, ..beacon("b", "medical") };
        s.take(board(None, vec![going.clone()]), Utc::now());
        let later = Utc::now() + chrono::Duration::hours(1);
        // Fleetyards still has it.
        assert_eq!(s.take(board(None, vec![going.clone()]), later), [News::Said("Al's beacon is over".into())]);
        assert_eq!(s.take(board(None, vec![going]), later), []);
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
            let call = Call { kind: "medical".into(), note: " hi ".into(), reward: Some(0), helpers_wanted: 1, squad: true, friends: false, fleet_ids: vec![], place, exact };
            body(call, own(), Some(spot.clone()))
        };
        let all = send(true, true);
        let mut keys: Vec<_> = all.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["fleetIds", "friends", "helpersWanted", "kind", "note", "place", "position", "reward", "shard", "squad"]);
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
