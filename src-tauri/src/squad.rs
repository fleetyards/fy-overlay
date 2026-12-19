//! Squads: up to one per player, joined by a short code, whose members see
//! each other's live status (fleetyards/fleetyards#6814).
//!
//! Creating, joining and leaving go through the REST API. The members' status
//! arrives on `SquadStatusChannel`, over a WebSocket speaking the ActionCable
//! protocol. This module only receives; it doesn't share anything yet.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Error as WsError, Message};

use crate::{auth, sync};

/// The OAuth scope the squad API and the channel ask for.
pub const SCOPE: &str = "game:live";
const CODE_ALPHABET: &str = "23456789ABCDEFGHJKMNPQRSTUVWXYZ";
/// The server pings every 3 s; this long without a word and the connection is dead.
const SILENCE: Duration = Duration::from_secs(15);
/// Waits between reconnects, in seconds; the last one repeats.
const BACKOFF: [u64; 6] = [1, 2, 5, 10, 30, 60];
/// At most this often the panel is told about new statuses.
const EMIT_EVERY: Duration = Duration::from_millis(250);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Gauge {
    pub current: f32,
    pub max: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemberShip {
    pub class_name: String,
    pub hull: Option<f32>,
    pub shields: Option<f32>,
    pub under_fire: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub id: String,
    pub display_name: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemberStatus {
    /// ok, downed, dead or unknown.
    pub condition: String,
    pub since: Option<DateTime<Utc>>,
    pub health: Option<Gauge>,
    pub oxygen: Option<Gauge>,
    pub heart_rate: Option<f32>,
    pub breathable: Option<bool>,
    pub ship: Option<MemberShip>,
    pub location: Option<Place>,
}

#[derive(Deserialize, Clone, Debug)]
struct User {
    id: String,
    username: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub id: String,
    pub username: String,
    /// The last known status; it stays after the member goes quiet.
    pub status: Option<MemberStatus>,
    /// When it arrived, by this computer's clock: the server's may differ.
    pub at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct RestMember {
    user: User,
    status: Option<MemberStatus>,
}

/// A squad as the REST API answers it.
#[derive(Deserialize)]
struct RestSquad {
    code: String,
    members: Vec<RestMember>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Squad {
    pub code: String,
    pub members: Vec<Member>,
}

#[derive(Deserialize, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
enum SquadMessage {
    Status { user: User, status: MemberStatus },
    Joined { user: User },
    Left { user: User },
}

impl Squad {
    /// The REST answer, keeping the last known status of members who went
    /// quiet: the server forgets those after 15 seconds.
    fn merge(rest: RestSquad, known: Option<&Squad>, now: DateTime<Utc>) -> Squad {
        let known = known.filter(|k| k.code == rest.code);
        let members = rest
            .members
            .into_iter()
            .map(|m| {
                let old = known.and_then(|k| k.members.iter().find(|o| o.id == m.user.id));
                let (status, at) = match (m.status, old) {
                    (Some(s), _) => (Some(s), Some(now)),
                    (None, Some(o)) => (o.status.clone(), o.at),
                    (None, None) => (None, None),
                };
                Member { id: m.user.id, username: m.user.username, status, at }
            })
            .collect();
        let mut squad = Squad { code: rest.code, members };
        squad.sort();
        squad
    }

    fn sort(&mut self) {
        self.members.sort_by_key(|m| m.username.to_lowercase());
    }

    fn member(&mut self, user: User) -> &mut Member {
        if !self.members.iter().any(|m| m.id == user.id) {
            self.members.push(Member { id: user.id.clone(), username: user.username, status: None, at: None });
            self.sort();
        }
        self.members.iter_mut().find(|m| m.id == user.id).expect("just added")
    }

    /// Returns the ID of a member who left.
    fn receive(&mut self, msg: SquadMessage, now: DateTime<Utc>) -> Option<String> {
        match msg {
            SquadMessage::Status { user, status } => {
                let m = self.member(user);
                m.status = Some(status);
                m.at = Some(now);
                None
            }
            SquadMessage::Joined { user } => {
                self.member(user);
                None
            }
            SquadMessage::Left { user } => {
                self.members.retain(|m| m.id != user.id);
                Some(user.id)
            }
        }
    }
}

/// What the panel shows.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "unlinked", "no-scope" (connect the account again), "unavailable" (this
    /// Fleetyards has no squads yet) or "ready".
    pub access: &'static str,
    pub squad: Option<Squad>,
    /// The live channel: "off", "connecting" or "live".
    pub link: &'static str,
    /// Why the live channel is down, if it is.
    pub problem: Option<String>,
    /// The connected account's user ID.
    pub me: Option<String>,
}

struct State {
    app: AppHandle,
    status: Mutex<Status>,
    /// Wakes the connection loop: the account or the squad changed.
    wake: Notify,
}

static STATE: OnceLock<State> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut Status) -> R) -> Option<R> {
    let s = STATE.get()?;
    let mut st = s.status.lock().ok()?;
    Some(f(&mut st))
}

fn emit() {
    if let (Some(s), Some(st)) = (STATE.get(), with(|s| s.clone())) {
        let _ = s.app.emit("squad-status", st);
    }
}

fn set_link(link: &'static str, problem: Option<String>) {
    with(|s| {
        s.link = link;
        s.problem = problem;
    });
    emit();
}

fn current_code() -> Option<String> {
    with(|s| s.squad.as_ref().map(|q| q.code.clone())).flatten()
}

/// The account was connected or disconnected, or the squad changed.
pub fn wake() {
    if let Some(s) = STATE.get() {
        s.wake.notify_one();
    }
}

#[derive(Debug)]
enum ApiError {
    Unlinked,
    NoScope,
    NotFound,
    Other(String),
}

impl ApiError {
    fn text(&self) -> String {
        match self {
            ApiError::Unlinked => "Connect your Fleetyards account first.".into(),
            ApiError::NoScope => "Your Fleetyards login doesn't include squads yet.".into(),
            ApiError::NotFound => "No squad has this code, or it has expired.".into(),
            ApiError::Other(m) => m.clone(),
        }
    }
}

struct Access {
    token: String,
    user_id: String,
}

async fn access(app: &AppHandle, fresh: bool) -> Result<Access, ApiError> {
    let t = match sync::token(app, fresh).await {
        Ok(t) => t,
        Err(sync::TokenError::Unlinked) => return Err(ApiError::Unlinked),
        Err(sync::TokenError::Other(m)) => return Err(ApiError::Other(m)),
    };
    with(|s| s.me = Some(t.user_id.clone()));
    if !t.scopes.iter().any(|s| s == SCOPE) {
        return Err(ApiError::NoScope);
    }
    Ok(Access { token: t.access, user_id: t.user_id })
}

/// Notes what an error says about access; the other fields are left alone.
fn note(e: &ApiError) {
    with(|s| match e {
        ApiError::Unlinked => {
            s.access = "unlinked";
            s.squad = None;
            s.me = None;
        }
        ApiError::NoScope => {
            let asks = auth::scopes().split(' ').any(|x| x == SCOPE);
            s.access = if asks { "no-scope" } else { "unavailable" };
            s.squad = None;
        }
        _ => {}
    });
}

/// One call to the squad API; retried once with a fresh token after a 401.
async fn call(app: &AppHandle, method: reqwest::Method, path: &str) -> Result<Option<RestSquad>, ApiError> {
    let mut fresh = false;
    loop {
        let a = access(app, fresh).await.inspect_err(note)?;
        let res = reqwest::Client::new()
            .request(method.clone(), format!("{}/squads{path}", auth::api_base()))
            .header("User-Agent", auth::user_agent())
            .bearer_auth(a.token)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| ApiError::Other(format!("Fleetyards is not reachable: {e}")))?;
        let status = res.status();
        match status.as_u16() {
            204 => return Ok(None),
            200..=299 => {
                let q = res.json().await.map_err(|e| ApiError::Other(format!("unexpected answer from Fleetyards: {e}")))?;
                return Ok(Some(q));
            }
            401 if !fresh => fresh = true,
            403 => {
                note(&ApiError::NoScope);
                return Err(ApiError::NoScope);
            }
            404 => return Err(ApiError::NotFound),
            429 => return Err(ApiError::Other("Too many tries. Please wait a while and try again.".into())),
            _ => return Err(ApiError::Other(format!("Fleetyards: HTTP {status}"))),
        }
    }
}

/// Takes over the squad from a REST answer.
fn store(rest: Option<RestSquad>) {
    with(|s| {
        s.access = "ready";
        s.squad = rest.map(|r| Squad::merge(r, s.squad.as_ref(), Utc::now()));
    });
    emit();
}

/// Asks Fleetyards which squad the player is in; it may have changed on the website.
async fn refresh(app: &AppHandle) -> Result<(), ApiError> {
    match call(app, reqwest::Method::GET, "/current").await {
        Ok(rest) => {
            store(rest);
            Ok(())
        }
        // The endpoint itself is missing: this Fleetyards has no squads yet.
        Err(ApiError::NotFound) => {
            with(|s| {
                s.access = "unavailable";
                s.squad = None;
            });
            emit();
            Err(ApiError::Other("Fleetyards doesn't offer squads yet.".into()))
        }
        Err(e) => {
            emit();
            Err(e)
        }
    }
}

/// Why a connection to the channel ended.
enum End {
    /// The squad or the account changed: look again right away.
    Changed,
    /// The server refused the token.
    Unauthorized,
    Lost(String),
}

#[derive(Deserialize)]
struct Frame {
    #[serde(rename = "type")]
    kind: Option<String>,
    reason: Option<String>,
    message: Option<serde_json::Value>,
}

/// The WebSocket request. The token goes in a header: a URL would end up in logs.
fn handshake(token: &str) -> Result<tokio_tungstenite::tungstenite::handshake::client::Request, String> {
    let mut req = auth::cable_url().into_client_request().map_err(|e| e.to_string())?;
    for (name, value) in [
        ("authorization", format!("Bearer {token}")),
        // Connections without an allowed Origin are refused before the token is looked at.
        ("origin", auth::site()),
        ("user-agent", auth::user_agent()),
        ("sec-websocket-protocol", "actioncable-v1-json".to_string()),
    ] {
        req.headers_mut().insert(name, value.parse().map_err(|_| format!("bad {name} header"))?);
    }
    Ok(req)
}

/// A broken connection, in words for the panel; the details go to the log.
fn lost(e: impl std::fmt::Display) -> End {
    eprintln!("[squad] live channel: {e}");
    End::Lost("The live connection was lost. Trying again…".into())
}

/// Connects to the channel of `code` and follows it until it ends. `live` is
/// set once the subscription stood.
async fn follow(app: &AppHandle, code: &str, fresh: bool, live: &mut bool) -> End {
    let a = match access(app, fresh).await.inspect_err(note) {
        Ok(a) => a,
        Err(ApiError::Other(m)) => return End::Lost(m),
        Err(_) => return End::Changed,
    };
    let req = match handshake(&a.token) {
        Ok(r) => r,
        Err(e) => return lost(e),
    };
    let mut ws = match tokio::time::timeout(Duration::from_secs(15), tokio_tungstenite::connect_async(req)).await {
        Ok(Ok((ws, _))) => ws,
        Ok(Err(WsError::Http(r))) if r.status().as_u16() == 401 => return End::Unauthorized,
        Ok(Err(e)) => return lost(e),
        Err(_) => return lost("no answer"),
    };

    let id = serde_json::json!({ "channel": "SquadStatusChannel", "code": code }).to_string();
    let mut deadline = Instant::now() + SILENCE;
    let mut dirty = false;
    let mut tick = tokio::time::interval(EMIT_EVERY);
    let wake = &STATE.get().expect("started").wake;
    loop {
        let msg = tokio::select! {
            m = tokio::time::timeout_at(deadline, ws.next()) => match m {
                Err(_) => return lost("went silent"),
                Ok(None) => return lost("closed"),
                Ok(Some(Err(e))) => return lost(e),
                Ok(Some(Ok(m))) => m,
            },
            _ = wake.notified() => {
                if current_code().as_deref() == Some(code) && sync::linked(app).await {
                    continue;
                }
                let _ = ws.close(None).await;
                return End::Changed;
            }
            _ = tick.tick() => {
                if std::mem::take(&mut dirty) {
                    emit();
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
                *live = true;
                // Whatever happened between the last look and now is in this answer.
                if refresh(app).await.is_ok() && current_code().as_deref() != Some(code) {
                    let _ = ws.close(None).await;
                    return End::Changed;
                }
                set_link("live", None);
            }
            // Not a member any more, or the squad has expired. The next round asks which.
            (Some("reject_subscription"), _) => return lost("subscription rejected"),
            (Some("disconnect"), _) => {
                return match frame.reason.as_deref() {
                    Some("unauthorized") => End::Unauthorized,
                    r => lost(format!("closed by Fleetyards ({})", r.unwrap_or("no reason"))),
                }
            }
            (None, Some(body)) => {
                // A message this version doesn't know is skipped.
                let Ok(m) = serde_json::from_value::<SquadMessage>(body) else { continue };
                let gone = with(|s| {
                    // Not for a late message from a squad the player has switched away from.
                    let q = s.squad.as_mut().filter(|q| q.code == code)?;
                    let gone = q.receive(m, Utc::now()).as_deref() == Some(a.user_id.as_str());
                    if gone {
                        s.squad = None;
                    }
                    Some(gone)
                })
                .flatten()
                .unwrap_or(false);
                dirty = true;
                if gone {
                    let _ = ws.close(None).await;
                    return End::Changed;
                }
            }
            _ => {}
        }
    }
}

async fn run(app: AppHandle) {
    let wake = &STATE.get().expect("started").wake;
    let mut tries = 0usize;
    let mut fresh = false;
    loop {
        // At start, after leaving and after every drop: which squad is it now?
        let wait = match refresh(&app).await {
            Ok(()) => match current_code() {
                Some(code) => {
                    set_link("connecting", with(|s| s.problem.clone()).flatten());
                    let mut live = false;
                    let end = follow(&app, &code, fresh, &mut live).await;
                    if live {
                        tries = 0;
                    }
                    fresh = matches!(end, End::Unauthorized);
                    match end {
                        End::Changed => {
                            set_link("off", None);
                            // Looking again can't loop faster than this.
                            tokio::time::sleep(Duration::from_millis(250)).await;
                            continue;
                        }
                        // Once is an expired token; more than that is worth telling.
                        End::Unauthorized => {
                            set_link("connecting", (tries > 0).then(|| "Fleetyards refused the login for the live channel.".into()))
                        }
                        End::Lost(m) => set_link("connecting", Some(m)),
                    }
                    tries += 1;
                    Some(BACKOFF[(tries - 1).min(BACKOFF.len() - 1)])
                }
                None => {
                    tries = 0;
                    set_link("off", None);
                    None
                }
            },
            Err(ApiError::Other(m)) => {
                let unavailable = with(|s| s.access == "unavailable").unwrap_or(false);
                set_link("off", (!unavailable).then_some(m));
                tries += 1;
                Some(if unavailable { 30 * 60 } else { BACKOFF[(tries - 1).min(BACKOFF.len() - 1)] })
            }
            Err(_) => {
                set_link("off", None);
                None
            }
        };
        match wait {
            Some(s) => {
                let _ = tokio::time::timeout(Duration::from_secs(s), wake.notified()).await;
            }
            None => wake.notified().await,
        }
    }
}

pub fn start(app: &AppHandle) {
    let status = Status { access: "unlinked", squad: None, link: "off", problem: None, me: None };
    let _ = STATE.set(State { app: app.clone(), status: Mutex::new(status), wake: Notify::new() });
    tauri::async_runtime::spawn(run(app.clone()));
}

/// Upper case, without spaces and dashes; `None` if it can't be a squad code.
fn normalize(code: &str) -> Option<String> {
    let code: String = code.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_uppercase();
    (code.len() == 6 && code.chars().all(|c| CODE_ALPHABET.contains(c))).then_some(code)
}

type Cmd = Result<Status, String>;

fn snapshot() -> Cmd {
    with(|s| s.clone()).ok_or_else(|| "The overlay is still starting.".to_string())
}

fn changed(result: Result<Option<RestSquad>, ApiError>) -> Cmd {
    match result {
        Ok(rest) => {
            store(rest);
            wake();
            snapshot()
        }
        Err(e) => {
            emit();
            Err(e.text())
        }
    }
}

#[tauri::command]
pub fn squad_status() -> Cmd {
    snapshot()
}

/// Looks for a squad joined on the website; the panel asks when it opens.
#[tauri::command]
pub async fn squad_refresh(app: AppHandle) -> Cmd {
    let before = current_code();
    let result = refresh(&app).await;
    if current_code() != before {
        wake();
    }
    match result {
        Err(ApiError::Other(m)) if with(|s| s.access == "ready").unwrap_or(false) => Err(m),
        _ => snapshot(),
    }
}

#[tauri::command]
pub async fn squad_create(app: AppHandle) -> Cmd {
    changed(call(&app, reqwest::Method::POST, "").await)
}

#[tauri::command]
pub async fn squad_join(app: AppHandle, code: String) -> Cmd {
    let code = normalize(&code).ok_or("A squad code has 6 letters and digits, without 0, O, 1, I or L.")?;
    changed(call(&app, reqwest::Method::POST, &format!("/{code}/members")).await)
}

#[tauri::command]
pub async fn squad_leave(app: AppHandle) -> Cmd {
    let Some(code) = current_code() else { return snapshot() };
    match call(&app, reqwest::Method::DELETE, &format!("/{code}/members/me")).await {
        // Already gone counts as left.
        Ok(_) | Err(ApiError::NotFound) => changed(Ok(None)),
        Err(e) => changed(Err(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rest(code: &str, members: &str) -> RestSquad {
        serde_json::from_str(&format!(r#"{{"code":"{code}","createdById":"1","expiresAt":null,"members":[{members}]}}"#)).unwrap()
    }

    fn message(json: &str) -> SquadMessage {
        serde_json::from_str(json).unwrap()
    }

    const BO: &str = r#"{"user":{"id":"2","username":"bo"},"status":null,"at":null}"#;
    const AL: &str = r#"{"user":{"id":"1","username":"Al"},"status":{"condition":"ok","since":null,"health":{"current":90,"max":100},"ship":null},"at":"2026-12-19T12:00:00Z"}"#;

    #[test]
    fn members_join_report_and_leave() {
        let now = Utc::now();
        let mut q = Squad::merge(rest("ABC234", &format!("{BO},{AL}")), None, now);
        assert_eq!(q.members.iter().map(|m| m.username.as_str()).collect::<Vec<_>>(), ["Al", "bo"]);
        assert_eq!((q.members[0].at, q.members[1].at), (Some(now), None));

        q.receive(message(r#"{"type":"joined","user":{"id":"3","username":"Ada","avatar":{"name":"a.png"}}}"#), now);
        q.receive(message(r#"{"type":"joined","user":{"id":"3","username":"Ada"}}"#), now);
        assert_eq!(q.members.len(), 3);

        q.receive(
            message(
                r#"{"type":"status","at":"2026-12-19T12:00:01Z","user":{"id":"2","username":"bo"},"status":{
                    "condition":"downed","since":"2026-12-19T12:00:00Z","health":{"current":8.5,"max":100},"oxygen":null,
                    "heartRate":140,"breathable":true,
                    "ship":{"className":"ANVL_Carrack","hull":0.5,"shields":null,"underFire":true},
                    "location":{"id":"Nyx1","displayName":"Nyx I"}}}"#,
            ),
            now,
        );
        let bo = q.members.iter().find(|m| m.id == "2").unwrap();
        let s = bo.status.as_ref().unwrap();
        assert_eq!((s.condition.as_str(), s.ship.as_ref().unwrap().under_fire), ("downed", Some(true)));

        assert_eq!(q.receive(message(r#"{"type":"left","user":{"id":"2","username":"bo"}}"#), now).as_deref(), Some("2"));
        assert_eq!(q.members.len(), 2);
    }

    #[test]
    fn a_quiet_member_keeps_the_last_status_in_the_same_squad_only() {
        let now = Utc::now();
        let quiet = r#"{"user":{"id":"1","username":"Al"},"status":null,"at":null}"#;
        let q = Squad::merge(rest("ABC234", AL), None, now);
        let later = now + chrono::Duration::seconds(60);
        assert_eq!(Squad::merge(rest("ABC234", quiet), Some(&q), later).members[0].at, Some(now));
        assert_eq!(Squad::merge(rest("XYZ789", quiet), Some(&q), later).members[0].status, None);
    }

    #[test]
    fn codes_are_tidied_and_checked() {
        assert_eq!(normalize(" abc-234 ").as_deref(), Some("ABC234"));
        for bad in ["", "ABC23", "ABC2345", "ABC23O", "ABC231", "ABC/..", "ÄBC23"] {
            assert_eq!(normalize(bad), None, "{bad}");
        }
    }

    /// Against the real server: TLS, the Origin and the subprotocol are accepted.
    /// `cargo test -- --ignored`
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn reaches_the_live_channel() {
        let (mut ws, _) = tokio_tungstenite::connect_async(handshake("not-a-token").unwrap()).await.unwrap();
        let first = ws.next().await.unwrap().unwrap().into_text().unwrap().to_string();
        println!("first message: {first}");
        // "welcome", or "disconnect" once Fleetyards checks tokens here.
        assert!(serde_json::from_str::<Frame>(&first).unwrap().kind.is_some());
    }
}
