//! Notices when the player gets up from the pilot seat of a ship.
//!
//! The crew role goes at once, the seat's name about five seconds later, when
//! the player stands. Only then is the ship left behind.

use std::time::{Duration, Instant};

use crate::session::entity_name;
use crate::telemetry::pb;

/// Up by then, should the seat's name stay.
const RISES: Duration = Duration::from_secs(10);

#[derive(Clone, PartialEq, Debug)]
pub struct Ship {
    pub class_name: String,
    pub name: String,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Seat {
    /// Not in the pilot seat, and not just out of it either.
    #[default]
    Elsewhere,
    Pilot {
        jumping: bool,
    },
    Rising(Instant),
    /// Up, and nothing has happened to the player since.
    Up,
}

#[derive(Default)]
pub struct Chair {
    seat: Seat,
    /// The last ship the player flew.
    ship: Option<Ship>,
}

/// "Anvil Asgard" as it is; "ANVL_Carrack_969296906134", as 4.10 has it, as "Carrack".
fn ship_name(v: &pb::VehicleState) -> String {
    let name = entity_name(v.name.trim());
    if !name.is_empty() && !name.contains('_') {
        return name;
    }
    let maker = |m: &str| (3..=5).contains(&m.len()) && m.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    match v.class_name.split_once('_') {
        Some((m, rest)) if maker(m) => rest.replace('_', " "),
        _ => v.class_name.replace('_', " "),
    }
}

impl Chair {
    pub fn ship(&self) -> Option<&Ship> {
        self.ship.as_ref()
    }

    /// The player got up and has neither sat down again nor died.
    #[cfg(any(windows, test))]
    pub fn up(&self) -> bool {
        self.seat == Seat::Up
    }

    /// Nothing is known about the player any more.
    pub fn lost(&mut self) {
        self.seat = Seat::Elsewhere;
    }

    /// Whether the player has just got up.
    pub fn frame(&mut self, frame: &pb::TelemetryStreamResponse, now: Instant) -> bool {
        use pb::game_event::GameEventType as E;
        let left_game = frame.game.as_ref().is_some_and(|g| g.state != pb::GameState::InGame as i32 && g.state != pb::GameState::Unspecified as i32);
        let fell = frame.events.as_ref().is_some_and(|e| {
            e.events.iter().any(|e| [E::ActorDead, E::ActorDowned, E::ActorSpawn, E::ActorRespawn].iter().any(|t| *t as i32 == e.r#type))
        });
        let actor = frame.actor.as_ref();
        let dead = actor.and_then(|a| a.vitals.as_ref()).and_then(|v| v.health.as_ref()).is_some_and(|h| h.current <= 0.0);
        if left_game || fell || dead {
            self.lost();
            return false;
        }
        let Some(state) = actor.and_then(|a| a.state.as_ref()) else { return false };
        let vehicle = frame.vehicle.as_ref().and_then(|v| v.state.as_ref()).filter(|v| !v.class_name.is_empty());
        if state.crew_role == pb::ActorCrewRole::Pilot as i32 {
            let Some(v) = vehicle else { return false };
            if v.r#type != pb::VehicleType::Spaceship as i32 {
                self.lost();
                return false;
            }
            if self.ship.as_ref().is_none_or(|s| s.class_name != v.class_name) {
                self.ship = Some(Ship { class_name: v.class_name.clone(), name: ship_name(v) });
            }
            let jumping = v.quantum_travel.as_ref().is_some_and(|q| q.state == pb::QuantumTravelState::Traveling as i32);
            self.seat = Seat::Pilot { jumping };
            return false;
        }
        if state.crew_role != pb::ActorCrewRole::Unspecified as i32 {
            // A turret or another seat.
            self.lost();
            return false;
        }
        match self.seat {
            // The ship doesn't stay here.
            Seat::Pilot { jumping: true } => self.lost(),
            Seat::Pilot { jumping: false } => self.seat = Seat::Rising(now),
            _ => {}
        }
        match self.seat {
            Seat::Rising(since) if state.seat_name.is_empty() || now.duration_since(since) >= RISES => {
                self.seat = Seat::Up;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pb::{ActorCrewRole as Role, VehicleType as Type};

    fn frame(role: Role, seat: &str, vehicle: Option<Type>) -> pb::TelemetryStreamResponse {
        pb::TelemetryStreamResponse {
            vehicle: vehicle.map(|t| pb::VehicleFrame {
                state: Some(pb::VehicleState { name: "Anvil Asgard".into(), class_name: "ANVL_Asgard".into(), r#type: t as i32, ..Default::default() }),
            }),
            actor: Some(pb::ActorFrame {
                state: Some(pb::ActorState { crew_role: role as i32, seat_name: seat.into(), ..Default::default() }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    fn flying() -> pb::TelemetryStreamResponse {
        frame(Role::Pilot, "Pilot Seat", Some(Type::Spaceship))
    }
    fn rising() -> pb::TelemetryStreamResponse {
        frame(Role::Unspecified, "Pilot Seat", None)
    }
    fn standing() -> pb::TelemetryStreamResponse {
        frame(Role::Unspecified, "", None)
    }
    /// How often the player got up.
    fn count(frames: &[pb::TelemetryStreamResponse]) -> (usize, Chair) {
        let (mut chair, now) = (Chair::default(), Instant::now());
        let n = frames.iter().filter(|f| chair.frame(f, now)).count();
        (n, chair)
    }
    fn with_event(mut f: pb::TelemetryStreamResponse, e: pb::game_event::GameEventType) -> pb::TelemetryStreamResponse {
        f.events = Some(pb::EventsFrame { events: vec![pb::GameEvent { r#type: e as i32 }] });
        f
    }

    #[test]
    fn says_it_once_when_the_player_stands() {
        let (n, chair) = count(&[standing(), rising(), flying(), rising()]);
        assert!(n == 0 && !chair.up());
        let (n, chair) = count(&[flying(), rising(), standing(), standing()]);
        assert!(n == 1 && chair.up());
        assert_eq!(chair.ship(), Some(&Ship { class_name: "ANVL_Asgard".into(), name: "Anvil Asgard".into() }));
        let (n, chair) = count(&[flying(), standing(), rising(), flying()]);
        assert!(n == 1 && !chair.up());
    }

    #[test]
    fn a_name_that_stays_does_not_hold_it_up() {
        let (mut chair, now) = (Chair::default(), Instant::now());
        chair.frame(&flying(), now);
        assert!(!chair.frame(&rising(), now));
        assert!(chair.frame(&rising(), now + RISES));
    }

    #[test]
    fn other_ways_out_of_the_seat_do_not_count() {
        use pb::game_event::GameEventType as E;
        // Into a turret, dead, back in the menu.
        assert_eq!(count(&[flying(), frame(Role::Gunner, "Turret", Some(Type::Spaceship)), standing()]).0, 0);
        assert_eq!(count(&[flying(), with_event(rising(), E::ActorDead), standing()]).0, 0);
        let mut menu = standing();
        menu.game = Some(pb::GameFrame { state: pb::GameState::FrontEnd as i32, ..Default::default() });
        assert_eq!(count(&[flying(), menu, standing()]).0, 0);
        // The body stays in the seat for a moment.
        let mut body = flying();
        body.actor.as_mut().unwrap().vitals = Some(pb::ActorVitals { health: Some(pb::Gauge { current: 0.0, max: 100.0 }), ..Default::default() });
        assert_eq!(count(&[flying(), body, standing()]).0, 0);
        // A ship in quantum travel goes on.
        let mut jump = flying();
        jump.vehicle.as_mut().unwrap().state.as_mut().unwrap().quantum_travel =
            Some(pb::VehicleQuantumTravel { state: pb::QuantumTravelState::Traveling as i32, ..Default::default() });
        assert_eq!(count(&[jump, standing()]).0, 0);
    }

    #[test]
    fn only_a_ship_the_player_flies_is_theirs() {
        assert!(count(&[frame(Role::Gunner, "Turret", Some(Type::Spaceship)), standing()]).1.ship().is_none());
        assert!(count(&[frame(Role::Pilot, "Driver", Some(Type::Ground)), standing()]).1.ship().is_none());
    }

    #[test]
    fn names_a_ship() {
        let name = |name: &str, class: &str| ship_name(&pb::VehicleState { name: name.into(), class_name: class.into(), ..Default::default() });
        assert_eq!(name("Anvil Asgard", "ANVL_Asgard"), "Anvil Asgard");
        assert_eq!(name("ANVL_Carrack_969296906134", "ANVL_Carrack"), "Carrack");
        assert_eq!(name("", "MISC_Prospector_Mining"), "Prospector Mining");
    }
}
