//! Follows the player between two answers of the game: dead reckoning from the
//! ship's heading, speed and climb.
//!
//! Only over a planet or moon: there the speed is the one over the ground. In
//! space the heading stands still, and a quantum jump has a speed of 0. What the
//! telemetry can't say adds up, a ship flying sideways most of all, so this is
//! for the way to a marker, never for a place to save.

use std::time::{Duration, Instant};

use super::geo::{self, Spot};
use crate::telemetry::pb;

/// Slower than this, a ship isn't going anywhere (m/s).
const MOVING: f64 = 5.0;
/// Faster is a glitch.
const TOO_FAST: f64 = 3000.0;
/// Without news for longer, a moving ship could be anywhere.
const GAP: Duration = Duration::from_secs(2);
/// So far, the exact position is as good as the estimate (m).
const NEAR: f64 = 100.0;

pub struct Reckoning {
    /// The position the game gave.
    fix: Spot,
    /// Where that has moved to, as of the time of `fix`: the ground turns with both.
    now: Spot,
    flown: f64,
    /// Out of reach until the game gives another position.
    lost: bool,
    /// When the ship was last heard of, and how fast it was.
    last: Option<(Instant, f64)>,
}

impl Reckoning {
    pub fn new(fix: &Spot) -> Self {
        Reckoning { fix: fix.clone(), now: fix.clone(), flown: 0.0, lost: fix.body.is_none(), last: None }
    }

    pub fn starts_at(&self, fix: &Spot) -> bool {
        self.fix == *fix
    }

    pub fn spot(&self) -> &Spot {
        &self.now
    }

    /// The spot is an estimate that still follows the player.
    pub fn estimated(&self) -> bool {
        !self.lost && self.flown > NEAR
    }

    pub fn lose(&mut self) {
        self.lost = true;
    }

    pub fn frame(&mut self, frame: &pb::TelemetryStreamResponse, now: Instant) {
        use pb::game_event::GameEventType as E;
        if self.lost {
            return;
        }
        let left_game = frame.game.as_ref().is_some_and(|g| g.state != pb::GameState::InGame as i32 && g.state != pb::GameState::Unspecified as i32);
        let moved = frame.events.as_ref().is_some_and(|e| e.events.iter().any(|e| e.r#type == E::ActorSpawn as i32 || e.r#type == E::ActorRespawn as i32));
        if left_game || moved {
            return self.lose();
        }
        let role = frame.actor.as_ref().and_then(|a| a.state.as_ref()).map(|s| s.crew_role);
        if role == Some(pb::ActorCrewRole::Unspecified as i32) {
            // On foot, or walking about in a ship that flies on.
            if self.last.take().is_some_and(|(_, speed)| speed > MOVING) {
                self.lose();
            }
            return;
        }
        let Some(ship) = frame.vehicle.as_ref().and_then(|v| v.state.as_ref()) else { return };
        if ship.quantum_travel.as_ref().is_some_and(|q| q.state == pb::QuantumTravelState::Traveling as i32) {
            return self.lose();
        }
        let Some(i) = ship.flight.as_ref().and_then(|f| f.instruments.as_ref()) else { return };
        let (speed, climb, heading) = (i.speed as f64, i.vertical_speed_indicator as f64, i.heading as f64);
        if ![speed, climb, heading].iter().all(|v| v.is_finite()) || speed.abs() > TOO_FAST {
            return;
        }
        let before = self.last.replace((now, speed));
        if speed < MOVING {
            return;
        }
        // In space it is missing, or the largest number there is.
        if !i.altitude.is_some_and(|a| (a as f64) < geo::GROUND) {
            return self.lose();
        }
        let Some((at, was)) = before else { return };
        let gap = now.duration_since(at);
        if gap > GAP {
            return self.lose();
        }
        let seconds = gap.as_secs_f64();
        let climb = climb.clamp(-speed, speed);
        let level = |v: f64| (v * v - climb * climb).max(0.0).sqrt();
        geo::advance(&mut self.now, heading, level((speed + was) / 2.0) * seconds, climb * seconds);
        self.flown += speed * seconds;
    }
}

#[cfg(test)]
mod tests {
    use super::super::geo::Way;
    use super::*;

    fn spot() -> Spot {
        let b = geo::body("Stanton2b").unwrap();
        Spot {
            system: "stanton".into(),
            body: Some(b.id.into()),
            pos: [b.center[0] + b.radius + 1000.0, b.center[1], b.center[2]],
            at: chrono::DateTime::from_timestamp(1_800_000_000, 0).unwrap(),
            game_time: None,
        }
    }

    fn flying(speed: f32, heading: f32, climb: f32) -> pb::TelemetryStreamResponse {
        let instruments =
            pb::VehicleFlightInstruments { speed, heading, vertical_speed_indicator: climb, altitude: Some(1000.0), ..Default::default() };
        pb::TelemetryStreamResponse {
            vehicle: Some(pb::VehicleFrame {
                state: Some(pb::VehicleState {
                    flight: Some(pb::VehicleFlight { instruments: Some(instruments), ..Default::default() }),
                    ..Default::default()
                }),
            }),
            actor: Some(pb::ActorFrame {
                state: Some(pb::ActorState { crew_role: pb::ActorCrewRole::Pilot as i32, ..Default::default() }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    fn on_foot() -> pb::TelemetryStreamResponse {
        let mut f = flying(0.0, 0.0, 0.0);
        f.vehicle = None;
        f.actor.as_mut().unwrap().state.as_mut().unwrap().crew_role = 0;
        f
    }
    fn instruments(f: &mut pb::TelemetryStreamResponse) -> &mut pb::VehicleFlightInstruments {
        f.vehicle.as_mut().unwrap().state.as_mut().unwrap().flight.as_mut().unwrap().instruments.as_mut().unwrap()
    }

    /// `seconds` of the same frame, 20 a second.
    fn fly(r: &mut Reckoning, clock: &mut Instant, frame: &pb::TelemetryStreamResponse, seconds: u32) {
        for _ in 0..seconds * 20 {
            *clock += Duration::from_millis(50);
            r.frame(frame, *clock);
        }
    }

    #[test]
    fn follows_a_flight() {
        let (mut r, mut t) = (Reckoning::new(&spot()), Instant::now());
        assert!(!r.estimated());
        fly(&mut r, &mut t, &flying(200.0, 90.0, 0.0), 100);
        assert!(r.estimated());
        // The marker is where the flight began: back west.
        let Way::Ground { distance, bearing, up } = geo::way(r.spot(), &spot()) else { panic!() };
        assert!((distance - 19_990.0).abs() < 100.0, "{distance}");
        assert!((bearing.unwrap() - 270.0).abs() < 0.1 && up.abs() < 1.0, "{bearing:?} {up}");

        // 30 up for 50 across.
        let mut r = Reckoning::new(&spot());
        fly(&mut r, &mut t, &flying(50.0, 0.0, 30.0), 100);
        let Way::Ground { distance, bearing, up } = geo::way(r.spot(), &spot()) else { panic!() };
        // 3998 m flown, on average 1500 m higher than where the distance is measured.
        let expected = 3998.0 * (1.0 - 1500.0 / 297_667.0);
        assert!((distance - expected).abs() < 2.0 && (up + 3000.0).abs() < 5.0, "{distance} {up}");
        assert!((bearing.unwrap() - 180.0).abs() < 0.1);
    }

    #[test]
    fn a_round_trip_ends_where_it_began() {
        let (mut r, mut t) = (Reckoning::new(&spot()), Instant::now());
        for heading in [0.0, 90.0, 180.0, 270.0] {
            fly(&mut r, &mut t, &flying(150.0, heading, 0.0), 60);
        }
        let Way::There { distance } = geo::way(r.spot(), &spot()) else { panic!("{:?}", geo::way(r.spot(), &spot())) };
        assert!(distance < 50.0, "{distance}");
    }

    #[test]
    fn a_landed_ship_stays_where_it_is() {
        let (mut r, mut t) = (Reckoning::new(&spot()), Instant::now());
        let mut landed = flying(0.1, 55.0, -0.1);
        instruments(&mut landed).altitude = None;
        fly(&mut r, &mut t, &landed, 60);
        fly(&mut r, &mut t, &on_foot(), 60);
        assert_eq!(r.spot(), &spot());
        // Off again after the walk.
        fly(&mut r, &mut t, &flying(100.0, 0.0, 0.0), 10);
        assert!(r.estimated());
    }

    #[test]
    fn says_so_when_it_cannot_follow() {
        let lost = |f: pb::TelemetryStreamResponse| {
            let (mut r, mut t) = (Reckoning::new(&spot()), Instant::now());
            fly(&mut r, &mut t, &flying(200.0, 90.0, 0.0), 10);
            assert!(r.estimated());
            fly(&mut r, &mut t, &f, 1);
            !r.estimated()
        };
        let mut jump = flying(0.0, 90.0, 0.0);
        jump.vehicle.as_mut().unwrap().state.as_mut().unwrap().quantum_travel =
            Some(pb::VehicleQuantumTravel { state: pb::QuantumTravelState::Traveling as i32, ..Default::default() });
        assert!(lost(jump));
        for altitude in [None, Some(f32::MAX)] {
            let mut space = flying(200.0, 90.0, 0.0);
            instruments(&mut space).altitude = altitude;
            assert!(lost(space));
        }
        // Out of the seat while the ship flies on.
        assert!(lost(on_foot()));
        assert!(!lost(flying(200.0, 90.0, 0.0)));

        let (mut r, mut t) = (Reckoning::new(&spot()), Instant::now());
        fly(&mut r, &mut t, &flying(200.0, 90.0, 0.0), 10);
        r.frame(&flying(200.0, 90.0, 0.0), t + GAP * 2);
        assert!(!r.estimated());
        // Nor from a position in space.
        let mut r = Reckoning::new(&Spot { body: None, ..spot() });
        fly(&mut r, &mut t, &flying(200.0, 90.0, 0.0), 10);
        assert!(!r.estimated());
    }

    #[test]
    fn broken_numbers_move_nothing() {
        let (mut r, mut t) = (Reckoning::new(&spot()), Instant::now());
        for f in [flying(f32::NAN, 0.0, 0.0), flying(200.0, f32::INFINITY, 0.0), flying(f32::MAX, 0.0, 0.0)] {
            fly(&mut r, &mut t, &f, 2);
        }
        assert_eq!(r.spot(), &spot());
    }
}
