//! What the player wears, from the game's `Game.log`: the telemetry has none of it.
//!
//! The game notes every item it puts on a port of the player, by class name and
//! entity ("Attachment[kap_combat_light_core_02_03_01_990941658342, …]
//! Port[Armor_Torso]"). It has no line for one that comes off: that shows in the
//! same entity landing on another port, a helmet on its hook or in a hand, or
//! in the request to store it.
//!
//! The dashboard's hologram shows it, and the HUD warns of a missing helmet. Nothing here is uploaded.

use std::collections::BTreeMap;
use std::io::BufRead;

use serde::Serialize;

/// The game's ports for armour, and the slots Fleetyards puts it in.
const SLOTS: [(&str, &str); 6] = [
    ("Armor_Undersuit", UNDERSUIT),
    ("Armor_Torso", TORSO),
    ("Armor_Arms", "arms"),
    ("Armor_Legs", "legs"),
    ("Armor_Helmet", HELMET),
    ("backpack", BACKPACK),
];
const UNDERSUIT: &str = "undersuit";
const TORSO: &str = "torso";
const BACKPACK: &str = "backpack";
const HELMET: &str = "helmet";

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Piece {
    pub slot: &'static str,
    pub class_name: String,
}

#[derive(Debug, PartialEq)]
enum Change<'a> {
    On { port: &'a str, class_name: &'a str, entity: &'a str },
    Off { entity: &'a str },
}

/// The text of `name[…]` in a line of the log.
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let start = line.find(&format!(" {name}["))? + name.len() + 2;
    line[start..].split_once(']').map(|(text, _)| text)
}

fn parse(line: &str) -> Option<Change<'_>> {
    if line.contains("<AttachmentReceived>") {
        // A local one is a stand-in until the server has put the item there.
        if field(line, "Status")? != "persistent" {
            return None;
        }
        let mut item = field(line, "Attachment")?.split(", ").skip(1);
        return Some(Change::On { class_name: item.next()?, entity: item.next()?, port: field(line, "Port")? });
    }
    if line.contains("<Add Inventory Management Move>") && field(line, "LocallyDetached")? == "Yes" {
        return Some(Change::Off { entity: field(line, "StoredEntity")?.rsplit_once('_')?.1 });
    }
    None
}

/// The class name and the entity of what is in each slot.
#[derive(Default)]
pub struct Worn {
    slots: BTreeMap<&'static str, (String, String)>,
    /// The log has said something about what is worn.
    known: bool,
    version: u64,
}

impl Worn {
    pub const fn new() -> Self {
        Worn { slots: BTreeMap::new(), known: false, version: 0 }
    }

    pub fn clear(&mut self) {
        self.known = false;
        if !self.slots.is_empty() {
            self.slots.clear();
            self.version += 1;
        }
    }

    /// With what hangs from it: the armour from the undersuit, the backpack from the core.
    fn take_off(&mut self, slot: &str) {
        match slot {
            UNDERSUIT => self.slots.clear(),
            TORSO => self.slots.retain(|s, _| *s != TORSO && *s != BACKPACK),
            _ => self.slots.retain(|s, _| *s != slot),
        }
        self.version += 1;
    }

    pub fn line(&mut self, line: &str) {
        let Some(change) = parse(line) else { return };
        let (Change::On { entity, .. } | Change::Off { entity }) = change;
        let worn_in = self.slots.iter().find(|(_, (_, e))| e == entity).map(|(slot, _)| *slot);
        let slot = match change {
            Change::On { port, .. } => SLOTS.iter().find(|(p, _)| *p == port).map(|(_, slot)| *slot),
            Change::Off { .. } => None,
        };
        if worn_in == slot {
            return;
        }
        if let Some(old) = worn_in {
            self.take_off(old);
        }
        if let (Some(slot), Change::On { class_name, .. }) = (slot, change) {
            // After a respawn too: the new undersuit is noted before what is worn over it.
            self.take_off(slot);
            self.known = true;
            self.slots.insert(slot, (class_name.to_string(), entity.to_string()));
        }
    }

    /// Reads a log from its start. Gives back where its last whole line ends.
    pub fn catch_up(&mut self, mut log: impl BufRead) -> u64 {
        let mut read = 0;
        let mut buf = Vec::new();
        while log.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) && buf.ends_with(b"\n") {
            read += buf.len() as u64;
            self.line(&String::from_utf8_lossy(&buf));
            buf.clear();
        }
        read
    }

    /// Whether the helmet is on; `None` while the log hasn't told.
    pub fn helmet(&self) -> Option<bool> {
        self.known.then(|| self.slots.contains_key(HELMET))
    }

    /// What is worn, and a number that changes with it.
    pub fn current(&self) -> (u64, Vec<Piece>) {
        (self.version, self.slots.iter().map(|(slot, (class_name, _))| Piece { slot, class_name: class_name.clone() }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(class: &str, id: u32, status: &str, port: &str) -> String {
        format!("<2026-12-22T17:10:27.810Z> [Notice] <AttachmentReceived> Player[someone] Attachment[{class}_{id}, {class}, {id}] Status[{status}] Port[{port}] Elapsed[0.826224] [Team_CoreGameplayFeatures][Inventory]")
    }

    fn store(class: &str, entity: &str) -> String {
        format!("<2026-12-22T17:11:17.377Z> [Notice] <Add Inventory Management Move> New Request[21] Player[someone] Type[Store] SourceInventory[2045:Location:11230] TargetInventory[INVALID] ItemClass[{class}] StoredEntity[{entity}] LocallyDetached[Yes] LocalAttached[NULL, ] PendingMoves[1, ] Caller[X::StoreItem]")
    }

    fn dressed() -> Worn {
        let mut w = Worn::default();
        w.line(&on("hdtc_undersuit_01_01_01", 1, "persistent", "Armor_Undersuit"));
        w.line(&on("kap_core_01", 2, "persistent", "Armor_Torso"));
        w.line(&on("vgl_backpack_01", 3, "persistent", "backpack"));
        w.line(&on("kap_helmet_01", 4, "persistent", "Armor_Helmet"));
        w
    }

    fn slots(w: &Worn) -> Vec<&str> {
        w.current().1.iter().map(|p| p.slot).collect()
    }

    #[test]
    fn puts_pieces_on() {
        let mut w = dressed();
        assert_eq!(slots(&w), ["backpack", "helmet", "torso", "undersuit"]);
        assert_eq!(w.current().1[2].class_name, "kap_core_01");
        let version = w.current().0;
        // Noted again, a stand-in, and something that isn't armour.
        w.line(&on("kap_core_01", 2, "persistent", "Armor_Torso"));
        w.line(&on("Default", 184, "local", "Armor_Torso"));
        w.line(&on("behr_rifle_01", 9, "persistent", "wep_stocked_2"));
        assert_eq!(w.current().0, version);
    }

    #[test]
    fn a_helmet_comes_off_to_the_hook_or_a_hand() {
        for port in ["helmethook_attach", "weapon_attach_hand_left"] {
            let mut w = dressed();
            w.line(&on("kap_helmet_01", 4, "persistent", port));
            assert_eq!(slots(&w), ["backpack", "torso", "undersuit"]);
            w.line(&on("kap_helmet_01", 4, "persistent", "Armor_Helmet"));
            assert_eq!(slots(&w).len(), 4);
        }
    }

    #[test]
    fn a_helmet_is_only_missing_once_the_log_told_of_clothes() {
        let mut w = Worn::default();
        assert_eq!(w.helmet(), None);
        w.line(&on("hdtc_undersuit_01_01_01", 1, "persistent", "Armor_Undersuit"));
        assert_eq!(w.helmet(), Some(false));
        w.line(&on("kap_helmet_01", 4, "persistent", "Armor_Helmet"));
        assert_eq!(w.helmet(), Some(true));
        w.line(&on("kap_helmet_01", 4, "persistent", "helmethook_attach"));
        assert_eq!(w.helmet(), Some(false));
        w.clear();
        assert_eq!(w.helmet(), None);
    }

    #[test]
    fn stored_pieces_take_along_what_hangs_from_them() {
        let mut w = dressed();
        w.line(&store("some_bottle", "some_bottle_77"));
        w.line(&store("kap_helmet_01", "NULL"));
        assert_eq!(slots(&w).len(), 4);
        w.line(&store("kap_core_01", "kap_core_01_2"));
        assert_eq!(slots(&w), ["helmet", "undersuit"]);
        w.line(&store("kap_helmet_01", "hdtc_undersuit_01_01_01_1"));
        assert!(slots(&w).is_empty());
    }

    #[test]
    fn a_respawn_starts_with_the_new_undersuit() {
        let mut w = dressed();
        w.line(&on("hdtc_undersuit_01_01_01", 11, "persistent", "Armor_Undersuit"));
        assert_eq!(slots(&w), ["undersuit"]);
    }

    #[test]
    fn catches_up_to_the_last_whole_line() {
        let whole = format!("{}\r\n", on("kap_core_01", 2, "persistent", "Armor_Torso"));
        let cut = on("kap_helmet_01", 4, "persistent", "Armor_Helmet");
        let mut w = Worn::default();
        assert_eq!(w.catch_up(format!("{whole}{cut}").as_bytes()), whole.len() as u64);
        assert_eq!(slots(&w), ["torso"]);
    }
}
