//! The 3D model and the pictures of the ship the player is in, from Fleetyards,
//! and the body of the dressing room for the player on foot, with the armour on it.
//!
//! The item data knows which ship a class name belongs to. Its model is a few
//! megabytes, so the last ones stay in the cache, and without a network the
//! cached one is used.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use crate::{auth, blueprints, data};

const KEEP: usize = 20;
/// Parts of loadouts; most are far smaller than a ship.
const KEEP_PARTS: usize = 400;
/// The largest one is about 13 MB.
const MAX_BYTES: usize = 48 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ship {
    slug: String,
    name: String,
    image: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    kind: String,
    slug: String,
    name: String,
    sc_key: Option<String>,
    image: Option<String>,
}

#[derive(Deserialize)]
struct Items {
    items: Vec<Item>,
}

/// The ship with this class name, else the one it is a variant of:
/// "AEGS_Gladius_Something" is a Gladius.
fn find(items: &[Item], class_name: &str) -> Option<Ship> {
    let class_name = class_name.to_lowercase();
    let mut key = class_name.as_str();
    loop {
        let found = items.iter().find(|i| i.kind == "model" && i.sc_key.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(key)));
        if let Some(i) = found {
            return Some(Ship { slug: i.slug.clone(), name: i.name.clone(), image: i.image.clone() });
        }
        key = key.rsplit_once('_')?.0;
        // Only the manufacturer is left.
        if !key.contains('_') {
            return None;
        }
    }
}

#[tauri::command]
pub async fn holo_ship(app: AppHandle, class_name: String) -> Result<Option<Ship>, String> {
    for channel in ["live", "ptu"] {
        let loaded = data::load_data(app.clone(), channel.into()).await?;
        let items: Items = serde_json::from_str(loaded.items_json()).map_err(|e| e.to_string())?;
        if let Some(ship) = find(&items.items, &class_name) {
            return Ok(Some(ship));
        }
    }
    Ok(None)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MediaFile {
    url: String,
    signed_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Media {
    holo: Option<MediaFile>,
    holo_lite: Option<MediaFile>,
    landed_holo: Option<MediaFile>,
    landed_holo_lite: Option<MediaFile>,
    #[serde(flatten)]
    others: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct Model {
    media: Media,
}

impl Media {
    /// The smaller files are plenty for a panel. Not every ship has a landed one.
    fn pick(self, landed: bool) -> Option<MediaFile> {
        let flight = self.holo_lite.or(self.holo);
        if landed {
            self.landed_holo_lite.or(self.landed_holo).or(flight)
        } else {
            flight
        }
    }
}

/// The sides there are pictures of, as the dashboard and the API call them.
const VIEWS: [(&str, &str); 7] = [
    ("angled", "angledView"),
    ("angled-rear", "angledRearView"),
    ("top", "topView"),
    ("bottom", "bottomView"),
    ("side", "portView"),
    ("front", "frontView"),
    ("rear", "rearView"),
];

/// The address of each side's picture. Not every ship has all of them, landed or in color.
/// "clay" is the one from above without the paint, for the compass to colour.
fn views(media: &Media, landed: bool) -> BTreeMap<&'static str, String> {
    let url = |key: &str| {
        let file = media.others.get(key)?;
        ["largeUrl", "url"].iter().find_map(|k| file.get(k)?.as_str()).map(String::from)
    };
    let picture = |key: &str| {
        let on_gear = format!("landed{}{}Colored", key[..1].to_uppercase(), &key[1..]);
        landed.then(|| url(&on_gear)).flatten().or_else(|| url(&format!("{key}Colored"))).or_else(|| url(key))
    };
    let mut found: BTreeMap<_, _> = VIEWS.iter().filter_map(|(view, key)| Some((*view, picture(key)?))).collect();
    if let Some(clay) = landed.then(|| url("landedTopView")).flatten().or_else(|| url("topView")).or_else(|| picture("topView")) {
        found.insert("clay", clay);
    }
    found
}

pub(crate) fn valid_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.len() <= 100 && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn cached(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let files = std::fs::read_dir(dir).ok()?.flatten();
    files.map(|f| f.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(prefix)))
}

fn read(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    if let Ok(f) = std::fs::File::options().append(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
    Some(bytes)
}

/// Removes all but the `keep` files used last.
fn prune(dir: &Path, keep: usize) {
    let Ok(files) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<_> = files.flatten().filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().skip(keep) {
        let _ = std::fs::remove_file(path);
    }
}

async fn get(url: &str) -> Result<reqwest::Response, String> {
    let res = reqwest::get(url).await.map_err(|e| e.to_string())?;
    res.error_for_status().map_err(|e| e.to_string())
}

async fn download(url: &str) -> Result<Vec<u8>, String> {
    let mut res = get(url).await?;
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| e.to_string())? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_BYTES {
            return Err("the model is too large".into());
        }
    }
    if !bytes.starts_with(b"glTF") {
        return Err("the model is not a glTF file".into());
    }
    Ok(bytes)
}

async fn model(slug: &str) -> Result<Model, String> {
    let res = get(&format!("{}/models/{slug}", auth::api_base())).await?;
    res.json().await.map_err(|e| e.to_string())
}

async fn load(dir: &Path, slug: &str, landed: bool) -> Result<Vec<u8>, String> {
    // Two underscores: a slug has none, so no ship's prefix fits another's file.
    let prefix = format!("{slug}__{}__", if landed { "landed" } else { "flight" });
    let model = match model(slug).await {
        Ok(m) => m,
        Err(e) => return cached(dir, &prefix).and_then(|p| read(&p)).ok_or(e),
    };
    let file = model.media.pick(landed).ok_or("Fleetyards has no 3D model of this ship")?;
    store(dir, &prefix, &file).await
}

/// The file, from the cache if it holds this version of it, else downloaded
/// into it in place of an older one, which stands in when the download fails.
async fn store(dir: &Path, prefix: &str, file: &MediaFile) -> Result<Vec<u8>, String> {
    let version = hex::encode(&Sha256::digest(file.signed_id.as_bytes())[..8]);
    let path = dir.join(format!("{prefix}{version}.glb"));
    if let Some(bytes) = read(&path) {
        return Ok(bytes);
    }
    let old = cached(dir, prefix);
    match download(&file.url).await {
        Ok(bytes) => {
            // Renamed into place, so a file cut short is never read.
            let part = path.with_extension("part");
            if std::fs::write(&part, &bytes).and_then(|_| std::fs::rename(&part, &path)).is_ok() {
                if let Some(old) = old {
                    let _ = std::fs::remove_file(old);
                }
            }
            prune(dir, KEEP);
            Ok(bytes)
        }
        Err(e) => old.and_then(|p| read(&p)).ok_or(e),
    }
}

#[tauri::command]
pub async fn holo_model(app: AppHandle, slug: String, landed: bool) -> Result<tauri::ipc::Response, String> {
    if !valid_slug(&slug) {
        return Err("not a ship".into());
    }
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("holos");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    load(&dir, &slug, landed).await.map(tauri::ipc::Response::new)
}

/// A body of the dressing room, as `character-bodies` lists it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Body {
    key: String,
    holo: MediaFile,
    animations: Option<MediaFile>,
}

/// The dressing room's body without its skin, or the clips that pose it.
/// `key` is male or female; `file` is "model" or "poses".
async fn load_body(dir: &Path, key: &str, file: &str) -> Result<Vec<u8>, String> {
    let prefix = format!("body-{key}__{file}__");
    let bodies = match get(&format!("{}/character-bodies", auth::api_base())).await {
        Ok(res) => res.json::<Vec<Body>>().await.map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    let bodies = match bodies {
        Ok(b) => b,
        Err(e) => return cached(dir, &prefix).and_then(|p| read(&p)).ok_or(e),
    };
    let body = bodies.into_iter().find(|b| b.key == key).ok_or("Fleetyards has no such body")?;
    let media = if file == "poses" { body.animations.ok_or("Fleetyards has no poses for this body")? } else { body.holo };
    store(dir, &prefix, &media).await
}

#[tauri::command]
pub async fn holo_body(app: AppHandle, key: String, file: String) -> Result<tauri::ipc::Response, String> {
    if !["male", "female"].contains(&key.as_str()) || !["model", "poses"].contains(&file.as_str()) {
        return Err("no such body".into());
    }
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("holos");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    load_body(&dir, &key, &file).await.map(tauri::ipc::Response::new)
}

/// The names a translation's `global.ini` gives these class names, both in
/// lowercase: `item_Name_kap_combat_light_core_02_03_01=Geist Armor Core Epoque II`.
fn names(ini: impl BufRead, classes: &[String], found: &mut HashMap<String, String>) {
    for line in ini.split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        let Some((key, name)) = line.split_once('=') else { continue };
        let key = key.trim_start_matches('\u{feff}').trim().to_lowercase();
        let key = key.strip_suffix(",p").unwrap_or(&key);
        let Some(class) = key.strip_prefix("item_name").map(|k| k.trim_start_matches('_')) else { continue };
        if classes.iter().any(|c| c == class) {
            found.insert(class.to_string(), blueprints::name_key(name));
        }
    }
}

/// The piece with this class name. Item data without class names for equipment
/// still has it in the slug where a name isn't unique, and the name itself.
fn find_piece<'a>(items: &'a [Item], class: &str, name: Option<&String>) -> Option<&'a str> {
    let equipment = || items.iter().filter(|i| i.kind == "equipment");
    let suffix = format!("-{}", class.replace('_', "-"));
    let known = equipment().find(|i| i.sc_key.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(class)));
    if let Some(i) = known.or_else(|| equipment().find(|i| i.slug.ends_with(&suffix))) {
        return Some(&i.slug);
    }
    let name = name?;
    let mut named = equipment().filter(|i| blueprints::name_key(&i.name) == *name);
    // Two of one name: either could be it.
    named.next().filter(|_| named.next().is_none()).map(|i| i.slug.as_str())
}

/// The slug of each class name's piece, in their order; None for one Fleetyards doesn't know.
#[tauri::command]
pub async fn holo_outfit(app: AppHandle, class_names: Vec<String>) -> Result<Vec<Option<String>>, String> {
    let classes: Vec<String> = class_names.iter().map(|c| c.to_lowercase()).collect();
    let mut found = HashMap::new();
    for file in crate::injuries::channel_dir().iter().flat_map(|c| blueprints::translation_files(c)) {
        if let Ok(file) = std::fs::File::open(file) {
            names(BufReader::new(file), &classes, &mut found);
        }
    }
    let mut slugs = vec![None; classes.len()];
    for channel in ["live", "ptu"] {
        let loaded = data::load_data(app.clone(), channel.into()).await?;
        let items: Items = serde_json::from_str(loaded.items_json()).map_err(|e| e.to_string())?;
        for (slug, class) in slugs.iter_mut().zip(&classes).filter(|(slug, _)| slug.is_none()) {
            *slug = find_piece(&items.items, class, found.get(class)).map(String::from);
        }
        if slugs.iter().all(Option::is_some) {
            break;
        }
    }
    Ok(slugs)
}

#[derive(Deserialize)]
struct Equipment {
    media: EquipmentMedia,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EquipmentMedia {
    holo_rigged_male: Option<MediaFile>,
}

async fn load_piece(dir: &Path, slug: &str) -> Result<Vec<u8>, String> {
    let prefix = format!("{slug}__male__");
    let piece = match get(&format!("{}/equipment/{slug}", auth::api_base())).await {
        Ok(res) => res.json::<Equipment>().await.map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    let piece = match piece {
        Ok(p) => p,
        Err(e) => return cached(dir, &prefix).and_then(|p| read(&p)).ok_or(e),
    };
    let file = piece.media.holo_rigged_male.ok_or("Fleetyards has no 3D model of this piece")?;
    store(dir, &prefix, &file).await
}

/// A piece of armour, skinned to the bones of the male [`holo_body`].
#[tauri::command]
pub async fn holo_piece(app: AppHandle, slug: String) -> Result<tauri::ipc::Response, String> {
    if !valid_slug(&slug) {
        return Err("not a piece of armour".into());
    }
    // Apart from the ships, so a few outfits don't push those out.
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("armor");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    load_piece(&dir, &slug).await.map(tauri::ipc::Response::new)
}

/// What draws a ship with its loadout: the hull without its parts, and where each one sits.
#[tauri::command]
pub async fn holo_loadout(slug: String) -> Result<serde_json::Value, String> {
    if !valid_slug(&slug) {
        return Err("not a ship".into());
    }
    let res = get(&format!("{}/models/{slug}/loadout-preview", auth::api_base())).await?;
    res.json().await.map_err(|e| e.to_string())
}

/// Only files of the server the overlay uses: the window names the address. Fleetyards gives
/// some under the address of its API and some under that of its site.
fn own_file(url: &str, servers: [&str; 2]) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else { return false };
    matches!(url.scheme(), "http" | "https") && servers.iter().any(|s| reqwest::Url::parse(s).is_ok_and(|s| s.origin() == url.origin()))
}

/// A hull or a part that [`holo_loadout`] or a loadout's slots name, or what stands on a cargo
/// grid. Its address changes with the file, so what is cached never gets old.
#[tauri::command]
pub async fn holo_part(app: AppHandle, url: String) -> Result<tauri::ipc::Response, String> {
    if !own_file(&url, [&auth::api_base(), &auth::site()]) {
        return Err("not a file of Fleetyards".into());
    }
    // Apart from the ships: one loadout has dozens of small files.
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("parts");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.glb", hex::encode(&Sha256::digest(url.as_bytes())[..16])));
    if let Some(bytes) = read(&path) {
        return Ok(tauri::ipc::Response::new(bytes));
    }
    let bytes = download(&url).await?;
    // Two slots with the same part ask for it at once, so each writes a file of its own.
    let part = dir.join(format!("{}.part", uuid::Uuid::new_v4()));
    if std::fs::write(&part, &bytes).and_then(|_| std::fs::rename(&part, &path)).is_err() {
        let _ = std::fs::remove_file(&part);
    }
    prune(&dir, KEEP_PARTS);
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn holo_views(slug: String, landed: bool) -> Result<BTreeMap<&'static str, String>, String> {
    if !valid_slug(&slug) {
        return Err("not a ship".into());
    }
    Ok(views(&model(&slug).await?.media, landed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, key: &str, slug: &str) -> Item {
        Item { kind: kind.into(), slug: slug.into(), name: slug.into(), sc_key: Some(key.into()), image: None }
    }

    #[test]
    fn finds_a_ship_or_the_one_it_is_a_variant_of() {
        let items = [
            item("component", "anvl_carrack", "not-a-ship"),
            item("model", "anvl_carrack", "anvl-carrack"),
            item("model", "orig_890jump", "orig-890-jump"),
            item("model", "anvl_hornet_f7c", "anvl-f7c-hornet-mk-i"),
        ];
        let slug = |class: &str| find(&items, class).map(|s| s.slug);
        assert_eq!(slug("ANVL_Carrack").as_deref(), Some("anvl-carrack"));
        assert_eq!(slug("ORIG_890Jump").as_deref(), Some("orig-890-jump"));
        assert_eq!(slug("ANVL_Hornet_F7C_Special_Paint").as_deref(), Some("anvl-f7c-hornet-mk-i"));
        assert_eq!(slug("ANVL_Hornet"), None);
        assert_eq!(slug("ANVL"), None);
        assert_eq!(slug(""), None);
    }

    #[test]
    fn finds_a_piece_by_class_slug_or_name() {
        let piece = |key: Option<&str>, slug: &str, name: &str| Item { sc_key: key.map(Into::into), name: name.into(), ..item("equipment", "", slug) };
        let items = [
            item("model", "kap_core_01", "a-ship"),
            piece(Some("KAP_Core_01"), "geist-core", "Geist Core"),
            piece(None, "odyssey-suit-rsi-suit-01-01", "Odyssey Suit"),
            piece(None, "lamont-undersuit", "Lamont Undersuit"),
            piece(None, "twin-a", "Twin"),
            piece(None, "twin-b", "Twin"),
        ];
        let ini = "\u{feff}item_Name_HDTC_suit_01=Lamont  Undersuit\r\nitem_Nametwin_01,P=Twin\r\nitem_Desc_hdtc_suit_01=Prose\r\nitem_Name_other=Other\r\n";
        let mut found = HashMap::new();
        names(ini.as_bytes(), &["hdtc_suit_01".into(), "twin_01".into()], &mut found);
        assert_eq!(found.len(), 2);
        let slug = |class: &str| find_piece(&items, class, found.get(class));
        assert_eq!(slug("kap_core_01"), Some("geist-core"));
        assert_eq!(slug("rsi_suit_01_01"), Some("odyssey-suit-rsi-suit-01-01"));
        assert_eq!(slug("hdtc_suit_01"), Some("lamont-undersuit"));
        assert_eq!(slug("twin_01"), None);
        assert_eq!(slug("unknown_01"), None);
    }

    #[test]
    fn falls_back_to_the_flight_model() {
        let file = |id: &str| Some(MediaFile { url: String::new(), signed_id: id.into() });
        let media = |landed_holo| Media { holo: file("holo"), holo_lite: file("lite"), landed_holo, landed_holo_lite: None, others: Default::default() };
        assert_eq!(media(None).pick(true).unwrap().signed_id, "lite");
        assert_eq!(media(file("landed")).pick(true).unwrap().signed_id, "landed");
        assert_eq!(media(file("landed")).pick(false).unwrap().signed_id, "lite");
    }

    #[test]
    fn picks_the_best_picture_of_each_side() {
        let file = |url: &str| serde_json::json!({ "url": url, "signedId": "x" });
        let media: Media = serde_json::from_value(serde_json::json!({
            "holo": file("holo"),
            "topView": file("top"),
            "topViewColored": { "url": "top-color", "largeUrl": "top-large", "signedId": "x" },
            "landedTopViewColored": file("top-landed"),
            "portView": file("side"),
            "rearView": null,
        }))
        .unwrap();
        let of = |landed| views(&media, landed).into_iter().collect::<Vec<_>>();
        let is = |list: [(&'static str, &str); 3]| list.map(|(view, url)| (view, url.to_string()));
        assert_eq!(of(false), is([("clay", "top"), ("side", "side"), ("top", "top-large")]));
        assert_eq!(of(true), is([("clay", "top"), ("side", "side"), ("top", "top-landed")]));
    }

    #[test]
    fn loads_parts_from_its_own_server_only() {
        let servers = ["https://api.fleetyards.net/v1", "https://fleetyards.net"];
        assert!(own_file("https://api.fleetyards.net/files/blobs/redirect/x/part.glb", servers));
        assert!(own_file("https://fleetyards.net/files/blobs/redirect/x/part.glb", servers));
        assert!(own_file("http://localhost:8270/files/part.glb", ["http://localhost:8270/v1", ""]));
        for bad in ["https://example.com/part.glb", "http://api.fleetyards.net/part.glb", "https://api.fleetyards.net.example.com/x", "https://api.fleetyards.net@example.com/x", "https://x.fleetyards.net/x", "https://api.fleetyards.net:8443/x", "file:///c:/x", "x", ""] {
            assert!(!own_file(bad, servers), "{bad}");
        }
    }

    #[test]
    fn only_slugs_become_file_names() {
        assert!(valid_slug("orig-890-jump"));
        for bad in ["", "../x", "a/b", "A", "a__b"] {
            assert!(!valid_slug(bad), "{bad}");
        }
    }
}
