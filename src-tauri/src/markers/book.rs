//! The saved markers, and the codes to share one.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::geo::{self, Spot};

const MAX_MARKERS: usize = 500;
const MAX_NAME: usize = 60;
const MAX_NOTE: usize = 200;
const PREFIX: &str = "FYM1-";
/// Long enough for the longest name and note, and nothing beyond.
const MAX_CODE: usize = 4000;
const SYSTEMS: [&str; 3] = ["stanton", "pyro", "nyx"];
const KINDS: [&str; 8] = ["spot", "ship", "cave", "outpost", "wreck", "resource", "danger", "meeting"];

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    /// One of [`KINDS`].
    pub kind: String,
    /// What the game called the place when it was marked.
    #[serde(default)]
    pub near: Option<String>,
    /// Came from somebody else's code.
    #[serde(default)]
    pub shared: bool,
    pub spot: Spot,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Book {
    /// Newest first.
    pub markers: Vec<Marker>,
    /// The marker the HUD guides to.
    pub guiding: Option<String>,
}

/// One line without control characters, at most `max` characters long.
fn clean(text: &str, max: usize) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

fn kind(kind: &str) -> String {
    if KINDS.contains(&kind) { kind } else { KINDS[0] }.to_string()
}

impl Book {
    fn find(&mut self, id: &str) -> Result<&mut Marker, String> {
        self.markers.iter_mut().find(|m| m.id == id).ok_or_else(|| "This marker is gone.".to_string())
    }

    fn insert(&mut self, marker: Marker) -> Result<(), String> {
        if self.markers.len() >= MAX_MARKERS {
            return Err(format!("You have {MAX_MARKERS} markers, the most there can be. Remove some first."));
        }
        self.markers.insert(0, marker);
        Ok(())
    }

    pub fn add(&mut self, spot: Spot, near: Option<String>) -> Result<(), String> {
        let near = near.map(|n| clean(&n, MAX_NAME)).filter(|n| !n.is_empty());
        let place = near.clone().or_else(|| spot.body.as_deref().and_then(geo::body).map(|b| b.name.to_string()));
        let name = place.unwrap_or_else(|| "Marker in space".into());
        self.insert(Marker { id: uuid::Uuid::new_v4().to_string(), name, note: String::new(), kind: kind(""), near, shared: false, spot })
    }

    /// A position somebody sent; returns the new marker's id.
    pub fn receive(&mut self, name: &str, note: &str, near: Option<String>, spot: Spot, now: DateTime<Utc>) -> Result<String, String> {
        if !exists(&spot, now) {
            return Err("This position doesn't exist.".into());
        }
        let id = uuid::Uuid::new_v4().to_string();
        let name = Some(clean(name, MAX_NAME)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Beacon".into());
        let near = near.map(|n| clean(&n, MAX_NAME)).filter(|n| !n.is_empty());
        self.insert(Marker { id: id.clone(), name, note: clean(note, MAX_NOTE), kind: "meeting".into(), near, shared: true, spot })?;
        Ok(id)
    }

    pub fn edit(&mut self, id: &str, name: &str, note: &str, new_kind: &str) -> Result<(), String> {
        let name = clean(name, MAX_NAME);
        if name.is_empty() {
            return Err("A marker needs a name.".into());
        }
        let m = self.find(id)?;
        (m.name, m.note, m.kind) = (name, clean(note, MAX_NOTE), kind(new_kind));
        Ok(())
    }

    pub fn remove(&mut self, id: &str) {
        self.markers.retain(|m| m.id != id);
        if self.guiding.as_deref() == Some(id) {
            self.guiding = None;
        }
    }

    pub fn guide(&mut self, id: Option<String>) -> Result<(), String> {
        if let Some(id) = &id {
            self.find(id)?;
        }
        self.guiding = id;
        Ok(())
    }

    pub fn target(&self) -> Option<&Marker> {
        self.markers.iter().find(|m| Some(&m.id) == self.guiding.as_ref())
    }

    pub fn code(&self, id: &str) -> Result<String, String> {
        self.markers.iter().find(|m| m.id == id).map(encode).ok_or_else(|| "This marker is gone.".into())
    }

    pub fn import(&mut self, code: &str, now: DateTime<Utc>) -> Result<(), String> {
        let marker = decode(code, now)?;
        // Not `==`: a float can lose its last bit on the way through JSON.
        let same = |a: &Spot, b: &Spot| a.system == b.system && a.at == b.at && a.pos.iter().zip(b.pos).all(|(a, b)| (a - b).abs() < 0.01);
        if self.markers.iter().any(|m| same(&m.spot, &marker.spot)) {
            return Err("You already have this marker.".into());
        }
        self.insert(marker)
    }
}

/// What a code carries. Nothing in it says who made it.
#[derive(Serialize, Deserialize)]
struct Shared(String, String, String, Option<String>, Spot);

fn checksum(data: &[u8]) -> [u8; 3] {
    let hash = Sha256::digest(data);
    [hash[0], hash[1], hash[2]]
}

fn encode(m: &Marker) -> String {
    let shared = Shared(m.name.clone(), m.note.clone(), m.kind.clone(), m.near.clone(), m.spot.clone());
    let mut data = serde_json::to_vec(&shared).unwrap_or_default();
    data.extend(checksum(&data));
    format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(data))
}

/// Whether somebody else's position can be one: in a system there is, and over the body it names.
fn exists(spot: &Spot, now: DateTime<Utc>) -> bool {
    let on_body = geo::body_at(Some(&spot.system), spot.pos).map(|b| b.id);
    SYSTEMS.contains(&spot.system.as_str())
        && on_body == spot.body.as_deref()
        && spot.pos.iter().all(|v| v.is_finite() && v.abs() < 1e12)
        && spot.at <= now + chrono::Duration::days(1)
        && spot.at.timestamp() > 1_577_836_800
}

/// Codes come from chats: whatever surrounds one is ignored, and nothing in it is trusted.
fn decode(text: &str, now: DateTime<Utc>) -> Result<Marker, String> {
    let bad = || "This is not a marker code, or part of it is missing.".to_string();
    let start = text.find(PREFIX).ok_or_else(bad)? + PREFIX.len();
    let code: String = text[start..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).take(MAX_CODE).collect();
    let data = URL_SAFE_NO_PAD.decode(code).map_err(|_| bad())?;
    let (json, sum) = data.split_last_chunk::<3>().ok_or_else(bad)?;
    if checksum(json) != *sum {
        return Err(bad());
    }
    let Shared(name, note, k, near, spot) = serde_json::from_slice(json).map_err(|_| bad())?;
    if !exists(&spot, now) {
        return Err("This marker is somewhere that doesn't exist.".into());
    }
    let name = Some(clean(&name, MAX_NAME)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Marker".into());
    let near = near.map(|n| clean(&n, MAX_NAME)).filter(|n| !n.is_empty());
    Ok(Marker { id: uuid::Uuid::new_v4().to_string(), name, note: clean(&note, MAX_NOTE), kind: kind(&k), near, shared: true, spot })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    fn spot() -> Spot {
        let b = geo::body("Nyx1").unwrap();
        let pos = [b.center[0], b.center[1], b.center[2] + b.radius + 12.345];
        Spot { system: "nyx".into(), body: Some("Nyx1".into()), pos, at: now(), game_time: Some(32_244_422_057_991) }
    }

    fn book() -> (Book, String) {
        let mut book = Book::default();
        book.add(spot(), Some("Levski · Nyx I".into())).unwrap();
        let id = book.markers[0].id.clone();
        (book, id)
    }

    #[test]
    fn names_a_marker_after_the_place() {
        let (mut book, id) = book();
        assert_eq!(book.markers[0].name, "Levski · Nyx I");
        book.add(spot(), None).unwrap();
        assert_eq!(book.markers[0].name, "Nyx I");
        book.edit(&id, "  Loot\n cave ", &"x".repeat(300), "cave").unwrap();
        let m = book.markers.last().unwrap();
        assert_eq!((m.name.as_str(), m.note.len(), m.kind.as_str()), ("Loot cave", MAX_NOTE, "cave"));
        assert!(book.edit(&id, " ", "", "cave").is_err());
        book.edit(&id, "a", "", "nonsense").unwrap();
        assert_eq!(book.markers.last().unwrap().kind, "spot");
    }

    #[test]
    fn removing_the_target_ends_the_guidance() {
        let (mut book, id) = book();
        assert!(book.guide(Some("other".into())).is_err());
        book.guide(Some(id.clone())).unwrap();
        assert_eq!(book.target().unwrap().id, id);
        book.remove(&id);
        assert_eq!(book, Book::default());
    }

    #[test]
    fn takes_a_position_somebody_sent() {
        let (mut book, _) = book();
        let id = book.receive("Al's beacon", "hurry", Some("Daymar".into()), spot(), now()).unwrap();
        book.guide(Some(id.clone())).unwrap();
        assert_eq!(book.target().unwrap().name, "Al's beacon");
        book.remove(&id);
        assert!(book.guiding.is_none() && book.markers.len() == 1);
        assert!(book.receive("x", "", None, Spot { system: "sol".into(), ..spot() }, now()).is_err());
    }

    #[test]
    fn a_code_carries_the_marker() {
        let (mut book, id) = book();
        book.edit(&id, "Höhle 洞窟", "Bring a medgun", "cave").unwrap();
        let code = book.code(&id).unwrap();
        assert_eq!(book.import(&code, now()).unwrap_err(), "You already have this marker.");
        let mut other = Book::default();
        other.import(&format!("look: {code} , nice"), now()).unwrap();
        let (a, b) = (&book.markers[0], &other.markers[0]);
        assert_eq!((&a.name, &a.note, &a.kind, &a.near, &a.spot), (&b.name, &b.note, &b.kind, &b.near, &b.spot));
        assert!(b.shared && a.id != b.id);
    }

    #[test]
    fn broken_and_impossible_codes_are_refused() {
        let (book, id) = book();
        let code = book.code(&id).unwrap();
        for bad in ["", "FYM1-", "FYM1-AAAA", &code[..code.len() - 4], &code.replacen("FYM1", "FYM2", 1)] {
            assert!(decode(bad, now()).is_err(), "{bad}");
        }
        let mut changed = code.into_bytes();
        changed[30] = if changed[30] == b'A' { b'B' } else { b'A' };
        assert!(decode(std::str::from_utf8(&changed).unwrap(), now()).is_err());

        let marker = book.markers[0].clone();
        let with = |f: fn(&mut Spot)| {
            let mut m = marker.clone();
            f(&mut m.spot);
            decode(&encode(&m), now())
        };
        assert!(with(|_| ()).is_ok());
        assert!(with(|s| s.system = "terra".into()).is_err());
        assert!(with(|s| s.body = Some("Stanton1".into())).is_err());
        assert!(with(|s| s.pos[0] = 1e13).is_err());
        assert!(with(|s| s.at += chrono::Duration::days(2)).is_err());
    }
}
