//! Turns the game's telemetry frames into the few records that are synced to
//! Fleetyards (docs/game-sync.md): flight sessions, the aUEC balance and the
//! tracked contract. Everything else in a frame is dropped here.
//!
//! Pure state machine: the caller passes the time with every call, so it can
//! be tested without the game.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::telemetry::pb;

/// Leaving the seat and sitting down again in the same ship within this time
/// (seat swaps, a quick walk to the turret) continues the same session.
const GRACE: i64 = 120;
/// Shorter sessions (sitting down by mistake, a ship spawned and stored) are dropped.
const MIN_SESSION: i64 = 60;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocName {
    pub id: String,
    pub display_name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub id: String,
    pub display_name: String,
    /// Outermost first, e.g. Stanton, Hurston, Lorville.
    pub hierarchy: Vec<LocName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jurisdiction: Option<LocName>,
    pub armistice_zone: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Jump {
    pub at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<LocName>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// Idempotency key: resending a session never logs it twice.
    pub id: Uuid,
    pub class_name: String,
    pub name: String,
    pub manufacturer: String,
    pub vehicle_type: String,
    pub crew_role: String,
    pub game_version: String,
    pub channel: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_location: Option<Location>,
    /// Where the ship was left: Fleetyards sets the hangar ship's location from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_location: Option<Location>,
    pub quantum_jumps: Vec<Jump>,
    /// Set once the user picked one of several hangar ships of this model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicle_id: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Wallet {
    pub uec_balance: i64,
    pub at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    pub contract_id: String,
    pub title: String,
    pub giver_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_objective: Option<String>,
    pub objectives_completed: u32,
    pub objectives_total: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<DateTime<Utc>>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", content = "data", rename_all = "camelCase")]
pub enum Output {
    Session(Session),
    Wallet(Wallet),
    /// `contract: None`: no contract is tracked any more.
    Contract { contract: Option<Contract>, at: DateTime<Utc> },
}

/// The game build the frames come from, read from the install's build_manifest.id.
#[derive(Clone, Default, Debug)]
pub struct Build {
    pub version: String,
    pub channel: String,
}

struct Open {
    session: Session,
    /// Set while the player is out of the seat; the session ends then unless they return in time.
    left_at: Option<DateTime<Utc>>,
    qt_state: i32,
    qt_destination: Option<LocName>,
}

#[derive(Default)]
pub struct Tracker {
    build: Build,
    open: Option<Open>,
    location: Option<Location>,
    player: String,
    uec: Option<i64>,
    contract_revision: Option<u32>,
}

fn loc_name(l: &pb::LocationName) -> LocName {
    LocName { id: l.id.clone(), display_name: l.display_name.clone() }
}

fn location(l: &pb::ActorLocation) -> Option<Location> {
    let last = l.hierarchy.last()?;
    Some(Location {
        id: last.id.clone(),
        display_name: last.display_name.clone(),
        hierarchy: l.hierarchy.iter().map(loc_name).collect(),
        jurisdiction: l.jurisdiction.as_ref().map(loc_name),
        armistice_zone: l.armistice_zone,
    })
}

fn enum_name(name: &str, prefix: &str) -> String {
    name.strip_prefix(prefix).unwrap_or(name).to_ascii_lowercase()
}

fn vehicle_type(v: i32) -> String {
    pb::VehicleType::try_from(v)
        .map(|t| enum_name(t.as_str_name(), "VEHICLE_TYPE_"))
        .unwrap_or_default()
}

fn crew_role(v: i32) -> String {
    pb::ActorCrewRole::try_from(v)
        .map(|t| enum_name(t.as_str_name(), "ACTOR_CREW_ROLE_"))
        .unwrap_or_default()
}

/// 4.10 LIVE sends entity names ("ANVL_Carrack_969296906134"): drop the trailing entity id.
pub(crate) fn entity_name(name: &str) -> String {
    match name.rsplit_once('_') {
        Some((base, id)) if id.len() >= 6 && id.bytes().all(|b| b.is_ascii_digit()) => base.to_string(),
        _ => name.to_string(),
    }
}

fn ms_to_time(ms: i64) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp_millis(ms)
}

enum Seat<'a> {
    In(&'a pb::VehicleState),
    Out,
    Unknown,
}

impl Tracker {
    pub fn new(build: Build) -> Self {
        Tracker { build, ..Default::default() }
    }

    /// The in-game player name, compared locally with the Fleetyards RSI handle; never uploaded.
    pub fn player(&self) -> &str {
        &self.player
    }

    /// The ship currently flown, for the status line.
    pub fn current_ship(&self) -> Option<&str> {
        self.aboard().map(|s| s.name.as_str())
    }

    /// Its class name, as the item data knows it.
    pub fn current_class(&self) -> Option<&str> {
        self.aboard().map(|s| s.class_name.as_str())
    }

    fn aboard(&self) -> Option<&Session> {
        self.open.as_ref().filter(|o| o.left_at.is_none()).map(|o| &o.session)
    }

    fn seat<'a>(frame: &'a pb::TelemetryStreamResponse) -> Seat<'a> {
        if let Some(v) = &frame.vehicle {
            return match &v.state {
                Some(s) if !s.class_name.is_empty() => Seat::In(s),
                _ => Seat::Out,
            };
        }
        // No vehicle section: only an actor without a crew role says the player is on foot.
        // (4.10 LIVE keeps seat_name set for ~8 s after leaving, so it isn't used.)
        match frame.actor.as_ref().and_then(|a| a.state.as_ref()) {
            Some(a) if a.crew_role == pb::ActorCrewRole::Unspecified as i32 => Seat::Out,
            _ => Seat::Unknown,
        }
    }

    pub fn on_frame(&mut self, now: DateTime<Utc>, frame: &pb::TelemetryStreamResponse) -> Vec<Output> {
        let mut out = Vec::new();

        if let Some(state) = frame.actor.as_ref().and_then(|a| a.state.as_ref()) {
            if !state.player_name.is_empty() {
                self.player = state.player_name.clone();
            }
            if let Some(l) = state.location.as_ref().and_then(location) {
                self.location = Some(l);
            }
            if self.uec != Some(state.uec_balance) {
                self.uec = Some(state.uec_balance);
                out.push(Output::Wallet(Wallet { uec_balance: state.uec_balance, at: now }));
            }
            if let Some(c) = &state.tracked_contract {
                if self.contract_revision != Some(c.revision) {
                    self.contract_revision = Some(c.revision);
                    let details = c.details.as_ref().map(|d| Contract {
                        contract_id: d.contract_id.clone(),
                        title: d.title.clone(),
                        giver_name: d.giver_name.clone(),
                        current_objective: d.current_objective.as_ref().map(|o| o.text.clone()),
                        objectives_completed: d.objectives_completed,
                        objectives_total: d.objectives_total,
                        ends_at: d.ends_at_unix_ms.and_then(ms_to_time),
                        at: now,
                    });
                    out.push(Output::Contract { contract: details, at: now });
                }
            }
        }

        let left_game = frame
            .game
            .as_ref()
            .is_some_and(|g| g.state != pb::GameState::InGame as i32 && g.state != pb::GameState::Unspecified as i32);
        let has_event = |t: pb::game_event::GameEventType| {
            frame.events.as_ref().is_some_and(|e| e.events.iter().any(|ev| ev.r#type == t as i32))
        };
        let died = has_event(pb::game_event::GameEventType::ActorDead);
        if has_event(pb::game_event::GameEventType::ActorLeaveSeat) {
            self.leave(now);
        }

        match Self::seat(frame) {
            _ if left_game || died => self.end_now(now, &mut out),
            Seat::In(v) => self.in_vehicle(now, frame, v, &mut out),
            Seat::Out => self.leave(now),
            Seat::Unknown => {}
        }
        if let Some(o) = &mut self.open {
            if o.left_at.is_none() {
                if let Some(qt) = frame.vehicle.as_ref().and_then(|v| v.state.as_ref()).and_then(|s| s.quantum_travel.as_ref()) {
                    Self::track_quantum(now, o, qt);
                }
            }
        }
        out.extend(self.tick(now));
        out
    }

    fn in_vehicle(&mut self, now: DateTime<Utc>, frame: &pb::TelemetryStreamResponse, v: &pb::VehicleState, out: &mut Vec<Output>) {
        if let Some(o) = &mut self.open {
            if o.session.class_name == v.class_name {
                o.left_at = None;
                if o.session.start_location.is_none() {
                    o.session.start_location = self.location.clone();
                }
                return;
            }
            self.end_now(now, out);
        }
        let role = frame
            .actor
            .as_ref()
            .and_then(|a| a.state.as_ref())
            .map(|a| crew_role(a.crew_role))
            .unwrap_or_default();
        self.open = Some(Open {
            session: Session {
                id: Uuid::new_v4(),
                class_name: v.class_name.clone(),
                name: entity_name(&v.name),
                manufacturer: v.manufacturer.clone(),
                vehicle_type: vehicle_type(v.r#type),
                crew_role: role,
                game_version: self.build.version.clone(),
                channel: self.build.channel.clone(),
                started_at: now,
                ended_at: now,
                start_location: self.location.clone(),
                end_location: None,
                quantum_jumps: Vec::new(),
                vehicle_id: None,
            },
            left_at: None,
            qt_state: 0,
            qt_destination: None,
        });
    }

    fn track_quantum(now: DateTime<Utc>, o: &mut Open, qt: &pb::VehicleQuantumTravel) {
        use pb::QuantumTravelState as Q;
        if let Some(d) = &qt.destination {
            o.qt_destination = Some(loc_name(d));
        }
        if qt.state == Q::Unspecified as i32 {
            return;
        }
        if o.qt_state == Q::Traveling as i32 && qt.state != Q::Traveling as i32 {
            o.session.quantum_jumps.push(Jump { at: now, destination: o.qt_destination.take() });
        }
        o.qt_state = qt.state;
    }

    fn leave(&mut self, now: DateTime<Utc>) {
        if let Some(o) = &mut self.open {
            if o.left_at.is_none() {
                o.left_at = Some(now);
                o.session.ended_at = now;
                o.session.end_location = self.location.clone();
            }
        }
    }

    fn end_now(&mut self, now: DateTime<Utc>, out: &mut Vec<Output>) {
        self.leave(now);
        if let Some(o) = self.open.take() {
            Self::finish(o, out);
        }
    }

    fn finish(o: Open, out: &mut Vec<Output>) {
        let s = o.session;
        if s.ended_at - s.started_at >= Duration::seconds(MIN_SESSION) {
            out.push(Output::Session(s));
        }
    }

    /// Ends a session whose player has been out of the seat for longer than the grace time.
    pub fn tick(&mut self, now: DateTime<Utc>) -> Vec<Output> {
        let mut out = Vec::new();
        if self.open.as_ref().and_then(|o| o.left_at).is_some_and(|t| now - t >= Duration::seconds(GRACE)) {
            Self::finish(self.open.take().unwrap(), &mut out);
        }
        out
    }

    /// The stream ended (game closed or crashed): the session ends at the last frame.
    pub fn disconnect(&mut self, now: DateTime<Utc>) -> Vec<Output> {
        let mut out = Vec::new();
        self.end_now(now, &mut out);
        self.uec = None;
        self.contract_revision = None;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + s, 0).unwrap()
    }

    fn place(names: &[&str]) -> pb::ActorLocation {
        pb::ActorLocation {
            hierarchy: names.iter().map(|n| pb::LocationName { id: n.to_lowercase(), display_name: n.to_string() }).collect(),
            jurisdiction: None,
            armistice_zone: true,
        }
    }

    fn frame(ship: Option<&str>, at: &[&str]) -> pb::TelemetryStreamResponse {
        pb::TelemetryStreamResponse {
            vehicle: Some(pb::VehicleFrame {
                state: ship.map(|c| pb::VehicleState {
                    name: format!("{c} name"),
                    class_name: c.into(),
                    manufacturer: "Aegis".into(),
                    r#type: pb::VehicleType::Spaceship as i32,
                    ..Default::default()
                }),
            }),
            actor: Some(pb::ActorFrame {
                state: Some(pb::ActorState {
                    crew_role: if ship.is_some() { pb::ActorCrewRole::Pilot as i32 } else { 0 },
                    location: Some(place(at)),
                    uec_balance: 1000,
                    player_name: "Pilot".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn sessions(out: Vec<Output>) -> Vec<Session> {
        out.into_iter().filter_map(|o| if let Output::Session(s) = o { Some(s) } else { None }).collect()
    }

    #[test]
    fn session_from_seat_to_leaving() {
        let mut tr = Tracker::new(Build { version: "5.0.203".into(), channel: "ptu".into() });
        assert!(sessions(tr.on_frame(t(0), &frame(Some("AEGS_Gladius"), &["Stanton", "Hurston", "Lorville"]))).is_empty());
        tr.on_frame(t(600), &frame(Some("AEGS_Gladius"), &["Stanton", "ArcCorp", "Area18"]));
        assert!(sessions(tr.on_frame(t(610), &frame(None, &["Stanton", "ArcCorp", "Area18"]))).is_empty());
        let s = sessions(tr.tick(t(610 + GRACE)));
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].class_name, "AEGS_Gladius");
        assert_eq!(s[0].crew_role, "pilot");
        assert_eq!(s[0].vehicle_type, "spaceship");
        assert_eq!(s[0].ended_at, t(610));
        assert_eq!(s[0].start_location.as_ref().unwrap().display_name, "Lorville");
        assert_eq!(s[0].end_location.as_ref().unwrap().display_name, "Area18");
    }

    #[test]
    fn returning_within_grace_continues() {
        let mut tr = Tracker::default();
        tr.on_frame(t(0), &frame(Some("A"), &["S"]));
        tr.on_frame(t(100), &frame(None, &["S"]));
        tr.on_frame(t(150), &frame(Some("A"), &["S"]));
        assert!(sessions(tr.tick(t(400))).is_empty());
        let s = sessions(tr.disconnect(t(500)));
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].started_at, s[0].ended_at), (t(0), t(500)));
    }

    #[test]
    fn switching_ships_and_short_sessions() {
        let mut tr = Tracker::default();
        tr.on_frame(t(0), &frame(Some("A"), &["S"]));
        let s = sessions(tr.on_frame(t(30), &frame(Some("B"), &["S"])));
        assert!(s.is_empty(), "30 s in A is too short to log");
        let s = sessions(tr.disconnect(t(300)));
        assert_eq!(s[0].class_name, "B");
    }

    #[test]
    fn quantum_jumps_and_wallet() {
        let mut tr = Tracker::default();
        let mut f = frame(Some("A"), &["S"]);
        let out = tr.on_frame(t(0), &f);
        assert!(out.iter().any(|o| matches!(o, Output::Wallet(w) if w.uec_balance == 1000)));
        let qt = |state: pb::QuantumTravelState| pb::VehicleQuantumTravel {
            state: state as i32,
            destination: Some(pb::LocationName { id: "crusader".into(), display_name: "Crusader".into() }),
            ..Default::default()
        };
        for (s, state) in [(10, pb::QuantumTravelState::Aligning), (20, pb::QuantumTravelState::Traveling), (90, pb::QuantumTravelState::Cooldown)] {
            f.vehicle.as_mut().unwrap().state.as_mut().unwrap().quantum_travel = Some(qt(state));
            let out = tr.on_frame(t(s), &f);
            assert!(!out.iter().any(|o| matches!(o, Output::Wallet(_))), "unchanged balance is not resent");
        }
        let s = sessions(tr.disconnect(t(200)));
        assert_eq!(s[0].quantum_jumps.len(), 1);
        assert_eq!(s[0].quantum_jumps[0].at, t(90));
        assert_eq!(s[0].quantum_jumps[0].destination.as_ref().unwrap().display_name, "Crusader");
    }
}
