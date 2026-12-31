//! The markers on Fleetyards (docs/game-sync.md): the player's own, on every
//! computer and on the website's star map, and those their squad shares.
//!
//! The file stays what counts here: changes are marked until Fleetyards has them,
//! then its markers replace the unmarked ones, as with the kill-on-sight list.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tokio::sync::Notify;

use super::book::{Answer, Book, Change, Marker, Theirs};
use super::geo::Spot;
use crate::{auth, squad, sync};

const SCOPE: &str = "game:markers";
/// How often to look for changes nobody told about, in seconds.
const LOOK_EVERY: u64 = 15 * 60;
/// An open page looks too, but not more often than this.
const LOOK_AGAIN: Duration = Duration::from_secs(20);
const BACKOFF: [u64; 4] = [30, 60, 300, 900];

#[derive(Debug, PartialEq)]
pub enum Problem {
    Unlinked,
    Off,
    NoScope,
    Unavailable,
    Expired,
    Other(String),
}

impl Problem {
    fn text(self) -> String {
        match self {
            Problem::Unlinked => "Connect your Fleetyards account first.".into(),
            Problem::Off => "Switch on Markers on the sync page first.".into(),
            Problem::NoScope => "Your Fleetyards login doesn't include markers yet. Update its permissions on the sync page.".into(),
            Problem::Unavailable => "Fleetyards doesn't have this marker.".into(),
            Problem::Expired => "Fleetyards refused the login.".into(),
            Problem::Other(m) => m,
        }
    }
}

// ---- The API ----------------------------------------------------------------

#[derive(Deserialize)]
struct User {
    username: String,
}

/// A marker as Fleetyards has it.
#[derive(Deserialize)]
struct Wire {
    id: String,
    name: String,
    #[serde(default)]
    note: String,
    kind: String,
    near: Option<String>,
    ship: Option<String>,
    #[serde(default)]
    received: bool,
    squad: bool,
    position: Spot,
    user: Option<User>,
}

impl From<Wire> for Marker {
    fn from(w: Wire) -> Self {
        Marker {
            id: w.id,
            name: w.name,
            note: w.note,
            kind: w.kind,
            near: w.near,
            shared: w.received,
            ship: w.ship,
            spot: w.position,
            change: Change::None,
            helper: false,
            squad: w.squad,
        }
    }
}

#[derive(Deserialize)]
struct Board {
    // One at a time: a newer Fleetyards may know places this overlay doesn't.
    markers: Vec<serde_json::Value>,
    squad: Vec<serde_json::Value>,
}

fn wires(list: Vec<serde_json::Value>) -> impl Iterator<Item = Wire> {
    list.into_iter().filter_map(|v| serde_json::from_value(v).ok())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Body<'a> {
    name: &'a str,
    note: &'a str,
    kind: &'a str,
    near: &'a Option<String>,
    ship: &'a Option<String>,
    received: bool,
    position: &'a Spot,
}

impl<'a> From<&'a Marker> for Body<'a> {
    fn from(m: &'a Marker) -> Self {
        Body { name: &m.name, note: &m.note, kind: &m.kind, near: &m.near, ship: &m.ship, received: m.shared, position: &m.spot }
    }
}

fn http() -> Result<reqwest::Client, Problem> {
    reqwest::Client::builder()
        .user_agent(auth::user_agent())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| Problem::Other(e.to_string()))
}

async fn send(token: &str, request: reqwest::RequestBuilder) -> Result<reqwest::Response, Problem> {
    let res = request.bearer_auth(token).send().await.map_err(|e| Problem::Other(format!("Fleetyards is not reachable: {e}")))?;
    match res.status().as_u16() {
        200..=299 | 400 | 409 => Ok(res),
        401 => Err(Problem::Expired),
        403 => Err(Problem::NoScope),
        404 => Err(Problem::Unavailable),
        status => Err(Problem::Other(format!("Fleetyards: HTTP {status}"))),
    }
}

/// Sends what is marked in `book` and gets the markers as they are then. Every
/// step can be repeated, so after an error the next try simply starts over.
async fn exchange(base: &str, token: &str, book: &Book) -> Result<Answer, Problem> {
    let http = http()?;
    for id in &book.removed {
        send(token, http.delete(format!("{base}/markers/{id}"))).await?;
    }
    let mut refused = Vec::new();
    for m in book.unsent() {
        if send(token, http.put(format!("{base}/markers/{}", m.id)).json(&Body::from(m))).await?.status() == 400 {
            refused.push(m.id.clone());
        }
    }
    let res = send(token, http.get(format!("{base}/markers"))).await?;
    let board: Board = res.json().await.map_err(|e| Problem::Other(format!("unexpected answer from Fleetyards: {e}")))?;
    let squad = wires(board.squad).filter_map(|mut w| Some(Theirs { from: w.user.take()?.username, marker: w.into() })).collect();
    Ok(Answer { markers: wires(board.markers).map(Marker::from).collect(), squad, refused })
}

/// Shares a marker with the squad the player is in, or stops that.
async fn set_shared(base: &str, token: &str, id: &str, on: bool) -> Result<(), Problem> {
    let url = format!("{base}/markers/{id}/squad");
    let request = if on { http()?.put(url) } else { http()?.delete(url) };
    let res = send(token, request).await?;
    if res.status().is_success() {
        return Ok(());
    }
    #[derive(Deserialize)]
    struct Refusal {
        message: String,
    }
    Err(Problem::Other(res.json::<Refusal>().await.map_or_else(|_| "Fleetyards refused to share this marker.".into(), |r| r.message)))
}

// ---- Keeping in step ----------------------------------------------------------

#[derive(Clone, Default)]
pub struct Link {
    /// "local", "off", "no-scope", "unavailable", "synced", "error"
    pub state: &'static str,
    pub problem: Option<String>,
    looked: Option<Instant>,
}

/// Whose markers were there at the last look, to tell which are new.
#[derive(Default)]
struct Seen {
    squad: Option<String>,
    ids: HashSet<String>,
}

impl Seen {
    /// The markers to tell the player about. Not those a squad already had when
    /// they joined, nor one that is shared a second time.
    fn news<'a>(&mut self, squad: Option<String>, markers: &'a [Theirs]) -> Vec<&'a Theirs> {
        let same = squad.is_some() && self.squad == squad;
        if !same {
            *self = Seen { squad, ids: HashSet::new() };
        }
        markers.iter().filter(|t| self.ids.insert(t.marker.id.clone()) && same).collect()
    }
}

struct Shared {
    link: Mutex<Link>,
    seen: Mutex<Seen>,
    wake: Notify,
    /// Held during an exchange: two at once could undo each other.
    busy: tokio::sync::Mutex<()>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

pub fn link() -> Link {
    SHARED.get().map(|s| s.link.lock().unwrap_or_else(|e| e.into_inner()).clone()).unwrap_or_else(|| Link { state: "local", ..Default::default() })
}

/// The login, the settings or the squad changed, there is something to send, or
/// Fleetyards says that something is new.
pub fn wake() {
    if let Some(s) = SHARED.get() {
        s.wake.notify_one();
    }
}

/// The markers may be looked at now.
pub fn look() {
    if link().looked.is_none_or(|t| t.elapsed() > LOOK_AGAIN) {
        wake();
    }
}

async fn token(app: &AppHandle, fresh: bool) -> Result<sync::Token, Problem> {
    match sync::token(app, fresh).await {
        Ok(t) if t.scopes.iter().any(|s| s == SCOPE) => Ok(t),
        Ok(_) => Err(Problem::NoScope),
        Err(sync::TokenError::Unlinked) => Err(Problem::Unlinked),
        Err(sync::TokenError::Other(m)) => Err(Problem::Other(m)),
    }
}

/// Returns the names of the markers Fleetyards didn't take.
async fn sync_once(app: &AppHandle) -> Result<Vec<String>, Problem> {
    if !sync::markers_enabled(app).await {
        return Err(Problem::Off);
    }
    let _busy = SHARED.get().ok_or(Problem::Unlinked)?.busy.lock().await;
    let mut fresh = false;
    loop {
        let token = token(app, fresh).await?;
        let sent = super::update(app, |book| {
            book.adopt(&token.user_id);
            Ok(())
        })
        .map_err(Problem::Other)?;
        // Before the answer: a squad joined meanwhile makes the next look its first.
        let code = squad::current_code();
        match exchange(&auth::api_base(), &token.access, &sent).await {
            Err(Problem::Expired) if !fresh => fresh = true,
            Err(e) => return Err(e),
            Ok(answer) => {
                let refused = sent.markers.iter().filter(|m| answer.refused.contains(&m.id)).map(|m| m.name.clone()).collect();
                let book = super::update(app, |book| {
                    // Another account was connected in the meantime.
                    if book.account == sent.account {
                        book.merge(&sent, answer, Utc::now());
                    }
                    Ok(())
                })
                .map_err(Problem::Other)?;
                tell(app, code, &book);
                return Ok(refused);
            }
        }
    }
}

fn tell(app: &AppHandle, code: Option<String>, book: &Book) {
    let Some(shared) = SHARED.get() else { return };
    let news: Vec<Theirs> = shared.seen.lock().unwrap_or_else(|e| e.into_inner()).news(code, &book.squad).into_iter().cloned().collect();
    let Some(first) = news.first() else { return };
    let (title, text) = if news.len() == 1 {
        let near = first.marker.near.clone().filter(|n| *n != first.marker.name);
        (format!("{} shared a marker", first.from), [Some(first.marker.name.clone()), near].into_iter().flatten().collect::<Vec<_>>().join(" · "))
    } else {
        (format!("Your squad shared {} markers", news.len()), news.iter().take(3).map(|t| t.marker.name.as_str()).collect::<Vec<_>>().join(", "))
    };
    let (app, kind) = (app.clone(), first.marker.kind.clone());
    // Can wait for the desktop.
    std::thread::spawn(move || super::tell(&app, &kind, title, text));
}

async fn run(app: AppHandle) {
    let shared = SHARED.get().expect("started");
    let mut tries = 0usize;
    loop {
        let result = sync_once(&app).await;
        let (state, problem) = match &result {
            Ok(refused) if refused.is_empty() => ("synced", None),
            Ok(refused) => ("error", Some(format!("Fleetyards didn't take {}. You may have too many markers there.", refused.join(", ")))),
            Err(Problem::Unlinked) => ("local", None),
            Err(Problem::Off) => ("off", None),
            Err(Problem::NoScope) => ("no-scope", None),
            Err(Problem::Unavailable) => ("unavailable", None),
            Err(Problem::Expired) => ("error", Some("Fleetyards refused the login.".into())),
            Err(Problem::Other(m)) => ("error", Some(m.clone())),
        };
        // Offline, the squad's markers stay: one of them may be guided to.
        if !matches!(state, "synced" | "error") {
            let gone = super::update(&app, |book| {
                book.set_squad(Vec::new());
                Ok(())
            });
            if let Err(e) = gone {
                eprintln!("[markers] {e}");
            }
        }
        *shared.link.lock().unwrap_or_else(|e| e.into_inner()) = Link { state, problem, looked: Some(Instant::now()) };
        super::emit(&app);
        let wait = match result {
            Err(Problem::Unlinked | Problem::Off | Problem::NoScope) => None,
            Err(Problem::Other(_) | Problem::Expired) => {
                tries += 1;
                Some(BACKOFF[(tries - 1).min(BACKOFF.len() - 1)])
            }
            Ok(_) | Err(Problem::Unavailable) => {
                tries = 0;
                Some(LOOK_EVERY)
            }
        };
        match wait {
            Some(s) => {
                let _ = tokio::time::timeout(Duration::from_secs(s), shared.wake.notified()).await;
            }
            None => shared.wake.notified().await,
        }
    }
}

/// After `sync::start`, which holds the login, and after the beacons have said
/// which markers are theirs.
pub fn start(app: &AppHandle) {
    let _ = SHARED.set(Shared {
        link: Mutex::new(Link { state: "local", ..Default::default() }),
        seen: Mutex::default(),
        wake: Notify::new(),
        busy: tokio::sync::Mutex::new(()),
    });
    tauri::async_runtime::spawn(run(app.clone()));
}

/// Shares a marker, or stops that, which also works with the sync switched off.
pub async fn share(app: &AppHandle, id: &str, on: bool) -> Result<(), String> {
    if on {
        super::shareable(app, id)?;
        // Fleetyards has to have it first, as it is now.
        sync_once(app).await.map_err(Problem::text)?;
        if super::shareable(app, id)? != Change::None {
            return Err("Fleetyards doesn't have this marker's latest changes yet. Try again.".into());
        }
    }
    unless_expired(app, id, on).await.map_err(Problem::text)?;
    super::update(app, |book| {
        book.set_shared(id, on);
        Ok(())
    })?;
    wake();
    Ok(())
}

async fn unless_expired(app: &AppHandle, id: &str, on: bool) -> Result<(), Problem> {
    let base = auth::api_base();
    match set_shared(&base, &token(app, false).await?.access, id, on).await {
        Err(Problem::Expired) => set_shared(&base, &token(app, true).await?.access, id, on).await,
        result => result,
    }
}

/// A shared marker was removed here. With the sync on, Fleetyards hears of that
/// anyway; without, the squad at least doesn't keep it.
pub async fn forget(app: &AppHandle, id: &str) {
    if sync::markers_enabled(app).await {
        return;
    }
    if let Err(e) = unless_expired(app, id, false).await {
        eprintln!("[markers] {id} may still be shared: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(id: &str, extra: serde_json::Value) -> serde_json::Value {
        let mut json = serde_json::json!({
            "id": id, "name": "Loot cave", "note": "two boxes", "kind": "cave", "near": null, "ship": null, "received": false, "squad": true,
            "position": { "system": "nyx", "body": null, "at": "2026-12-30T12:00:00.123Z", "gameTime": null, "pos": [1.0, 2.0, 3.0] },
            "location": null, "path": []
        });
        json.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        json
    }

    fn theirs(id: &str) -> Theirs {
        let w: Wire = serde_json::from_value(wire(id, serde_json::json!({}))).unwrap();
        Theirs { from: "Al".into(), marker: w.into() }
    }

    #[test]
    fn skips_what_it_cannot_read() {
        let list = vec![wire("a", serde_json::json!({ "position": null })), wire("b", serde_json::json!({ "user": { "username": "Al" } }))];
        let read: Vec<Wire> = wires(list).collect();
        assert_eq!((read.len(), read[0].id.as_str(), read[0].user.as_ref().unwrap().username.as_str()), (1, "b", "Al"));
    }

    #[test]
    fn only_tells_of_markers_shared_since_the_player_joined() {
        let mut seen = Seen::default();
        let ids = |news: Vec<&Theirs>| news.iter().map(|t| t.marker.id.clone()).collect::<Vec<_>>();
        let one = || Some("AAAA".to_string());
        assert!(seen.news(None, &[]).is_empty());
        assert!(seen.news(one(), &[theirs("old")]).is_empty());
        assert_eq!(ids(seen.news(one(), &[theirs("old"), theirs("new")])), ["new"]);
        assert!(seen.news(one(), &[theirs("old")]).is_empty());
        assert!(seen.news(one(), &[theirs("old"), theirs("new")]).is_empty());
        assert!(seen.news(Some("BBBB".into()), &[theirs("other")]).is_empty());
    }

    /// Against a running Fleetyards or the mock, with no markers, as a player in a squad:
    /// `FY_TEST_API=http://…/v1 FY_TEST_TOKEN=… cargo test cloud -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn exchanges_with_fleetyards() {
        let (base, token) = (std::env::var("FY_TEST_API").unwrap(), std::env::var("FY_TEST_TOKEN").unwrap());
        let now = Utc::now();
        let mut book = Book::default();
        let spot = Spot { system: "nyx".into(), body: None, pos: [1.0e9 + 0.123, -2.5e9, 12.345], at: now, game_time: Some(32_244_422_057_991) };
        book.add(spot.clone(), Some("Levski · Nyx I".into())).unwrap();
        let id = book.markers[0].id.clone();
        let mut other = Book::default();

        let step = |mut book: Book| {
            let (base, token) = (base.clone(), token.clone());
            async move {
                let answer = exchange(&base, &token, &book).await.unwrap();
                assert!(answer.refused.is_empty());
                let sent = book.clone();
                book.merge(&sent, answer, Utc::now());
                assert_eq!(book.waiting(), 0);
                book
            }
        };
        book = step(book).await;
        other = step(other).await;
        assert_eq!((other.markers.len(), other.markers[0].id.as_str(), other.markers[0].near.as_deref()), (1, id.as_str(), Some("Levski · Nyx I")));
        assert!(other.markers[0].spot.same(&spot) && book.markers[0].spot == spot);

        set_shared(&base, &token, &id, true).await.unwrap();
        book.edit(&id, "Loot cave", "two boxes", "cave").unwrap();
        book = step(book).await;
        other = step(other).await;
        assert_eq!((other.markers[0].name.as_str(), other.markers[0].squad), ("Loot cave", true));
        set_shared(&base, &token, &id, false).await.unwrap();
        assert_eq!(set_shared(&base, &token, &uuid::Uuid::new_v4().to_string(), true).await, Err(Problem::Unavailable));

        book.remove(&id);
        step(book).await;
        assert!(step(other).await.markers.is_empty());
        assert_eq!(exchange(&base, "wrong", &Book::default()).await.err(), Some(Problem::Expired));
    }
}
