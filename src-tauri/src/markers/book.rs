//! The saved markers, those others share, and the codes to share one.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::chair::Ship;
use super::geo::{self, Spot};

const MAX_MARKERS: usize = 500;
const MAX_NAME: usize = 60;
const MAX_NOTE: usize = 200;
const PREFIX: &str = "FYM1-";
/// Long enough for the longest name and note, and nothing beyond.
const MAX_CODE: usize = 4000;
const SYSTEMS: [&str; 3] = ["stanton", "pyro", "nyx"];
const KINDS: [&str; 8] = ["spot", "ship", "cave", "outpost", "wreck", "resource", "danger", "meeting"];

/// What Fleetyards doesn't have yet.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    None,
    /// Also every marker from before there was a sync.
    #[default]
    Added,
    Edited,
}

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
    /// The class of the player's ship that was left here; the marker moves with it.
    #[serde(default)]
    pub ship: Option<String>,
    pub spot: Spot,
    #[serde(default)]
    pub change: Change,
    /// Leads to somebody who sent a beacon, and goes with it. Their position is not
    /// the player's to keep or pass on: it never leaves this computer.
    #[serde(default)]
    pub helper: bool,
    #[serde(flatten)]
    pub sharing: Sharing,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Fleet {
    pub id: String,
    pub name: String,
}

/// Whom a marker is shared with on Fleetyards. Of somebody else's, only those the
/// player is one of.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Sharing {
    /// The squad the player is in.
    pub squad: bool,
    pub friends: bool,
    pub fleets: Vec<Fleet>,
}

impl Sharing {
    #[cfg(test)]
    pub fn nobody(&self) -> bool {
        *self == Sharing::default()
    }
}

/// A marker somebody else shares.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Theirs {
    /// Their name on Fleetyards.
    pub from: String,
    #[serde(flatten)]
    pub marker: Marker,
}

/// What the player calls a new marker. Without a name it gets that of the place.
#[derive(Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Details {
    pub name: String,
    pub note: String,
    pub kind: String,
}

/// What Fleetyards has.
pub struct Answer {
    pub markers: Vec<Marker>,
    pub theirs: Vec<Theirs>,
    pub fleets: Vec<Fleet>,
    pub friend_count: u32,
    /// The ids of those it didn't take, e.g. because there are too many.
    pub refused: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Book {
    /// Newest first.
    pub markers: Vec<Marker>,
    /// The marker the HUD guides to.
    pub guiding: Option<String>,
    /// A ship's marker moves by itself when the player gets up from the pilot seat.
    #[serde(rename = "autoShip")]
    pub auto_ship: bool,
    /// What others share with the player, as of the last look.
    pub theirs: Vec<Theirs>,
    /// The fleets the player can share with, and how many friends they have.
    pub fleets: Vec<Fleet>,
    #[serde(rename = "friendCount")]
    pub friend_count: u32,
    /// The Fleetyards account the unmarked markers come from.
    pub account: Option<String>,
    /// The ids Fleetyards still has to remove.
    pub removed: Vec<String>,
}

/// One line without control characters, at most `max` characters long.
fn clean(text: &str, max: usize) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

fn clean_near(near: Option<String>) -> Option<String> {
    near.map(|n| clean(&n, MAX_NAME)).filter(|n| !n.is_empty())
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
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
        let near = clean_near(near);
        let place = near.clone().or_else(|| spot.body.as_deref().and_then(geo::body).map(|b| b.name.to_string()));
        let name = place.unwrap_or_else(|| "Marker in space".into());
        self.insert(Marker { id: new_id(), name, note: String::new(), kind: kind(""), near, shared: false, ship: None, spot, change: Change::Added, helper: false, sharing: Sharing::default() })
    }

    pub fn add_as(&mut self, spot: Spot, near: Option<String>, details: &Details) -> Result<(), String> {
        self.add(spot, near)?;
        let m = &mut self.markers[0];
        let name = clean(&details.name, MAX_NAME);
        if !name.is_empty() {
            m.name = name;
        }
        (m.note, m.kind) = (clean(&details.note, MAX_NOTE), kind(&details.kind));
        Ok(())
    }

    /// Adds one at coordinates the player entered.
    pub fn place(&mut self, spot: Spot, details: &Details, now: DateTime<Utc>) -> Result<(), String> {
        if !exists(&spot, now) {
            return Err("This position doesn't exist.".into());
        }
        self.add_as(spot, None, details)
    }

    /// The marker of the player's ship of this class.
    pub fn ship(&self, class_name: &str) -> Option<&Marker> {
        self.markers.iter().find(|m| m.ship.as_deref() == Some(class_name))
    }

    /// Marks where the ship is: there is one marker for each, which moves. It keeps
    /// the name and note the player gave it. Returns whether there was one.
    pub fn mark_ship(&mut self, ship: &Ship, spot: Spot, near: Option<String>) -> Result<bool, String> {
        let near = clean_near(near);
        if let Some(i) = self.markers.iter().position(|m| m.ship.as_deref() == Some(&ship.class_name)) {
            let mut marker = Marker { near, spot, ..self.markers.remove(i) };
            marker.edited();
            self.markers.insert(0, marker);
            return Ok(true);
        }
        let name = Some(clean(&ship.name, MAX_NAME)).filter(|n| !n.is_empty()).unwrap_or_else(|| "My ship".into());
        let id = new_id();
        self.insert(Marker { id, name, note: String::new(), kind: "ship".into(), near, shared: false, ship: Some(ship.class_name.clone()), spot, change: Change::Added, helper: false, sharing: Sharing::default() })?;
        Ok(false)
    }

    /// Where somebody who sent a beacon is; returns the new marker's id.
    pub fn receive(&mut self, name: &str, note: &str, near: Option<String>, spot: Spot, now: DateTime<Utc>) -> Result<String, String> {
        if !exists(&spot, now) {
            return Err("This position doesn't exist.".into());
        }
        let id = new_id();
        let name = Some(clean(name, MAX_NAME)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Beacon".into());
        let near = clean_near(near);
        self.insert(Marker { id: id.clone(), name, note: clean(note, MAX_NOTE), kind: "meeting".into(), near, shared: true, ship: None, spot, change: Change::Added, helper: true, sharing: Sharing::default() })?;
        Ok(id)
    }

    pub fn edit(&mut self, id: &str, name: &str, note: &str, new_kind: &str) -> Result<(), String> {
        let name = clean(name, MAX_NAME);
        if name.is_empty() {
            return Err("A marker needs a name.".into());
        }
        let m = self.find(id)?;
        (m.name, m.note, m.kind) = (name, clean(note, MAX_NOTE), kind(new_kind));
        m.edited();
        Ok(())
    }

    /// An empty name keeps the old one.
    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        let name = clean(name, MAX_NAME);
        let m = self.find(id)?;
        if !name.is_empty() && name != m.name {
            m.name = name;
            m.edited();
        }
        Ok(())
    }

    pub fn remove(&mut self, id: &str) {
        // Also one that was never sent: it may be on its way right now.
        if self.markers.iter().any(|m| m.id == id && !m.helper) && !self.removed.iter().any(|r| r == id) {
            self.removed.push(id.into());
        }
        self.markers.retain(|m| m.id != id);
        if self.guiding.as_deref() == Some(id) {
            self.guiding = None;
        }
    }

    pub fn guide(&mut self, id: Option<String>) -> Result<(), String> {
        if id.as_ref().is_some_and(|id| !self.all().any(|m| m.id == *id)) {
            return Err("This marker is gone.".into());
        }
        self.guiding = id;
        Ok(())
    }

    /// The player's own and those of others.
    fn all(&self) -> impl Iterator<Item = &Marker> {
        self.markers.iter().chain(self.theirs.iter().map(|t| &t.marker))
    }

    pub fn target(&self) -> Option<&Marker> {
        self.all().find(|m| Some(&m.id) == self.guiding.as_ref())
    }

    pub fn code(&self, id: &str) -> Result<String, String> {
        self.markers.iter().find(|m| m.id == id).map(encode).ok_or_else(|| "This marker is gone.".into())
    }

    pub fn import(&mut self, code: &str, now: DateTime<Utc>) -> Result<(), String> {
        self.insert_new(decode(code, now)?)
    }

    /// Saves somebody else's marker as one of the player's own.
    pub fn keep(&mut self, id: &str) -> Result<(), String> {
        let marker = self.theirs.iter().find(|t| t.marker.id == id).map(|t| t.marker.clone()).ok_or("This marker is gone.")?;
        self.insert_new(Marker { id: new_id(), shared: true, ship: None, change: Change::Added, helper: false, sharing: Sharing::default(), ..marker })
    }

    fn insert_new(&mut self, marker: Marker) -> Result<(), String> {
        if self.markers.iter().any(|m| m.spot.same(&marker.spot)) {
            return Err("You already have this marker.".into());
        }
        self.insert(marker)
    }

    // ---- With Fleetyards ----------------------------------------------------

    /// The markers Fleetyards doesn't have, or not as they are here.
    pub fn unsent(&self) -> impl Iterator<Item = &Marker> {
        self.markers.iter().filter(|m| m.change != Change::None && !m.helper)
    }

    pub fn waiting(&self) -> usize {
        self.removed.len() + self.unsent().count()
    }

    pub fn set_sharing(&mut self, id: &str, sharing: Sharing) {
        if let Ok(m) = self.find(id) {
            m.sharing = sharing;
        }
    }

    /// These lead to beacons; an earlier version didn't note that.
    pub fn claim(&mut self, ids: &[String]) {
        self.markers.iter_mut().filter(|m| ids.contains(&m.id)).for_each(|m| m.helper = true);
    }

    pub fn set_theirs(&mut self, theirs: Vec<Theirs>) {
        self.theirs = theirs;
        if self.target().is_none() {
            self.guiding = None;
        }
    }

    /// Before the first sync with an account. What another account had stays with
    /// that account; markers added here go along.
    pub fn adopt(&mut self, account: &str) {
        if self.account.as_deref() == Some(account) {
            return;
        }
        self.account = Some(account.into());
        self.markers.retain(|m| m.change == Change::Added || m.helper);
        self.markers.iter_mut().for_each(|m| m.sharing = Sharing::default());
        self.removed.clear();
        (self.fleets, self.friend_count) = (Vec::new(), 0);
        self.set_theirs(Vec::new());
    }

    /// Takes over Fleetyards' answer to `sent`. Changes made since then stay marked.
    pub fn merge(&mut self, sent: &Book, answer: Answer, now: DateTime<Utc>) {
        self.removed.retain(|r| !sent.removed.contains(r));
        (self.fleets, self.friend_count) = (answer.fleets, answer.friend_count);
        for old in sent.unsent().filter(|m| !answer.refused.contains(&m.id)) {
            if let Ok(m) = self.find(&old.id) {
                let as_sent = Marker { sharing: old.sharing.clone(), ..m.clone() } == *old;
                m.change = if as_sent { Change::None } else { Change::Edited };
            }
        }
        let mut theirs: Vec<Marker> = answer.markers.into_iter().filter(|m| !self.removed.contains(&m.id) && exists(&m.spot, now)).collect();
        // Those here keep their order; what another computer added comes first.
        let mut markers = Vec::new();
        for mut m in std::mem::take(&mut self.markers) {
            let there = theirs.iter().position(|t| t.id == m.id).map(|i| theirs.remove(i));
            match there {
                Some(t) if m.change == Change::None => {
                    let spot = if t.spot.same(&m.spot) { m.spot } else { t.spot.clone() };
                    markers.push(Marker { spot, name: clean(&t.name, MAX_NAME), note: clean(&t.note, MAX_NOTE), kind: kind(&t.kind), near: clean_near(t.near.clone()), ..t });
                }
                _ if m.change == Change::None && !m.helper => {}
                there => {
                    m.sharing = there.map(|t| t.sharing).unwrap_or_default();
                    markers.push(m);
                }
            }
        }
        theirs.extend(markers);
        self.markers = theirs;
        self.one_per_ship();
        // Nothing in somebody else's marker is trusted.
        let theirs = answer.theirs.into_iter().filter(|t| exists(&t.marker.spot, now));
        self.set_theirs(
            theirs
                .map(|Theirs { from, marker: m }| Theirs {
                    from: clean(&from, MAX_NAME),
                    marker: Marker { name: clean(&m.name, MAX_NAME), note: clean(&m.note, MAX_NOTE), kind: kind(&m.kind), near: clean_near(m.near.clone()), ship: None, ..m },
                })
                .collect(),
        );
    }

    /// Two computers may each have marked the same ship: only the latest place is
    /// where it is. The other marker stays, as one that doesn't move.
    fn one_per_ship(&mut self) {
        let latest = |markers: &[Marker], class: &str| markers.iter().filter(|m| m.ship.as_deref() == Some(class)).max_by_key(|m| m.spot.at).map(|m| m.id.clone());
        for i in 0..self.markers.len() {
            let Some(class) = self.markers[i].ship.clone() else { continue };
            if latest(&self.markers, &class).as_ref() != Some(&self.markers[i].id) {
                self.markers[i].ship = None;
                self.markers[i].edited();
            }
        }
    }
}

impl Marker {
    fn edited(&mut self) {
        if self.change == Change::None {
            self.change = Change::Edited;
        }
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
    let near = clean_near(near);
    Ok(Marker { id: new_id(), name, note: clean(&note, MAX_NOTE), kind: kind(&k), near, shared: true, ship: None, spot, change: Change::Added, helper: false, sharing: Sharing::default() })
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
    fn a_marker_can_come_with_its_details() {
        let mut book = Book::default();
        let details = Details { name: " Loot\n cave ".into(), note: "two boxes".into(), kind: "cave".into() };
        book.place(spot(), &details, now()).unwrap();
        let m = &book.markers[0];
        assert_eq!((m.name.as_str(), m.note.as_str(), m.kind.as_str()), ("Loot cave", "two boxes", "cave"));
        book.add_as(spot(), Some("Levski".into()), &Details::default()).unwrap();
        assert_eq!((book.markers[0].name.as_str(), book.markers[0].kind.as_str()), ("Levski", "spot"));
        let nowhere = Spot { pos: [1e13, 0.0, 0.0], body: None, ..spot() };
        assert!(book.place(nowhere, &details, now()).is_err());
        assert_eq!(book.markers.len(), 2);
    }

    #[test]
    fn a_new_name_leaves_the_rest() {
        let (mut book, id) = book();
        book.edit(&id, "Cave", "two boxes", "cave").unwrap();
        book.markers[0].change = Change::None;
        for same in [" ", "Cave"] {
            book.rename(&id, same).unwrap();
            assert_eq!((book.markers[0].name.as_str(), book.markers[0].change), ("Cave", Change::None));
        }
        book.rename(&id, " Loot\n cave ").unwrap();
        let m = &book.markers[0];
        assert_eq!((m.name.as_str(), m.note.as_str(), m.kind.as_str(), m.change), ("Loot cave", "two boxes", "cave", Change::Edited));
        assert!(book.rename("gone", "a").is_err());
    }

    #[test]
    fn a_ship_has_one_marker_that_moves() {
        let (mut book, _) = book();
        let ship = |class: &str| Ship { class_name: class.into(), name: "Anvil Asgard".into() };
        assert!(!book.mark_ship(&ship("ANVL_Asgard"), spot(), Some("Levski".into())).unwrap());
        let id = book.markers[0].id.clone();
        assert_eq!((book.markers[0].name.as_str(), book.markers[0].kind.as_str()), ("Anvil Asgard", "ship"));
        book.edit(&id, "Old Betsy", "Fuel is low", "ship").unwrap();
        book.guide(Some(id.clone())).unwrap();
        book.add(spot(), None).unwrap();
        assert!(!book.mark_ship(&ship("ANVL_Carrack"), spot(), None).unwrap());

        let there = Spot { system: "pyro".into(), body: None, ..spot() };
        assert!(book.mark_ship(&ship("ANVL_Asgard"), there.clone(), None).unwrap());
        let m = book.markers[0].clone();
        assert_eq!((m.id.as_str(), m.name.as_str(), m.note.as_str()), (id.as_str(), "Old Betsy", "Fuel is low"));
        assert_eq!((m.spot, m.near), (there, None));
        assert_eq!((book.markers.len(), book.guiding.clone()), (4, Some(id.clone())));

        // Whoever gets the code gets the place, not the ship.
        let mut other = Book::default();
        book.mark_ship(&ship("ANVL_Asgard"), spot(), None).unwrap();
        other.import(&book.code(&id).unwrap(), now()).unwrap();
        assert_eq!(other.markers[0].ship, None);
    }

    #[test]
    fn reads_a_file_from_before_the_ship_markers() {
        let (book, _) = book();
        let mut json = serde_json::to_value(&book).unwrap();
        json.as_object_mut().unwrap().remove("autoShip").unwrap();
        for key in ["ship", "change", "helper", "squad", "friends", "fleets"] {
            json["markers"][0].as_object_mut().unwrap().remove(key).unwrap();
        }
        assert_eq!(serde_json::from_value::<Book>(json).unwrap(), book);
    }

    #[test]
    fn removing_the_target_ends_the_guidance() {
        let (mut book, id) = book();
        assert!(book.guide(Some("other".into())).is_err());
        book.guide(Some(id.clone())).unwrap();
        assert_eq!(book.target().unwrap().id, id);
        book.remove(&id);
        assert_eq!(book, Book { removed: vec![id], ..Default::default() });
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

    /// What Fleetyards answers when it has these.
    fn answer(markers: &[Marker]) -> Answer {
        let markers = markers.iter().map(|m| Marker { change: Change::None, ..m.clone() }).collect();
        Answer { markers, theirs: Vec::new(), fleets: Vec::new(), friend_count: 0, refused: Vec::new() }
    }

    fn named(name: &str) -> Marker {
        let (book, _) = book();
        Marker { id: new_id(), name: name.into(), ..book.markers[0].clone() }
    }

    fn names(book: &Book) -> Vec<&str> {
        book.markers.iter().map(|m| m.name.as_str()).collect()
    }

    #[test]
    fn markers_from_before_the_sync_are_sent_and_beacons_never() {
        let (mut book, id) = book();
        let beacon = book.receive("Al's beacon", "", None, spot(), now()).unwrap();
        assert_eq!(book.unsent().map(|m| m.id.as_str()).collect::<Vec<_>>(), [id.as_str()]);
        book.edit(&beacon, "Al", "", "danger").unwrap();
        book.adopt("me");
        let sent = book.clone();
        book.merge(&sent, answer(&[sent.markers[1].clone()]), now());
        assert_eq!((names(&book), book.waiting()), (vec!["Al", "Levski · Nyx I"], 0));
        book.remove(&beacon);
        assert!(book.removed.is_empty());

        let mut old = Book { markers: vec![named("Al's beacon")], ..Default::default() };
        old.claim(&[old.markers[0].id.clone()]);
        assert_eq!(old.waiting(), 0);
    }

    #[test]
    fn takes_over_the_markers_on_fleetyards() {
        let gone = Marker { change: Change::None, ..named("Gone") };
        let known = Marker { change: Change::None, ..named("Known") };
        let mut book = Book { markers: vec![named("Mine"), gone, known.clone()], ..Default::default() };
        let sent = book.clone();
        // To the millisecond only: here it stays as it was, for the HUD.
        let sharing = Sharing { friends: true, fleets: vec![Fleet { id: "f".into(), name: "Fleet".into() }], ..Default::default() };
        let there = Marker { spot: Spot { at: known.spot.at + chrono::Duration::microseconds(400), ..spot() }, name: "Renamed".into(), sharing: sharing.clone(), ..known.clone() };
        book.merge(&sent, answer(&[named("Theirs"), there, sent.markers[0].clone()]), now());
        assert_eq!((names(&book), book.waiting()), (vec!["Theirs", "Mine", "Renamed"], 0));
        assert_eq!((&book.markers[2].spot, &book.markers[2].sharing), (&known.spot, &sharing));
    }

    #[test]
    fn keeps_what_changed_while_the_answer_was_on_its_way() {
        let mut book = Book { markers: vec![named("Sent"), named("Dropped"), named("Same")], ..Default::default() };
        let sent = book.clone();
        let [changed, dropped] = [0, 1].map(|i| sent.markers[i].id.clone());
        book.edit(&changed, "Later", "", "spot").unwrap();
        book.remove(&dropped);
        book.add(spot(), Some("New".into())).unwrap();
        book.merge(&sent, answer(&sent.markers), now());
        assert_eq!(names(&book), ["New", "Later", "Same"]);
        assert_eq!(book.markers.iter().map(|m| m.change).collect::<Vec<_>>(), [Change::Added, Change::Edited, Change::None]);
        assert_eq!(book.removed, [dropped]);
    }

    #[test]
    fn a_refused_marker_stays_and_keeps_waiting() {
        let (mut book, id) = book();
        let sent = book.clone();
        book.merge(&sent, Answer { refused: vec![id], ..answer(&[]) }, now());
        assert_eq!((book.markers.len(), book.waiting()), (1, 1));
    }

    #[test]
    fn another_account_only_gets_what_was_added_here() {
        let mut book = Book { account: Some("first".into()), markers: vec![named("Added"), Marker { change: Change::None, ..named("Of first") }], ..Default::default() };
        book.guide(Some(book.markers[1].id.clone())).unwrap();
        book.removed.push("x".into());
        book.adopt("first");
        assert_eq!((book.markers.len(), book.removed.len()), (2, 1));
        book.adopt("second");
        assert_eq!((names(&book), book.removed.len(), &book.guiding), (vec!["Added"], 0, &None));
    }

    #[test]
    fn the_latest_place_of_a_ship_counts() {
        let ship = |name: &str, minutes: i64| Marker { ship: Some("ANVL_Asgard".into()), spot: Spot { at: now() - chrono::Duration::minutes(minutes), ..spot() }, ..named(name) };
        let mut book = Book { markers: vec![ship("Here", 5)], ..Default::default() };
        let sent = book.clone();
        book.merge(&sent, answer(&[sent.markers[0].clone(), ship("There", 1)]), now());
        assert_eq!(book.ship("ANVL_Asgard").unwrap().name, "There");
        assert_eq!((names(&book), book.waiting()), (vec!["There", "Here"], 1));
    }

    #[test]
    fn markers_of_others_can_be_guided_to_and_kept() {
        let mut book = Book::default();
        let theirs = Theirs { from: "Al".into(), marker: Marker { ship: Some("X".into()), kind: "nonsense".into(), sharing: Sharing { squad: true, ..Default::default() }, ..named("Ambush") } };
        let nowhere = Theirs { from: "Al".into(), marker: Marker { spot: Spot { system: "terra".into(), ..spot() }, ..named("Nowhere") } };
        let id = theirs.marker.id.clone();
        book.merge(&Book::default(), Answer { theirs: vec![theirs, nowhere], ..answer(&[]) }, now());
        assert_eq!((book.theirs.len(), book.theirs[0].marker.kind.as_str(), &book.theirs[0].marker.ship), (1, "spot", &None));
        book.guide(Some(id.clone())).unwrap();
        assert_eq!(book.target().unwrap().name, "Ambush");
        assert!(book.edit(&id, "Mine now", "", "spot").is_err());

        book.keep(&id).unwrap();
        assert!(book.keep(&id).is_err());
        assert!(book.markers[0].id != id && book.markers[0].shared && book.markers[0].sharing.nobody() && book.waiting() == 1);

        // They stop sharing it, or the squad ends.
        book.set_theirs(Vec::new());
        assert_eq!((book.guiding.as_ref(), names(&book)), (None, vec!["Ambush"]));
    }
}
