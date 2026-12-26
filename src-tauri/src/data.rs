//! Loads the overlay data dump (see docs/data-format.md).
//!
//! `<base>/<channel>/manifest.json` is fetched on every load; the items file it
//! names is only downloaded when its sha256 differs from the cached copy. When
//! the network is unavailable the cached dump is used, so the overlay works
//! offline after the first successful load.

use std::io::Read;
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

/// Where Fleetyards publishes the dumps. Override with `FY_OVERLAY_DATA`
/// (an https base URL or a local directory, e.g. the `dist-data` folder written
/// by `pnpm sample-dump`).
const DEFAULT_DATA_URL: &str = "https://fleetyards.net/overlay";
const SCHEMA: u32 = 1;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    schema: u32,
    channel: String,
    game_version: String,
    generated_at: String,
    file: String,
    sha256: String,
    count: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loaded {
    manifest: Manifest,
    /// The decompressed items file, parsed by the frontend.
    items_json: String,
    /// "network", "cache" or "cache (offline)".
    source: String,
    /// Set when the network load failed and the cache was used instead.
    warning: Option<String>,
}

impl Loaded {
    pub fn items_json(&self) -> &str {
        &self.items_json
    }
}

fn base() -> String {
    std::env::var("FY_OVERLAY_DATA").unwrap_or_else(|_| DEFAULT_DATA_URL.to_string())
}

fn is_remote(base: &str) -> bool {
    base.starts_with("http://") || base.starts_with("https://")
}

async fn fetch(base: &str, path: &str) -> Result<Vec<u8>, String> {
    if is_remote(base) {
        let url = format!("{}/{}", base.trim_end_matches('/'), path);
        let res = reqwest::get(&url).await.map_err(|e| format!("{url}: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("{url}: HTTP {}", res.status()));
        }
        Ok(res.bytes().await.map_err(|e| format!("{url}: {e}"))?.to_vec())
    } else {
        let file = Path::new(base).join(path);
        std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))
    }
}

fn cache_dir(app: &AppHandle, channel: &str) -> Result<PathBuf, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join(channel);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn gunzip(bytes: &[u8]) -> Result<String, String> {
    let mut out = String::new();
    GzDecoder::new(bytes).read_to_string(&mut out).map_err(|e| format!("bad items file: {e}"))?;
    Ok(out)
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn read_cache(dir: &Path) -> Option<(Manifest, Vec<u8>)> {
    let manifest: Manifest = serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).ok()?).ok()?;
    let body = std::fs::read(dir.join("items.json.gz")).ok()?;
    (sha256(&body) == manifest.sha256).then_some((manifest, body))
}

async fn load_network(base: &str, channel: &str, dir: &Path) -> Result<Loaded, String> {
    let manifest: Manifest = serde_json::from_slice(&fetch(base, &format!("{channel}/manifest.json")).await?)
        .map_err(|e| format!("bad manifest: {e}"))?;
    if manifest.schema != SCHEMA {
        return Err(format!(
            "data format {} is not supported by this version (expects {SCHEMA}); please update the overlay",
            manifest.schema
        ));
    }
    if let Some((cached, body)) = read_cache(dir) {
        if cached.sha256 == manifest.sha256 {
            return Ok(Loaded { items_json: gunzip(&body)?, manifest, source: "cache".into(), warning: None });
        }
    }
    let body = fetch(base, &format!("{channel}/{}", manifest.file)).await?;
    if sha256(&body) != manifest.sha256 {
        return Err("downloaded items file does not match the manifest checksum".into());
    }
    let items_json = gunzip(&body)?;
    std::fs::write(dir.join("items.json.gz"), &body).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("manifest.json"), serde_json::to_vec_pretty(&manifest).unwrap()).map_err(|e| e.to_string())?;
    Ok(Loaded { manifest, items_json, source: "network".into(), warning: None })
}

#[tauri::command]
pub async fn load_data(app: AppHandle, channel: String) -> Result<Loaded, String> {
    if channel != "live" && channel != "ptu" {
        return Err(format!("unknown channel {channel}"));
    }
    let dir = cache_dir(&app, &channel)?;
    match load_network(&base(), &channel, &dir).await {
        Ok(loaded) => Ok(loaded),
        Err(err) => match read_cache(&dir) {
            Some((manifest, body)) => Ok(Loaded {
                items_json: gunzip(&body)?,
                manifest,
                source: "cache (offline)".into(),
                warning: Some(err),
            }),
            None => Err(err),
        },
    }
}

#[tauri::command]
pub fn data_source() -> String {
    base()
}
