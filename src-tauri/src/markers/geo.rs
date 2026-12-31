//! Where a marker is, seen from the player.
//!
//! `/showlocation` answers in metres in the system's frame. Planets and moons
//! stand still in it but turn, so a spot on the ground has other coordinates
//! every second. Knowing how fast the body turns is enough to follow a spot
//! from the time it was marked; the angle at any one time isn't needed.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{bodies::BODIES, Body};

pub type Vec3 = [f64; 3];

/// Up to this height over a body, a position turns with it.
pub const GROUND: f64 = 100_000.0;
/// Closer than this, the player has arrived. The ground of a planet moves up to
/// 700 m a second, so a clock 0.2 s off is 140 m on its own.
const THERE: f64 = 150.0;
/// The game's clock runs this much faster than ours (measured on 5.0.205).
const GAME_CLOCK: f64 = 6.0;
/// How far the two clocks may be apart before the game's is not trusted.
const CLOCKS_APART: f64 = 3600.0;

/// A position and when it was taken.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    /// "stanton", "pyro" or "nyx".
    pub system: String,
    /// The planet or moon it turns with; `None` in space.
    pub body: Option<String>,
    /// Metres in the system's frame, at `at`.
    pub pos: Vec3,
    pub at: DateTime<Utc>,
    /// The game's own clock at `at`, in milliseconds.
    #[serde(default)]
    pub game_time: Option<i64>,
}

impl Spot {
    /// The same one, written down elsewhere: Fleetyards keeps the time to the
    /// millisecond, and a float can lose its last bit on the way through JSON.
    pub fn same(&self, other: &Spot) -> bool {
        self.system == other.system
            && (self.at - other.at).num_milliseconds().abs() <= 1
            && self.pos.iter().zip(other.pos).all(|(a, b)| (a - b).abs() < 0.01)
    }
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

pub fn body(id: &str) -> Option<&'static Body> {
    BODIES.iter().find(|b| b.id == id)
}

fn height(b: &Body, pos: Vec3) -> f64 {
    length(sub(pos, b.center)) - b.radius
}

/// The body whose ground is near `pos`, in `system` or in any.
pub fn body_at(system: Option<&str>, pos: Vec3) -> Option<&'static Body> {
    BODIES
        .iter()
        .filter(|b| system.is_none_or(|s| s == b.system))
        // Nobody is far below the ground: that would be another system's coordinates.
        .filter(|b| (-0.1 * b.radius..GROUND).contains(&height(b, pos)))
        .min_by(|a, b| height(a, pos).total_cmp(&height(b, pos)))
}

/// The numbers after `x:`, `y:` and `z:` in what `/showlocation` puts on the clipboard.
pub fn parse(text: &str) -> Option<Vec3> {
    // Anything longer is something else the user copied.
    if text.len() > 400 {
        return None;
    }
    let text = text.to_ascii_lowercase();
    let rest = &text[text.find("coordinates")?..];
    let mut pos = [0.0; 3];
    for (value, axis) in pos.iter_mut().zip(["x:", "y:", "z:"]) {
        let number = rest[rest.find(axis)? + 2..].trim_start();
        let end = number.find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e'))).unwrap_or(number.len());
        *value = number[..end].parse().ok().filter(|v: &f64| v.is_finite())?;
    }
    Some(pos)
}

/// Seconds from `a` to `b`, by the game's clock if both know it.
fn seconds(a: &Spot, b: &Spot) -> f64 {
    let ours = (b.at - a.at).num_milliseconds() as f64 / 1000.0;
    match (a.game_time, b.game_time) {
        (Some(x), Some(y)) => {
            let game = (y - x) as f64 / 1000.0 / GAME_CLOCK;
            if (game - ours).abs() < CLOCKS_APART { game } else { ours }
        }
        _ => ours,
    }
}

/// Where `spot` is at the time of `when`, in the system's frame.
fn moved(spot: &Spot, when: &Spot) -> Vec3 {
    let Some(b) = spot.body.as_deref().and_then(body).filter(|b| b.hours > 0.0) else { return spot.pos };
    let angle = (seconds(spot, when) / (b.hours * 3600.0)).fract() * std::f64::consts::TAU;
    let [x, y, z] = sub(spot.pos, b.center);
    let (sin, cos) = angle.sin_cos();
    [b.center[0] + x * cos - y * sin, b.center[1] + x * sin + y * cos, b.center[2] + z]
}

/// Up, north and east at `a`, relative to the body's centre; `None` at a pole.
fn compass(a: Vec3) -> Option<[Vec3; 3]> {
    let up = a.map(|v| v / length(a));
    let east = [-up[1], up[0], 0.0];
    let flat = length(east);
    if flat < 1e-9 {
        return None;
    }
    let east = east.map(|v| v / flat);
    let north = [-up[2] * east[1], up[2] * east[0], up[0] * east[1] - up[1] * east[0]];
    Some([up, north, east])
}

/// Moves a spot over the ground: `run` metres on the compass course `heading`, and `rise` up.
pub fn advance(spot: &mut Spot, heading: f64, run: f64, rise: f64) {
    let Some(b) = spot.body.as_deref().and_then(body) else { return };
    let from = sub(spot.pos, b.center);
    let Some([up, north, east]) = compass(from) else { return };
    let (east_part, north_part) = heading.to_radians().sin_cos();
    let radius = length(from);
    let (sin, cos) = (run / radius).sin_cos();
    for i in 0..3 {
        let ahead = north[i] * north_part + east[i] * east_part;
        spot.pos[i] = b.center[i] + (up[i] * cos + ahead * sin) * (radius + rise);
    }
}

/// The compass course from `a` to `b` around the centre they are relative to.
/// `None` where every way is the same: at a pole, or on the spot.
fn bearing(a: Vec3, b: Vec3) -> Option<f64> {
    let [_, north, east] = compass(a)?;
    let (e, n) = (dot(b, east), dot(b, north));
    (e.hypot(n) > 1e-6).then(|| (e.atan2(n).to_degrees() + 360.0) % 360.0)
}

/// The way to a marker from where the player was last located.
#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase", tag = "step")]
pub enum Way {
    /// In another system.
    System { system: String },
    /// On or near another planet or moon.
    Body { body: String, distance: f64 },
    /// On the same one: over the ground, with the course and how much higher it is.
    Ground { distance: f64, bearing: Option<f64>, up: f64 },
    /// In space.
    Space { distance: f64 },
    There { distance: f64 },
}

pub fn way(from: &Spot, to: &Spot) -> Way {
    if from.system != to.system {
        return Way::System { system: to.system.clone() };
    }
    let target = moved(to, from);
    let straight = length(sub(target, from.pos));
    if straight < THERE {
        return Way::There { distance: straight };
    }
    match to.body.as_deref().and_then(body) {
        Some(b) if from.body == to.body => {
            let (a, t) = (sub(from.pos, b.center), sub(target, b.center));
            let (ra, rt) = (length(a), length(t));
            let cross = [a[1] * t[2] - a[2] * t[1], a[2] * t[0] - a[0] * t[2], a[0] * t[1] - a[1] * t[0]];
            let angle = length(cross).atan2(dot(a, t));
            Way::Ground { distance: angle * ra.min(rt), bearing: bearing(a, t), up: rt - ra }
        }
        Some(b) => Way::Body { body: b.name.into(), distance: straight },
        None => Way::Space { distance: straight },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(s: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + s, 0).unwrap()
    }

    /// A spot over Daymar by latitude, longitude and height, `s` seconds in.
    fn daymar(lat: f64, lon: f64, up: f64, s: i64) -> Spot {
        let b = body("Stanton2b").unwrap();
        let (lat, lon, r) = (lat.to_radians(), lon.to_radians(), b.radius + up);
        let pos = [b.center[0] + r * lat.cos() * lon.cos(), b.center[1] + r * lat.cos() * lon.sin(), b.center[2] + r * lat.sin()];
        Spot { system: "stanton".into(), body: Some(b.id.into()), pos, at: time(s), game_time: None }
    }

    fn ground(w: Way) -> (f64, f64, f64) {
        let Way::Ground { distance, bearing, up } = w else { panic!("{w:?}") };
        (distance, bearing.unwrap(), up)
    }

    #[test]
    fn reads_the_games_answer() {
        let text = "Coordinates: x:-18930539540.123 y:-2610158765.5 z:295.25";
        assert_eq!(parse(text), Some([-18930539540.123, -2610158765.5, 295.25]));
        assert_eq!(parse("Coordinates: x: 1 y: -2.5 z: 3\n"), Some([1.0, -2.5, 3.0]));
        for other in ["", "/showlocation", "x:1 y:2 z:3", "Coordinates: x:1 y:2", "Coordinates: x:a y:2 z:3", "coordinates é x:1 y:- z:3"] {
            assert_eq!(parse(other), None, "{other}");
        }
        assert_eq!(parse(&format!("{text}{}", " ".repeat(400))), None);
    }

    #[test]
    fn courses_follow_the_compass() {
        let degree = std::f64::consts::PI / 180.0 * 295_167.0;
        for (lat, lon, course) in [(1.0, 0.0, 0.0), (0.0, 1.0, 90.0), (-1.0, 0.0, 180.0), (0.0, -1.0, 270.0)] {
            let (d, b, up) = ground(way(&daymar(0.0, 0.0, 0.0, 0), &daymar(lat, lon, 500.0, 0)));
            assert!((d - degree).abs() < 1.0, "{d}");
            assert!((b - course).abs() < 0.01 || (b - course).abs() > 359.99, "{b} is not {course}");
            assert!((up - 500.0).abs() < 0.01, "{up}");
        }
        // Not only at the equator, where a mixed-up axis can go unnoticed.
        let (_, b, _) = ground(way(&daymar(50.0, 120.0, 0.0, 0), &daymar(51.0, 120.0, 0.0, 0)));
        assert!(b < 0.01 || b > 359.99, "{b}");
        let (_, b, _) = ground(way(&daymar(50.0, 120.0, 0.0, 0), &daymar(50.0, 120.1, 0.0, 0)));
        assert!((b - 90.0).abs() < 0.1, "{b}");
    }

    #[test]
    fn a_marker_turns_with_its_moon() {
        // 2.48 hours are a day: the spot at longitude 10 is at 100 a quarter of one later.
        let quarter = 2232;
        let marked = daymar(20.0, 10.0, 0.0, 0);
        assert!(matches!(way(&daymar(20.0, 100.0, 0.0, quarter), &marked), Way::There { distance } if distance < 0.01));
        // Also many days on, and for a marker newer than the last fix.
        assert!(matches!(way(&daymar(20.0, 100.0, 0.0, quarter + 8928 * 200), &marked), Way::There { distance } if distance < 0.1));
        assert!(matches!(way(&daymar(20.0, -80.0, 0.0, -quarter), &marked), Way::There { distance } if distance < 0.01));
        // Standing still in space is not standing still on the ground.
        assert!(matches!(way(&daymar(20.0, 10.0, 0.0, quarter), &marked), Way::Ground { .. }));
    }

    #[test]
    fn the_games_clock_wins_unless_it_was_reset() {
        let (mut a, mut b) = (daymar(0.0, 0.0, 0.0, 0), daymar(0.0, 0.0, 0.0, 100));
        assert_eq!(seconds(&a, &b), 100.0);
        (a.game_time, b.game_time) = (Some(32_000_000_000_000), Some(32_000_000_000_000 + 101 * 6000));
        assert_eq!(seconds(&a, &b), 101.0);
        b.game_time = Some(5);
        assert_eq!(seconds(&a, &b), 100.0);
    }

    #[test]
    fn finds_the_body_under_the_player() {
        assert_eq!(body_at(Some("stanton"), daymar(5.0, 5.0, 90_000.0, 0).pos).unwrap().name, "Daymar");
        assert!(body_at(Some("stanton"), daymar(5.0, 5.0, 110_000.0, 0).pos).is_none());
        assert!(body_at(Some("pyro"), daymar(5.0, 5.0, 0.0, 0).pos).is_none());
        // The table's own sanity: no two bodies share their ground.
        for b in BODIES {
            let on = [b.center[0], b.center[1], b.center[2] + b.radius];
            assert_eq!(body_at(None, on).unwrap().id, b.id);
        }
    }

    #[test]
    fn says_what_to_reach_first() {
        let here = daymar(0.0, 0.0, 0.0, 0);
        let space = Spot { body: None, pos: [0.0, 4e9, 0.0], ..here.clone() };
        assert!(matches!(way(&space, &here), Way::Body { body, .. } if body == "Daymar"));
        assert!(matches!(way(&here, &space), Way::Space { .. }));
        let pyro = Spot { system: "pyro".into(), ..space.clone() };
        assert_eq!(way(&here, &pyro), Way::System { system: "pyro".into() });
        assert!(matches!(way(&space, &space), Way::There { .. }));
    }
}
