//! The player's injuries, from the game's `Game.log`: the telemetry has none.
//! The game notes an injury when it happens ("Minor Injury Detected - Torso -
//! Tier 3 Treatment Required") but not when it is treated, so an injury holds
//! until the player dies or a new game starts, and shows how old it is.
//!
//! The same lines say what the player wears, see [`crate::outfit`].
//!
//! Only the dashboard shows the injuries. Nothing here is uploaded.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::outfit::{Piece, Worn};

/// How often the log is read for new lines.
const POLL: Duration = Duration::from_secs(1);
/// At most this much of the log is read in one go.
const CHUNK: u64 = 1 << 20;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Injury {
    /// head, torso, left_arm, right_arm, left_leg or right_leg.
    pub part: &'static str,
    /// minor, moderate or severe, as the game says.
    pub severity: String,
    /// The medical tier that can treat it: 1 the best, 3 a med pen.
    pub tier: u8,
    pub at: DateTime<Utc>,
}

#[derive(Default)]
struct State {
    injuries: BTreeMap<&'static str, Injury>,
    worn: Worn,
    log: Option<PathBuf>,
    /// How far the log is read. None: not opened yet.
    read: Option<u64>,
    /// The log was looked for and wasn't there yet: once there, it is all new.
    missed: bool,
    /// The start of a line that the last read cut off.
    rest: String,
    version: u64,
}

static STATE: Mutex<State> = Mutex::new(State {
    injuries: BTreeMap::new(),
    worn: Worn::new(),
    log: None,
    read: None,
    missed: false,
    rest: String::new(),
    version: 0,
});

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

impl State {
    fn clear(&mut self) {
        if !self.injuries.is_empty() {
            self.injuries.clear();
            self.version += 1;
        }
    }

    fn add(&mut self, injury: Injury) {
        if self.injuries.get(injury.part) != Some(&injury) {
            self.injuries.insert(injury.part, injury);
            self.version += 1;
        }
    }
}

const PARTS: [(&str, &str); 6] = [
    ("head", "head"),
    ("torso", "torso"),
    ("left arm", "left_arm"),
    ("right arm", "right_arm"),
    ("left leg", "left_leg"),
    ("right leg", "right_leg"),
];

/// An injury from a line of the log, if it notes one. Each is logged several
/// times; only the line that adds the notification counts.
fn parse(line: &str) -> Option<Injury> {
    if !line.contains("<SHUDEvent_OnNotification> Added notification") {
        return None;
    }
    let at = line.strip_prefix('<')?.split_once('>')?.0;
    let at = DateTime::parse_from_rfc3339(at).ok()?.with_timezone(&Utc);
    let text = line.split_once("Added notification \"")?.1;
    let (severity, rest) = text.split_once(" Injury Detected - ")?;
    let (part, rest) = rest.split_once(" - Tier ")?;
    let tier = rest.chars().next()?.to_digit(10)? as u8;
    let part = PARTS.iter().find(|(name, _)| part.eq_ignore_ascii_case(name))?.1;
    let severity = severity.to_ascii_lowercase();
    let severity = ["minor", "moderate", "severe"].contains(&severity.as_str()).then_some(severity)?;
    Some(Injury { part, severity, tier, at })
}

/// Where the running game writes its log; None while there is no game.
/// `exe` is `<install>/<CHANNEL>/Bin64/StarCitizen.exe`.
pub fn game(exe: Option<&Path>) {
    // FY_OVERLAY_GAME_LOG reads that file instead, for scripts/mock-game.
    let log = match std::env::var_os("FY_OVERLAY_GAME_LOG").filter(|v| !v.is_empty()) {
        Some(path) => Some(PathBuf::from(path)),
        None => exe.and_then(|e| e.parent()?.parent().map(|channel| crate::telemetry::resolve(channel, "Game.log"))),
    };
    crate::missions::game(log.as_deref());
    with(|s| {
        if s.log != log {
            s.log = log;
            s.read = None;
            s.missed = false;
            s.rest.clear();
            s.clear();
            s.worn.clear();
        }
    });
}

/// The running game's `<install>/<CHANNEL>`.
pub fn channel_dir() -> Option<PathBuf> {
    with(|s| s.log.as_ref()?.parent().map(Path::to_path_buf))
}

/// The player died: their injuries are gone with them.
pub fn died() {
    with(State::clear);
}

/// The injuries, and a number that changes with them.
pub fn current() -> (u64, Vec<Injury>) {
    with(|s| (s.version, s.injuries.values().cloned().collect()))
}

/// What the player wears, and a number that changes with it.
pub fn worn() -> (u64, Vec<Piece>) {
    with(|s| s.worn.current())
}

/// Whether the player's helmet is on; `None` if that isn't known.
pub fn helmet() -> Option<bool> {
    with(|s| s.worn.helmet())
}

/// Reads what the game added to its log since the last time.
fn poll() {
    let Some(log) = with(|s| s.log.clone()) else { return };
    let Ok(mut file) = File::open(&log) else {
        with(|s| s.missed |= s.read.is_none());
        return;
    };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return };
    let start = with(|s| match s.read {
        // The game started while the dashboard was open: its log is all new.
        None if s.missed => Some(0),
        // The overlay started during a game: what happened before is unknown, so
        // injuries count from now. Deaths in between are not in the log. What the
        // player wears is, so that is read from the start.
        None => {
            s.worn.clear();
            s.read = Some(s.worn.catch_up(BufReader::new(&file)));
            None
        }
        // A new game writes a new log.
        Some(read) if read > len => {
            s.rest.clear();
            s.clear();
            s.worn.clear();
            Some(0)
        }
        Some(read) => Some(read),
    });
    let Some(start) = start.filter(|&at| at < len) else { return };
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(start)).is_err() || file.take(CHUNK).read_to_end(&mut bytes).is_err() {
        return;
    }
    let text = String::from_utf8_lossy(&bytes);
    with(|s| {
        s.read = Some(start + bytes.len() as u64);
        let mut text = std::mem::take(&mut s.rest) + &text;
        let cut = text.rfind('\n').map_or(0, |i| i + 1);
        s.rest = text.split_off(cut);
        for line in text.lines() {
            s.worn.line(line);
            if let Some(injury) = parse(line) {
                s.add(injury);
            }
        }
    });
}

pub fn start() {
    tauri::async_runtime::spawn(async {
        let mut tick = tokio::time::interval(POLL);
        loop {
            tick.tick().await;
            // For the dashboard, and the HUD's warning of a missing helmet.
            if crate::dashboard::busy() || (crate::vitals::shown() && crate::vitals::game()) {
                tauri::async_runtime::spawn_blocking(poll).await.ok();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"<2026-12-28T15:43:19.752Z> [Notice] <SHUDEvent_OnNotification> Added notification "Moderate Injury Detected - Left arm - Tier 2 Treatment Required : " [54] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]"#;

    #[test]
    fn reads_an_injury_once() {
        let injury = parse(LINE).unwrap();
        assert_eq!((injury.part, injury.severity.as_str(), injury.tier), ("left_arm", "moderate", 2));
        assert_eq!(injury.at.to_rfc3339(), "2026-12-28T15:43:19.752+00:00");
        // The same notification, logged again.
        assert_eq!(parse(r#"<2026-12-28T15:43:19.757Z> [Notice] <UpdateNotificationItem> Notification "Moderate Injury Detected - Left arm - Tier 2 Treatment Required : " [54], Action: Next"#), None);
        assert_eq!(parse(r#"<2026-12-28T15:43:19.752Z>    "Moderate Injury Detected - Left arm - Tier 2 Treatment Required : " [54]"#), None);
    }

    #[test]
    fn ignores_what_it_does_not_know() {
        assert_eq!(parse(&LINE.replace("Left arm", "Tail")), None);
        assert_eq!(parse(&LINE.replace("Moderate", "Odd")), None);
        assert_eq!(parse(&LINE.replace("Injury Detected", "Quantum Drive Ready")), None);
    }

    #[test]
    fn a_part_keeps_its_latest_injury() {
        let mut s = State::default();
        let first = parse(LINE).unwrap();
        s.add(first.clone());
        s.add(first.clone());
        assert_eq!(s.version, 1);
        s.add(Injury { tier: 3, severity: "minor".into(), ..first });
        assert_eq!((s.injuries.len(), s.injuries["left_arm"].tier, s.version), (1, 3, 2));
        s.clear();
        assert!(s.injuries.is_empty());
    }
}
