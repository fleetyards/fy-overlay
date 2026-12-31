//! Which of the player's own ships they fly: its name and serial from their Fleetyards
//! hangar. The game only tells the model.

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::contracts::{get, Problem};
use crate::{holo, sync};

const SCOPES: [&str; 2] = ["hangar:read", "hangar"];
const MOST: usize = 50;

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
struct OwnShip {
    id: String,
    name: Option<String>,
    serial: Option<String>,
}

#[derive(Deserialize)]
struct List {
    items: Vec<OwnShip>,
}

#[derive(Serialize, Debug, PartialEq, Default)]
pub struct OwnShips {
    /// All of this model, for the player to pick from.
    ships: Vec<OwnShip>,
    /// The one it is, if that is clear.
    current: Option<String>,
}

/// As Fleetyards does it for synced flights: the one picked before, else the only one.
fn sort(mut ships: Vec<OwnShip>, picked: Option<&str>) -> OwnShips {
    for s in &mut ships {
        s.name = s.name.take().filter(|v| !v.trim().is_empty());
        s.serial = s.serial.take().filter(|v| !v.trim().is_empty());
    }
    let known = ships.iter().find(|s| Some(s.id.as_str()) == picked);
    let current = known.or(if let [only] = ships.as_slice() { Some(only) } else { None }).map(|s| s.id.clone());
    OwnShips { ships, current }
}

/// Also those hidden from the public hangar; Fleetyards leaves out loaners and wishes by itself.
fn path(slug: &str) -> String {
    format!("hangar?perPage={MOST}&q[modelSlugIn][]={slug}&q[hiddenByUserEq]=true")
}

/// Empty without an account, or one that doesn't let the overlay read the hangar.
#[tauri::command]
pub async fn own_ships(app: AppHandle, class_name: String, slug: String) -> Result<OwnShips, String> {
    if !holo::valid_slug(&slug) {
        return Err("unknown ship".into());
    }
    let mut fresh = false;
    loop {
        let token = match sync::token(&app, fresh).await {
            Ok(t) if t.scopes.iter().any(|s| SCOPES.contains(&s.as_str())) => t.access,
            Ok(_) | Err(sync::TokenError::Unlinked) => return Ok(OwnShips::default()),
            Err(sync::TokenError::Other(m)) => return Err(m),
        };
        match get::<List>(&token, &path(&slug)).await {
            Ok(list) => return Ok(sort(list.items, sync::vehicle_choice(&app, &class_name).await.as_deref())),
            // Ended early: once more with a new one.
            Err(Problem::Refused) if !fresh => fresh = true,
            Err(Problem::Other(m)) => return Err(m),
            Err(_) => return Ok(OwnShips::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ships(ids: &[&str]) -> Vec<OwnShip> {
        serde_json::from_value::<List>(serde_json::json!({ "items": ids.iter().map(|id| serde_json::json!({ "id": id, "name": format!("Ship {id}"), "serial": "", "model": {} })).collect::<Vec<_>>(), "meta": {} })).unwrap().items
    }

    #[test]
    fn the_only_one_is_it() {
        let found = sort(ships(&["a"]), None);
        assert_eq!((found.current.as_deref(), found.ships[0].serial.as_deref()), (Some("a"), None));
        assert_eq!(sort(ships(&["a"]), Some("sold")).current.as_deref(), Some("a"));
        assert_eq!(sort(vec![], Some("sold")).current, None);
    }

    #[test]
    fn several_need_a_pick() {
        assert_eq!(sort(ships(&["a", "b"]), None).current, None);
        assert_eq!(sort(ships(&["a", "b"]), Some("sold")).current, None);
        assert_eq!(sort(ships(&["a", "b"]), Some("b")).current.as_deref(), Some("b"));
    }
}
