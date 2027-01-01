//! The ships of the player's hangar for the Ship tab, and what each one carries: its
//! inventory on Fleetyards, read and changed as on the website.

use std::collections::HashMap;
use std::time::Duration;

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::AppHandle;

use crate::{auth, holo, sync};

const READ: [&str; 2] = ["hangar:read", "hangar"];
const WRITE: [&str; 2] = ["hangar:write", "hangar"];
/// As many as Fleetyards gives at once.
const PER_PAGE: usize = 240;
const MAX_PAGES: usize = 10;
/// Entries of the log.
const ENTRIES: usize = 50;
const FOUND: usize = 30;

#[derive(Debug, PartialEq)]
pub(crate) enum Problem {
    Unlinked,
    NoScope,
    Other(String),
}

impl Problem {
    pub(crate) fn text(self) -> String {
        match self {
            Problem::Unlinked => "Connect your Fleetyards account first.".into(),
            Problem::NoScope => "Your Fleetyards login doesn't include your hangar yet. Update its permissions on the Fleetyards sync page.".into(),
            Problem::Other(m) => m,
        }
    }
}

/// What Fleetyards says is wrong: the errors on the fields say more than the message.
fn refusal(body: &str) -> Option<String> {
    let json: Value = serde_json::from_str(body).ok()?;
    let errors = json["errors"].as_array().into_iter().flatten().flat_map(|e| e["messages"].as_array().into_iter().flatten());
    let texts: Vec<_> = errors.filter_map(|m| m["message"].as_str()).collect();
    if texts.is_empty() { json["message"].as_str().map(str::to_string) } else { Some(texts.join(". ")) }
}

async fn send(req: reqwest::RequestBuilder) -> Result<(u16, String), Problem> {
    let res = req
        .header("User-Agent", auth::user_agent())
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| Problem::Other(format!("Fleetyards is not reachable: {e}")))?;
    let status = res.status().as_u16();
    Ok((status, res.text().await.unwrap_or_default()))
}

fn read(text: &str) -> Result<Value, Problem> {
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(text).map_err(|e| Problem::Other(format!("unexpected answer from Fleetyards: {e}")))
}

/// One call for the player; repeated once with a fresh token after a 401.
pub(crate) async fn call(app: &AppHandle, method: Method, path: &str, body: Option<&Value>) -> Result<Value, Problem> {
    let needed = if method == Method::GET { READ } else { WRITE };
    let mut fresh = false;
    loop {
        let token = match sync::token(app, fresh).await {
            Ok(t) if t.scopes.iter().any(|s| needed.contains(&s.as_str())) => t.access,
            Ok(_) => return Err(Problem::NoScope),
            Err(sync::TokenError::Unlinked) => return Err(Problem::Unlinked),
            Err(sync::TokenError::Other(m)) => return Err(Problem::Other(m)),
        };
        let mut req = reqwest::Client::new().request(method.clone(), format!("{}/{path}", auth::api_base())).bearer_auth(token);
        if let Some(body) = body {
            req = req.json(body);
        }
        let (status, text) = send(req).await?;
        return match status {
            200..=299 => read(&text),
            401 if !fresh => {
                fresh = true;
                continue;
            }
            403 => Err(Problem::NoScope),
            404 => Err(Problem::Other("Fleetyards doesn't have this any more.".into())),
            _ => Err(Problem::Other(refusal(&text).unwrap_or_else(|| format!("Fleetyards: HTTP {status}")))),
        };
    }
}

/// What anybody can read, like the catalogues.
pub(crate) async fn public(path: &str, query: &[(&str, &str)]) -> Result<Value, Problem> {
    let (status, text) = send(reqwest::Client::new().get(format!("{}/{path}", auth::api_base())).query(query)).await?;
    match status {
        200..=299 => read(&text),
        _ => Err(Problem::Other(refusal(&text).unwrap_or_else(|| format!("Fleetyards: HTTP {status}")))),
    }
}

/// Ids go into URLs.
pub(crate) fn id(id: &str) -> Result<&str, String> {
    uuid::Uuid::parse_str(id).map(|_| id).map_err(|_| "unknown id".into())
}

// ---- The ships ----------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Picture {
    small_url: Option<String>,
    medium_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Media {
    angled_view_colored: Option<Picture>,
    angled_view: Option<Picture>,
    store_image: Option<Picture>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metrics {
    #[serde(default)]
    personal_inventory: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Model {
    name: String,
    slug: String,
    metrics: Metrics,
    media: Media,
    production_status: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Vehicle {
    id: String,
    name: Option<String>,
    serial: Option<String>,
    model: Model,
    /// The grid with the modules it is fitted with.
    #[serde(default)]
    cargo: f64,
    #[serde(default)]
    model_module_ids: Vec<String>,
}

#[derive(Deserialize)]
struct List {
    items: Vec<Vehicle>,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Ship {
    id: String,
    name: Option<String>,
    serial: Option<String>,
    model: String,
    slug: String,
    image: Option<String>,
    /// The picture of it in its surroundings.
    art: Option<String>,
    /// In SCU: the cargo grid, and the storage for personal things.
    cargo: f64,
    storage: f64,
    module_ids: Vec<String>,
    /// Fleetyards only fits ships that can be flown.
    flight_ready: bool,
}

fn told(text: Option<String>) -> Option<String> {
    text.filter(|t| !t.trim().is_empty())
}

impl From<Vehicle> for Ship {
    fn from(v: Vehicle) -> Self {
        let m = v.model.media;
        let art = m.store_image.as_ref().and_then(|p| p.medium_url.clone());
        let image = [m.angled_view_colored, m.angled_view, m.store_image].into_iter().flatten().find_map(|p| p.small_url);
        Ship {
            id: v.id,
            name: told(v.name),
            serial: told(v.serial),
            model: v.model.name,
            slug: v.model.slug,
            image,
            art,
            cargo: v.cargo,
            storage: v.model.metrics.personal_inventory,
            module_ids: v.model_module_ids,
            flight_ready: v.model.production_status.as_deref() == Some("flight-ready"),
        }
    }
}

#[derive(Serialize)]
pub struct Ships {
    /// "unlinked", "no-scope" (connect the account again) or "ready".
    access: &'static str,
    ships: Vec<Ship>,
}

/// Also those hidden from the public hangar; Fleetyards leaves out loaners and wishes by itself.
#[tauri::command]
pub async fn hangar_ships(app: AppHandle) -> Result<Ships, String> {
    let mut ships = Vec::new();
    for page in 1..=MAX_PAGES {
        let found = match call(&app, Method::GET, &format!("hangar?perPage={PER_PAGE}&page={page}&q[hiddenByUserEq]=true"), None).await {
            Ok(found) => found,
            Err(Problem::Unlinked) => return Ok(Ships { access: "unlinked", ships: Vec::new() }),
            Err(Problem::NoScope) => return Ok(Ships { access: "no-scope", ships: Vec::new() }),
            Err(p) => return Err(p.text()),
        };
        let list: List = serde_json::from_value(found).map_err(|e| format!("unexpected answer from Fleetyards: {e}"))?;
        let last = list.items.len() < PER_PAGE;
        ships.extend(list.items.into_iter().map(Ship::from));
        if last {
            break;
        }
    }
    Ok(Ships { access: "ready", ships })
}

/// Which hangar ship the player picked for one the game named.
#[tauri::command]
pub async fn hangar_picked(app: AppHandle, class_name: String) -> Option<String> {
    sync::vehicle_choice(&app, &class_name).await
}

// ---- What a ship carries ------------------------------------------------------

#[derive(Serialize)]
pub struct Cargo {
    inventory: Value,
    stock: Value,
    entries: Value,
}

#[tauri::command]
pub async fn ship_cargo(app: AppHandle, vehicle_id: String) -> Result<Cargo, String> {
    let base = format!("vehicles/{}/inventory", id(&vehicle_id)?);
    let load = async {
        // One after the other: each renewing an ended token would end that of the others.
        let inventory = call(&app, Method::GET, &base, None).await?;
        let stock = call(&app, Method::GET, &format!("{base}/stock"), None).await?;
        let mut entries = call(&app, Method::GET, &format!("{base}/items?perPage={ENTRIES}"), None).await?;
        Ok(Cargo { inventory, stock, entries: entries["items"].take() })
    };
    load.await.map_err(Problem::text)
}

/// A deposit, or a withdrawal of one lot. Fleetyards checks it.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    name: String,
    category: String,
    quantity: f64,
    unit: String,
    entry_type: String,
    /// Sent as null too: a withdrawal has to name the grade of its lot, and ungraded is one.
    quality: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crafted_blueprint_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crafted_qualities: Option<Value>,
}

#[tauri::command]
pub async fn ship_cargo_add(app: AppHandle, vehicle_id: String, entry: Entry) -> Result<(), String> {
    if !entry.quantity.is_finite() || entry.quantity <= 0.0 {
        return Err("Enter how much it is.".into());
    }
    let body = serde_json::to_value(&entry).map_err(|e| e.to_string())?;
    let path = format!("vehicles/{}/inventory/items", id(&vehicle_id)?);
    call(&app, Method::POST, &path, Some(&body)).await.map(|_| ()).map_err(Problem::text)
}

/// Takes an entry out of the log, as if it never happened.
#[tauri::command]
pub async fn ship_cargo_undo(app: AppHandle, vehicle_id: String, entry_id: String) -> Result<(), String> {
    let path = format!("vehicles/{}/inventory/items/{}", id(&vehicle_id)?, id(&entry_id)?);
    call(&app, Method::DELETE, &path, None).await.map(|_| ()).map_err(Problem::text)
}

#[tauri::command]
pub async fn ship_cargo_clear(app: AppHandle, vehicle_id: String) -> Result<(), String> {
    let path = format!("vehicles/{}/inventory", id(&vehicle_id)?);
    call(&app, Method::DELETE, &path, None).await.map(|_| ()).map_err(Problem::text)
}

// ---- The cargo grid -----------------------------------------------------------

#[derive(Serialize)]
pub struct Holds {
    /// The hull's own, and those of each module it can be fitted with.
    hull: Value,
    modules: Vec<ModuleHolds>,
}

#[derive(Serialize)]
struct ModuleHolds {
    id: Value,
    holds: Value,
}

#[tauri::command]
pub async fn ship_holds(slug: String) -> Result<Holds, String> {
    if !holo::valid_slug(&slug) {
        return Err("unknown ship".into());
    }
    let (ship, modules) = (format!("models/{slug}"), format!("models/{slug}/modules"));
    let (mut ship, mut modules) = tokio::try_join!(public(&ship, &[]), public(&modules, &[])).map_err(Problem::text)?;
    let modules = modules["items"].as_array_mut().map(std::mem::take).unwrap_or_default();
    Ok(Holds { hull: ship["cargoHolds"].take(), modules: modules.into_iter().map(|mut m| ModuleHolds { id: m["id"].take(), holds: m["cargoHolds"].take() }).collect() })
}

/// What stands on a grid as itself, by "component/<slug>" or "equipment/<slug>".
#[derive(Serialize)]
pub struct Shape {
    name: Value,
    /// A component's cells, or the SCU of a storage container.
    cells: Value,
    volume: Value,
    /// Where its model is, and that of what it is hauled in.
    model: Value,
    frame: Value,
}

#[derive(Serialize)]
pub struct Shapes {
    /// The containers each commodity comes in, by slug.
    sizes: HashMap<String, Value>,
    things: HashMap<String, Shape>,
}

fn catalogue_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.len() <= 200 && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[tauri::command]
pub async fn cargo_shapes(commodities: Vec<String>, things: Vec<String>) -> Result<Shapes, String> {
    let mut sizes = HashMap::new();
    for slugs in commodities.chunks(48) {
        let mut query = vec![("perPage", "96")];
        query.extend(slugs.iter().map(|s| ("q[slugIn][]", s.as_str())));
        let mut list = public("commodities", &query).await.map_err(Problem::text)?;
        for c in list["items"].as_array_mut().into_iter().flatten() {
            if let Some(slug) = c["slug"].as_str().map(str::to_string) {
                sizes.insert(slug, c["containerSizes"].take());
            }
        }
    }
    let mut shapes = HashMap::new();
    for thing in things {
        let path = match thing.split_once('/') {
            Some(("component", slug)) if catalogue_slug(slug) => format!("components/{slug}"),
            Some(("equipment", slug)) if catalogue_slug(slug) => format!("equipment/{slug}"),
            _ => return Err("unknown goods".into()),
        };
        let mut found = public(&path, &[]).await.map_err(Problem::text)?;
        let shape = Shape {
            name: found["name"].take(),
            cells: found["gridCells"].take(),
            volume: found["volume"].take(),
            model: found["media"]["holoTextured"]["url"].take(),
            frame: found["gridFrame"]["url"].take(),
        };
        shapes.insert(thing, shape);
    }
    Ok(Shapes { sizes, things: shapes })
}

/// A cargo container as it looks in the game.
#[derive(Serialize, Deserialize)]
pub struct Container {
    key: String,
    /// In SCU; there are boxes smaller than one.
    size: f64,
    /// The one drawn when nobody knows what is in it.
    default: bool,
    /// The slugs of what is hauled in it.
    commodities: Vec<String>,
    #[serde(rename(deserialize = "holoTextured"), deserialize_with = "address")]
    model: String,
}

fn address<'de, D: serde::Deserializer<'de>>(de: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    struct File {
        url: String,
    }
    File::deserialize(de).map(|f| f.url)
}

#[tauri::command]
pub async fn cargo_containers() -> Result<Vec<Container>, String> {
    let list = public("cargo-containers", &[]).await.map_err(Problem::text)?;
    serde_json::from_value(list).map_err(|e| e.to_string())
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    position_id: String,
    hold: String,
    x: u16,
    y: u16,
    z: u16,
    rotated: bool,
    size: u16,
}

/// Where the crates stand. The positions named keep only what is sent for them, all others what they have.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    position_ids: Vec<String>,
    placements: Vec<Placement>,
}

#[tauri::command]
pub async fn ship_cargo_arrange(app: AppHandle, vehicle_id: String, layout: Layout) -> Result<(), String> {
    let body = serde_json::to_value(&layout).map_err(|e| e.to_string())?;
    let path = format!("vehicles/{}/inventory/stock-layout", id(&vehicle_id)?);
    call(&app, Method::PUT, &path, Some(&body)).await.map(|_| ()).map_err(Problem::text)
}

// ---- Loadouts -----------------------------------------------------------------

/// The slots of a hull with its stock parts, and the modules that go into it.
#[derive(Serialize)]
pub struct Fitting {
    slots: Value,
    modules: Value,
}

#[tauri::command]
pub async fn ship_fitting(slug: String) -> Result<Fitting, String> {
    if !holo::valid_slug(&slug) {
        return Err("unknown ship".into());
    }
    let (slots, modules) = (format!("models/{slug}/loadout-slots"), format!("models/{slug}/modules"));
    let (slots, mut modules) = tokio::try_join!(public(&slots, &[]), public(&modules, &[])).map_err(Problem::text)?;
    Ok(Fitting { slots, modules: modules["items"].take() })
}

/// The parts a slot takes. `above` are the slots it sits in, from the hull down.
#[tauri::command]
pub async fn slot_parts(slug: String, slot: String, stock: Option<String>, above: Vec<String>) -> Result<Value, String> {
    if !holo::valid_slug(&slug) {
        return Err("unknown ship".into());
    }
    let mut query = vec![("model_slug", slug.as_str())];
    query.extend(stock.as_deref().map(|s| ("stock_id", s)));
    query.extend(above.iter().map(|a| ("ancestor_ids[]", a.as_str())));
    public(&format!("hardpoints/{}/loadout-options", id(&slot)?), &query).await.map_err(Problem::text)
}

#[tauri::command]
pub async fn ship_loadouts(app: AppHandle, vehicle_id: String) -> Result<Value, String> {
    let path = format!("vehicles/{}/loadouts", id(&vehicle_id)?);
    call(&app, Method::GET, &path, None).await.map_err(Problem::text)
}

/// The slots with what one loadout has in them, and what no longer fits the ship.
#[derive(Serialize)]
pub struct Fitted {
    slots: Value,
    problems: Value,
}

#[tauri::command]
pub async fn ship_loadout(app: AppHandle, vehicle_id: String, loadout_id: String) -> Result<Fitted, String> {
    let base = format!("vehicles/{}/loadouts/{}", id(&vehicle_id)?, id(&loadout_id)?);
    let load = async {
        // One after the other: each renewing an ended token would end that of the others.
        let slots = call(&app, Method::GET, &format!("{base}/slots"), None).await?;
        let problems = call(&app, Method::GET, &format!("{base}/problems"), None).await?;
        Ok(Fitted { slots, problems })
    };
    load.await.map_err(Problem::text)
}

/// What is left out stays as it is on Fleetyards, like the paint and the power presets.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loadout {
    name: String,
    items: Vec<Item>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    slot_path: String,
    /// "Component", "ModelModule", or "Empty" for a stock part taken out.
    item_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    item_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crafted: Option<Value>,
}

/// Saves a loadout, or creates one without an id. Fleetyards checks that everything fits.
#[tauri::command]
pub async fn ship_loadout_save(app: AppHandle, vehicle_id: String, loadout_id: Option<String>, loadout: Loadout) -> Result<Value, String> {
    let base = format!("vehicles/{}/loadouts", id(&vehicle_id)?);
    let mut body = serde_json::to_value(&loadout).map_err(|e| e.to_string())?;
    let saved = match loadout_id {
        Some(loadout) => call(&app, Method::PUT, &format!("{base}/{}", id(&loadout)?), Some(&body)).await,
        None => {
            body["kind"] = "fleetyards".into();
            call(&app, Method::POST, &base, Some(&body)).await
        }
    };
    saved.map_err(Problem::text)
}

/// Flies the loadout, or the stock parts again.
#[tauri::command]
pub async fn ship_loadout_fly(app: AppHandle, vehicle_id: String, loadout_id: String, on: bool) -> Result<(), String> {
    let path = format!("vehicles/{}/loadouts/{}/activate", id(&vehicle_id)?, id(&loadout_id)?);
    call(&app, if on { Method::PUT } else { Method::DELETE }, &path, None).await.map(|_| ()).map_err(Problem::text)
}

#[tauri::command]
pub async fn ship_loadout_delete(app: AppHandle, vehicle_id: String, loadout_id: String) -> Result<(), String> {
    let path = format!("vehicles/{}/loadouts/{}", id(&vehicle_id)?, id(&loadout_id)?);
    call(&app, Method::DELETE, &path, None).await.map(|_| ()).map_err(Problem::text)
}

// ---- The catalogues -----------------------------------------------------------

/// Where a category's goods are listed, with the filter that searches their names.
fn catalogue(category: &str) -> Option<(&'static str, &'static str, &'static [&'static str])> {
    // As the website files them (useInventoryOptions.ts).
    Some(match category {
        "commodity" => ("commodities", "q[nameCont]", &[]),
        "component" => ("components", "q[searchNameCont]", &[]),
        "weapon" => ("equipment", "q[nameOrSlugCont]", &["weapon"]),
        "armor" => ("equipment", "q[nameOrSlugCont]", &["armor", "undersuit"]),
        "clothing" => ("equipment", "q[nameOrSlugCont]", &["clothing"]),
        "tool" => ("equipment", "q[nameOrSlugCont]", &["tool", "mining_gadget", "hacking_tool"]),
        "container" => ("equipment", "q[nameOrSlugCont]", &["container"]),
        "ammunition" => ("equipment", "q[nameOrSlugCont]", &["weapon_attachment"]),
        "equipment" => ("equipment", "q[nameOrSlugCont]", &["medical"]),
        "consumable" => ("equipment", "q[nameOrSlugCont]", &["sustenance", "medical"]),
        "other" => ("equipment", "q[nameOrSlugCont]", &["carryable", "flair"]),
        _ => return None,
    })
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    id: String,
    name: String,
    r#type: &'static str,
    equipment_type: Option<String>,
    /// A commodity the game also hands out by the piece.
    counted: bool,
}

fn found(kind: &'static str, list: &Value) -> Vec<Found> {
    let text = |v: &Value| v.as_str().map(str::to_string);
    list["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            Some(Found { id: text(&i["id"])?, name: text(&i["name"])?, r#type: kind, equipment_type: text(&i["equipmentType"]), counted: i["counted"].as_bool().unwrap_or(false) })
        })
        .collect()
}

#[tauri::command]
pub async fn catalogue_search(category: String, text: String) -> Result<Vec<Found>, String> {
    let (path, filter, types) = catalogue(&category).ok_or("unknown category")?;
    let per_page = FOUND.to_string();
    let mut query = vec![("perPage", per_page.as_str()), (filter, text.trim())];
    if path == "components" {
        query.extend([("q[currentVersion]", "true"), ("q[hiddenEq]", "false")]);
    }
    query.extend(types.iter().map(|t| ("q[equipmentTypeIn][]", *t)));
    let kind = match path {
        "commodities" => "Commodity",
        "components" => "Component",
        _ => "Equipment",
    };
    public(path, &query).await.map(|list| found(kind, &list)).map_err(Problem::text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_ship_from_the_hangar() {
        let v: Vehicle = serde_json::from_value(json!({
            "id": "a", "name": " ", "serial": "FY-1", "cargo": 696.0, "modelModuleIds": ["m"],
            "model": { "name": "C2 Hercules", "slug": "c2-hercules", "productionStatus": "flight-ready", "metrics": { "cargo": 696.0, "personalInventory": 5.2 },
                "media": { "angledViewColored": {}, "angledView": { "smallUrl": "https://example.net/c2.webp" }, "storeImage": null } }
        }))
        .unwrap();
        let ship = Ship::from(v);
        assert_eq!((ship.name, ship.serial.as_deref()), (None, Some("FY-1")));
        assert_eq!((ship.cargo, ship.storage, ship.flight_ready), (696.0, 5.2, true));
        assert_eq!(ship.image.as_deref(), Some("https://example.net/c2.webp"));
    }

    #[test]
    fn the_errors_on_the_fields_come_first() {
        let body = r#"{"message":"Invalid","errors":[{"attribute":"quantity","messages":[{"code":"x","message":"Quantity exceeds the stock"}]}]}"#;
        assert_eq!(refusal(body).as_deref(), Some("Quantity exceeds the stock"));
        assert_eq!(refusal(r#"{"message":"Invalid"}"#).as_deref(), Some("Invalid"));
        assert_eq!(refusal("<html>"), None);
    }

    #[test]
    fn a_container_with_its_model() {
        let c: Container = serde_json::from_value(json!({
            "key": "crate_8scu", "name": "Crate", "size": 8.0, "default": true, "commodities": ["gold"], "holoTextured": { "url": "https://example.net/c.glb", "size": 1 }
        }))
        .unwrap();
        assert_eq!(serde_json::to_value(c).unwrap(), json!({ "key": "crate_8scu", "size": 8.0, "default": true, "commodities": ["gold"], "model": "https://example.net/c.glb" }));
    }

    #[test]
    fn only_ids_go_into_urls() {
        assert!(id("4048a43b-0c2a-48eb-8210-1994ac4e98c8").is_ok());
        for bad in ["", "../users", "a/b"] {
            assert!(id(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_ungraded_withdrawal_says_so() {
        let entry: Entry = serde_json::from_value(json!({ "name": "Titanium", "category": "commodity", "quantity": 2, "unit": "scu", "entryType": "withdrawal", "quality": null })).unwrap();
        let sent = serde_json::to_value(entry).unwrap();
        assert!(sent.as_object().unwrap().contains_key("quality"));
        assert!(!sent.as_object().unwrap().contains_key("itemId"));
    }

    #[test]
    fn what_a_catalogue_finds() {
        let list = json!({ "items": [{ "id": "1", "name": "Hadanite", "counted": true }, { "name": "no id" }] });
        let goods = found("Commodity", &list);
        assert_eq!(goods.len(), 1);
        assert!(goods[0].counted);
        assert_eq!(catalogue("nothing"), None);
    }
}
