//! Squads: up to one per player, joined by a short code, whose members see
//! each other's live status (fleetyards/fleetyards#6814).
//!
//! Creating, joining and leaving go through the REST API. The members' status
//! arrives on `SquadStatusChannel`, over a WebSocket speaking the ActionCable
//! protocol.
//!
//! The player's own status goes out on the same channel while the game sends
//! it. They can switch that off for the squad they are in, which is remembered.
//! The place is a switch of its own, off until they turn it on, and another one
//! for the squads of fleet events, which can be much larger (squad/events.rs).

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Error as WsError, Message};

use crate::session::LocName;
use crate::vitals::{self, Condition};
use crate::{auth, sync};

pub mod events;

use events::{EventRef, SquadEvent};

/// The OAuth scope the squad API and the channel ask for.
pub const SCOPE: &str = "game:live";
const CODE_ALPHABET: &str = "23456789ABCDEFGHJKMNPQRSTUVWXYZ";
/// The server pings every 3 s; this long without a word and the connection is dead.
pub const SILENCE: Duration = Duration::from_secs(15);
/// Waits between reconnects, in seconds; the last one repeats.
pub const BACKOFF: [u64; 6] = [1, 2, 5, 10, 30, 60];
/// While the game runs without a squad, how often to look for one, in seconds.
const LOOK_EVERY: u64 = 30;
/// At most this often the panel is told about new statuses, and the player's
/// own status is looked at.
const TICK: Duration = Duration::from_millis(250);
/// How often the own status goes out.
const PUBLISH_EVERY: Duration = Duration::from_secs(1);
/// The least time between two, when something urgent changes. The server takes
/// four a second.
const PUBLISH_GAP: Duration = Duration::from_millis(300);
/// The hit light blinks: "under fire" holds this long after it was last on.
const FIRE_HOLD_MS: i64 = 5000;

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
    /// For the member's location: from the system down to this place, which
    /// comes last. None for a destination, and from older overlays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hierarchy: Vec<Place>,
}

impl From<LocName> for Place {
    fn from(p: LocName) -> Self {
        Place { id: p.id, display_name: Some(p.display_name).filter(|n| !n.is_empty()), hierarchy: Vec::new() }
    }
}

/// At most this many steps of a path go out: a message must stay under 2 KB.
const MAX_PATH: usize = 8;

impl Place {
    /// The place with the path to it, its deepest steps if it is long.
    pub fn with_path(place: LocName, path: Vec<LocName>) -> Self {
        let skip = path.len().saturating_sub(MAX_PATH);
        Place { hierarchy: path.into_iter().skip(skip).map(Place::from).collect(), ..Place::from(place) }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuantumTravel {
    /// What is left when this is sent: the members' clocks may differ.
    pub eta_seconds: Option<f32>,
    pub destination: Option<Place>,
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
    /// Only while travelling.
    pub quantum_travel: Option<QuantumTravel>,
    /// The game server the member plays on, e.g. "pub_euw1b_13459838_110".
    #[serde(default)]
    pub shard: Option<String>,
}

/// Three decimals are plenty, and keep the messages short.
fn short(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

impl MemberStatus {
    /// What the squad gets to see. Anything added here leaves the computer.
    /// `places`: the player also shares where they are and where they are going.
    /// The server goes out either way: it says who plays together, not where.
    fn new(own: vitals::Own, places: bool, now: DateTime<Utc>) -> Self {
        let v = own.vitals;
        let gauge = |g: vitals::Gauge| Gauge { current: short(g.current), max: short(g.max) };
        MemberStatus {
            condition: match v.condition {
                Condition::Ok => "ok",
                Condition::Downed => "downed",
                Condition::Dead => "dead",
                Condition::Unknown => "unknown",
            }
            .into(),
            since: v.since,
            health: v.health.map(gauge),
            oxygen: v.oxygen.map(gauge),
            heart_rate: v.heart_rate.map(f32::round),
            breathable: v.breathable,
            ship: v.ship.as_ref().map(|s| MemberShip {
                class_name: s.class_name.clone(),
                hull: s.hull.map(short),
                shields: s.shields.map(short),
                under_fire: Some(s.last_hit.is_some_and(|t| (now - t).num_milliseconds() < FIRE_HOLD_MS)),
            }),
            location: own.place.filter(|_| places).map(|p| Place::with_path(p, own.path)),
            quantum_travel: own.jump.map(|j| QuantumTravel {
                eta_seconds: j.arrives.map(|at| short((at - now).num_milliseconds().max(0) as f32 / 1000.0)),
                destination: j.destination.filter(|_| places).map(Place::from),
            }),
            shard: own.shard,
        }
    }

    /// What the others should learn about at once.
    fn urgent(&self) -> (String, bool) {
        (self.condition.clone(), self.ship.as_ref().is_some_and(|s| s.under_fire == Some(true)))
    }
}

/// Decides when the own status goes out.
#[derive(Default)]
struct Publisher {
    last: Option<(Instant, (String, bool))>,
}

impl Publisher {
    fn due(&mut self, status: &MemberStatus, now: Instant) -> bool {
        let urgent = status.urgent();
        let due = match &self.last {
            None => true,
            Some((at, sent)) => {
                let since = now - *at;
                since >= PUBLISH_EVERY || (*sent != urgent && since >= PUBLISH_GAP)
            }
        };
        if due {
            self.last = Some((now, urgent));
        }
        due
    }
}

/// Kept in `squad.json`.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    share_location: bool,
    share_location_events: bool,
    join_events: bool,
    /// The squad the player switched sharing off for. Without this, a restart
    /// would share again.
    muted: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { share_location: false, share_location_events: false, join_events: true, muted: None }
    }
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
    /// The class name of the ship they are in, or were in last.
    pub last_ship: Option<String>,
}

impl Member {
    fn new(user: User) -> Self {
        Member { id: user.id, username: user.username, status: None, at: None, last_ship: None }
    }

    fn update(&mut self, status: MemberStatus, now: DateTime<Utc>) {
        if let Some(ship) = &status.ship {
            self.last_ship = Some(ship.class_name.clone());
        }
        self.status = Some(status);
        self.at = Some(now);
    }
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
    event: Option<EventRef>,
    members: Vec<RestMember>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Squad {
    pub code: String,
    /// The fleet event it was opened for.
    pub event: Option<EventRef>,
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
                let mut member = Member::new(m.user);
                if let Some(old) = known.and_then(|k| k.members.iter().find(|o| o.id == member.id)) {
                    member.status = old.status.clone();
                    member.at = old.at;
                    member.last_ship = old.last_ship.clone();
                }
                if let Some(status) = m.status {
                    member.update(status, now);
                }
                member
            })
            .collect();
        let mut squad = Squad { code: rest.code, event: rest.event, members };
        squad.sort();
        squad
    }

    fn sort(&mut self) {
        self.members.sort_by_key(|m| m.username.to_lowercase());
    }

    fn member(&mut self, user: User) -> &mut Member {
        if !self.members.iter().any(|m| m.id == user.id) {
            self.members.push(Member::new(user.clone()));
            self.sort();
        }
        self.members.iter_mut().find(|m| m.id == user.id).expect("just added")
    }

    /// Returns the ID of a member who left.
    fn receive(&mut self, msg: SquadMessage, now: DateTime<Utc>) -> Option<String> {
        match msg {
            SquadMessage::Status { user, status } => {
                self.member(user).update(status, now);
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
    /// The player's own status goes to the squad whenever the game sends it.
    pub sharing: bool,
    /// The code of the squad sharing was switched off for.
    #[serde(skip)]
    pub muted: Option<String>,
    /// ... with the place they are in.
    pub share_location: bool,
    /// The same for the squad of an event.
    pub share_location_events: bool,
    /// Join the squads of events without being asked.
    pub join_events: bool,
    /// Events the player is confirmed for, soonest first.
    pub events: Vec<SquadEvent>,
    /// Star Citizen is running; sharing needs it.
    pub game: bool,
    /// The game is sending the player's status, so there is something to share.
    pub playing: bool,
    /// The game server the player is on, to tell who of the squad is on it too.
    pub shard: Option<String>,
}

impl Status {
    fn new(settings: Settings, game: bool) -> Self {
        Status {
            access: "unlinked",
            squad: None,
            link: "off",
            problem: None,
            me: None,
            sharing: false,
            muted: settings.muted,
            share_location: settings.share_location,
            share_location_events: settings.share_location_events,
            join_events: settings.join_events,
            events: Vec::new(),
            game,
            playing: false,
            shard: None,
        }
    }

    /// The switch for the place that counts in the current squad.
    fn location_switch(&mut self) -> &mut bool {
        if self.squad.as_ref().is_some_and(|q| q.event.is_some()) {
            &mut self.share_location_events
        } else {
            &mut self.share_location
        }
    }

    /// Takes over a squad. Sharing is on in every squad but a muted one.
    fn set_squad(&mut self, squad: Option<Squad>) {
        self.sharing = squad.as_ref().is_some_and(|q| self.muted.as_ref() != Some(&q.code));
        self.squad = squad;
    }

    fn set_sharing(&mut self, on: bool) -> Result<(), String> {
        let Some(squad) = &self.squad else { return Err("Join a squad first.".to_string()) };
        self.muted = (!on).then(|| squad.code.clone());
        self.sharing = on;
        Ok(())
    }
}

struct State {
    app: AppHandle,
    status: Mutex<Status>,
    /// Wakes the connection loop: the account or the squad changed.
    wake: Notify,
    /// Wakes the look at the events, for the same reasons.
    wake_events: Notify,
}

static STATE: OnceLock<State> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut Status) -> R) -> Option<R> {
    let s = STATE.get()?;
    let mut st = s.status.lock().ok()?;
    Some(f(&mut st))
}

fn emit() {
    if let (Some(s), Some(st)) = (STATE.get(), with(|s| s.clone())) {
        let mates = st.squad.iter().flat_map(|q| &q.members).any(|m| m.status.is_some() && Some(&m.id) != st.me.as_ref());
        vitals::squad_mates(&s.app, mates);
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

pub fn current_code() -> Option<String> {
    with(|s| s.squad.as_ref().map(|q| q.code.clone())).flatten()
}

/// The game was started or closed.
pub fn game_changed(running: bool) {
    with(|s| {
        s.game = running;
        s.playing &= running;
    });
    emit();
    if running {
        // The squad may have been joined on the website since the last look.
        wake();
    } else {
        wake_events();
    }
}

/// The account was connected or disconnected, or the squad changed.
pub fn wake() {
    if let Some(s) = STATE.get() {
        s.wake.notify_one();
    }
    wake_events();
}

fn wake_events() {
    if let Some(s) = STATE.get() {
        s.wake_events.notify_one();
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
            s.set_squad(None);
            s.events.clear();
            s.me = None;
        }
        ApiError::NoScope => {
            let asks = auth::scopes().split(' ').any(|x| x == SCOPE);
            s.access = if asks { "no-scope" } else { "unavailable" };
            s.set_squad(None);
        }
        _ => {}
    });
}

/// One call to the squad API; retried once with a fresh token after a 401.
async fn call<T: serde::de::DeserializeOwned>(app: &AppHandle, method: reqwest::Method, path: &str) -> Result<Option<T>, ApiError> {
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
    let changed = with(|s| {
        s.access = "ready";
        let squad = rest.map(|r| Squad::merge(r, s.squad.as_ref(), Utc::now()));
        let code = |s: &Status| s.squad.as_ref().map(|q| q.code.clone());
        let before = code(s);
        s.set_squad(squad);
        code(s) != before
    });
    if changed == Some(true) {
        crate::beacons::wake();
        crate::markers::cloud::wake();
    }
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
                s.set_squad(None);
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
pub struct Frame {
    pub identifier: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub reason: Option<String>,
    pub message: Option<serde_json::Value>,
}

/// The WebSocket request. The token goes in a header: a URL would end up in logs.
pub fn handshake(token: &str) -> Result<tokio_tungstenite::tungstenite::handshake::client::Request, String> {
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
    let mut confirmed = false;
    let mut publisher = Publisher::default();
    let mut tick = tokio::time::interval(TICK);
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
                let own = vitals::current();
                let playing = own.is_some();
                let shard = own.as_ref().and_then(|o| o.shard.clone());
                let (sharing, places, changed) = with(|s| {
                    let changed = std::mem::replace(&mut s.playing, playing) != playing;
                    let changed = std::mem::replace(&mut s.shard, shard) != s.shard || changed;
                    // This connection may still be the one of the squad before.
                    let here = s.squad.as_ref().is_some_and(|q| q.code == code);
                    (s.sharing && here, *s.location_switch(), changed)
                })
                .unwrap_or_default();
                if std::mem::take(&mut dirty) || changed {
                    emit();
                }
                if !(confirmed && sharing) {
                    publisher = Publisher::default();
                } else if let Some(own) = own {
                    let status = MemberStatus::new(own, places, Utc::now());
                    if publisher.due(&status, Instant::now()) {
                        let data = serde_json::json!({ "action": "publish", "status": status }).to_string();
                        let msg = serde_json::json!({ "command": "message", "identifier": id, "data": data }).to_string();
                        if let Err(e) = ws.send(Message::text(msg)).await {
                            return lost(e);
                        }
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
                *live = true;
                // Whatever happened between the last look and now is in this answer.
                if refresh(app).await.is_ok() && current_code().as_deref() != Some(code) {
                    let _ = ws.close(None).await;
                    return End::Changed;
                }
                confirmed = true;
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
                        s.set_squad(None);
                    }
                    Some(gone)
                })
                .flatten()
                .unwrap_or(false);
                dirty = true;
                if gone {
                    wake_events();
                    crate::beacons::wake();
                    crate::markers::cloud::wake();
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
                    // In game, notice a squad joined on the website.
                    vitals::game().then_some(LOOK_EVERY)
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
    let settings: Settings = sync::load(sync::file(app, true, "squad.json"));
    let status = Mutex::new(Status::new(settings, vitals::game()));
    let _ = STATE.set(State { app: app.clone(), status, wake: Notify::new(), wake_events: Notify::new() });
    tauri::async_runtime::spawn(run(app.clone()));
    tauri::async_runtime::spawn(events::run(app.clone()));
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
    } else {
        wake_events();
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
    match call::<RestSquad>(&app, reqwest::Method::DELETE, &format!("/{code}/members/me")).await {
        // Already gone counts as left.
        Ok(_) | Err(ApiError::NotFound) => changed(Ok(None)),
        Err(e) => changed(Err(e)),
    }
}

/// Switches sharing the own status with the current squad on or off.
#[tauri::command]
pub fn squad_set_sharing(app: AppHandle, on: bool) -> Cmd {
    with(|s| s.set_sharing(on)).unwrap_or(Ok(()))?;
    save(&app);
    emit();
    snapshot()
}

fn save(app: &AppHandle) {
    let settings = with(|s| Settings {
        share_location: s.share_location,
        share_location_events: s.share_location_events,
        join_events: s.join_events,
        muted: s.muted.clone(),
    });
    if let (Some(path), Some(settings)) = (sync::file(app, true, "squad.json"), settings) {
        if let Err(e) = std::fs::write(path, serde_json::to_vec_pretty(&settings).unwrap_or_default()) {
            eprintln!("[squad] settings: {e}");
        }
    }
}

/// Switches sharing the place on or off, for squads like the current one.
#[tauri::command]
pub fn squad_set_location(app: AppHandle, on: bool) -> Cmd {
    with(|s| *s.location_switch() = on);
    save(&app);
    emit();
    snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(now: DateTime<Utc>, hit_ms_ago: Option<i64>) -> vitals::Own {
        let vitals = vitals::Vitals {
            live: true,
            condition: Condition::Ok,
            health: Some(vitals::Gauge { current: 81.23456, max: 100.0 }),
            hunger: Some(vitals::Gauge { current: 0.5, max: 1.0 }),
            heart_rate: Some(71.6),
            radiation: Some(3.0),
            ship: Some(vitals::Ship {
                class_name: "ANVL_Carrack".into(),
                hull: Some(0.5),
                shields: None,
                last_hit: hit_ms_ago.map(|ms| now - chrono::Duration::milliseconds(ms)),
            }),
            ..Default::default()
        };
        let name = |n: &str| Some(LocName { id: n.replace(' ', ""), display_name: n.into() });
        let arrives = Some(now + chrono::Duration::milliseconds(83_400));
        let jump = vitals::Jump { destination: name("Baijini Point"), started: now, arrives };
        let path = ["Stanton", "ArcCorp", "Area18"].into_iter().filter_map(name).collect();
        vitals::Own { vitals, place: name("Area18"), path, jump: Some(jump), shard: Some("pub_euw1b_1_110".into()) }
    }

    #[test]
    fn only_the_documented_fields_are_shared() {
        let now = Utc::now();
        let json = serde_json::to_value(MemberStatus::new(own(now, Some(4000)), false, now)).unwrap();
        let keys: Vec<_> = json.as_object().unwrap().keys().map(String::as_str).collect();
        let mut expected = ["condition", "since", "health", "oxygen", "heartRate", "breathable", "ship", "location", "quantumTravel", "shard"];
        expected.sort();
        let mut keys = keys;
        keys.sort();
        assert_eq!(keys, expected);
        assert_eq!(json["ship"]["underFire"], true);
        assert_eq!(json["heartRate"], 72.0);
        assert!(json["location"].is_null());
        // The server needs no consent for places.
        assert_eq!(json["shard"], "pub_euw1b_1_110");
        let later = MemberStatus::new(own(now, Some(5000)), false, now);
        assert_eq!(later.ship.unwrap().under_fire, Some(false));
    }

    #[test]
    fn places_are_only_shared_with_consent() {
        let now = Utc::now();
        let share = |places| serde_json::to_value(MemberStatus::new(own(now, None), places, now)).unwrap();
        let json = share(false);
        assert_eq!(json["quantumTravel"], serde_json::json!({ "etaSeconds": 83.4f32, "destination": null }));
        assert!(!json.to_string().contains("Baijini") && !json.to_string().contains("Area18"));
        let json = share(true);
        assert_eq!(json["quantumTravel"]["destination"], serde_json::json!({ "id": "BaijiniPoint", "displayName": "Baijini Point" }));
        assert_eq!(json["location"]["displayName"], "Area18");
        let path: Vec<_> = json["location"]["hierarchy"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
        assert_eq!(path, ["Stanton", "ArcCorp", "Area18"]);
        // A destination has no path.
        assert!(json["quantumTravel"]["destination"].get("hierarchy").is_none());
        let landed = MemberStatus::new(vitals::Own { jump: None, ..own(now, None) }, true, now);
        assert_eq!(landed.quantum_travel, None);
    }

    #[test]
    fn a_long_path_keeps_its_deepest_steps() {
        let step = |i: usize| LocName { id: format!("P{i}"), display_name: String::new() };
        let place = Place::with_path(step(11), (0..12).map(step).collect());
        assert_eq!((place.hierarchy.len(), place.hierarchy[0].id.as_str(), place.id.as_str()), (MAX_PATH, "P4", "P11"));
        // What an older overlay sends still reads.
        let old: Place = serde_json::from_str(r#"{"id":"Lorville","displayName":"Lorville"}"#).unwrap();
        assert!(old.hierarchy.is_empty());
    }

    #[test]
    fn publishes_each_second_and_at_once_when_urgent() {
        let now = Utc::now();
        let ok = MemberStatus::new(own(now, None), false, now);
        let down = MemberStatus { condition: "downed".into(), ..ok.clone() };
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut p = Publisher::default();
        assert!(p.due(&ok, at(0)));
        assert!(!p.due(&ok, at(750)));
        assert!(p.due(&ok, at(1000)));
        assert!(!p.due(&down, at(1250)));
        assert!(p.due(&down, at(1500)));
        assert!(!p.due(&down, at(2000)));
    }

    #[test]
    fn shares_in_every_squad_but_a_muted_one() {
        let squad = |code: &str| Some(Squad { code: code.into(), event: None, members: Vec::new() });
        let mut s = Status::new(Settings::default(), true);
        assert!(s.set_sharing(true).is_err() && !s.sharing);
        s.set_squad(squad("ABC234"));
        assert!(s.sharing);
        // Off stays off, also after a refresh or losing sight of the squad.
        s.set_sharing(false).unwrap();
        s.set_squad(squad("ABC234"));
        assert!(!s.sharing);
        s.set_squad(None);
        s.set_squad(squad("ABC234"));
        assert!(!s.sharing);
        // Another squad starts with sharing on.
        s.set_squad(squad("XYZ789"));
        assert!(s.sharing);
        s.set_sharing(false).unwrap();
        s.set_sharing(true).unwrap();
        s.set_squad(squad("XYZ789"));
        assert!(s.sharing);
        s.set_squad(None);
        assert!(!s.sharing);
    }

    #[test]
    fn the_place_has_a_switch_of_its_own_in_event_squads() {
        let event = EventRef { id: "1".into(), occurrence_date: None, title: "Op".into(), ends_at: Utc::now() };
        let mut s = Status::new(Settings { share_location: true, ..Default::default() }, true);
        assert!(*s.location_switch());
        s.set_squad(Some(Squad { code: "ABC234".into(), event: Some(event), members: Vec::new() }));
        assert!(!*s.location_switch());
        *s.location_switch() = true;
        s.set_squad(None);
        *s.location_switch() = false;
        assert!(s.share_location_events && !s.share_location);
    }

    #[test]
    fn older_settings_keep_what_they_had() {
        let s: Settings = serde_json::from_str(r#"{"share_location":true,"muted":"ABC234"}"#).unwrap();
        assert!(s.share_location && !s.share_location_events && s.join_events);
        assert_eq!(s.muted.as_deref(), Some("ABC234"));
    }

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
    fn the_last_ship_stays_after_leaving_it() {
        let now = Utc::now();
        let status = |ship: &str| {
            message(&format!(r#"{{"type":"status","user":{{"id":"2","username":"bo"}},"status":{{"condition":"ok","ship":{ship}}}}}"#))
        };
        let mut q = Squad::merge(rest("ABC234", BO), None, now);
        assert_eq!(q.members[0].last_ship, None);
        q.receive(status(r#"{"className":"ANVL_Carrack"}"#), now);
        q.receive(status("null"), now);
        assert_eq!(q.members[0].last_ship.as_deref(), Some("ANVL_Carrack"));
        let on_foot = r#"{"user":{"id":"2","username":"bo"},"status":{"condition":"ok","ship":null}}"#;
        let q = Squad::merge(rest("ABC234", on_foot), Some(&q), now);
        assert_eq!(q.members[0].last_ship.as_deref(), Some("ANVL_Carrack"));
        assert_eq!(Squad::merge(rest("XYZ789", on_foot), Some(&q), now).members[0].last_ship, None);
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
