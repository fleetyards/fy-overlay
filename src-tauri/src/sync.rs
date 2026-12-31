//! Syncs the telemetry records to Fleetyards (docs/game-sync.md,
//! fleetyards/fleetyards#6631).
//!
//! Records are only kept while an account is connected and sync is on. They
//! wait in a queue on disk until Fleetyards accepts them, so nothing is lost
//! while the game runs offline or the endpoint is down. Records from an
//! in-game player other than the account's RSI handle are never uploaded.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, Mutex};
use uuid::Uuid;

use crate::auth::{self, AuthError, Tokens};
use crate::blueprints;
use crate::session::{Contract, Output, Session, Wallet};
use crate::telemetry::{self, Event, TelemetryStatus};

/// Wallet and contract changes are batched to at most one upload per this.
const SLOW_FLUSH: i64 = 15 * 60;
const MAX_BATCH: usize = 50;
const MAX_QUEUE: usize = 500;
const MAX_REJECTED: usize = 10;
/// How long the panel shows a refused flight.
const REJECTED_DAYS: i64 = 7;
const ISSUE: &str = "https://github.com/fleetyards/fleetyards/issues/6631";

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Flight sessions and where ships were left.
    pub enabled: bool,
    pub wallet: bool,
    pub contract: bool,
    /// Game class name → the hangar vehicle the user picked for it.
    pub vehicle_choices: HashMap<String, String>,
    /// Class names the user doesn't want suggested for the hangar.
    pub dismissed: HashSet<String>,
    /// Blueprints received in game, read from its logs.
    pub blueprints: bool,
    /// The kill-on-sight list.
    pub enemies: bool,
    /// The saved markers.
    pub markers: bool,
    /// The folder that holds LIVE and the other channels, from the last time the game ran.
    pub game_dir: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true,
            wallet: false,
            contract: false,
            vehicle_choices: HashMap::new(),
            dismissed: HashSet::new(),
            blueprints: true,
            enemies: true,
            markers: true,
            game_dir: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintOption {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub owned: bool,
}

/// A name that more than one blueprint has, such as an armour's colourways.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintChoice {
    pub name: String,
    pub options: Vec<BlueprintOption>,
}

#[derive(Deserialize)]
struct NameMatch {
    name: String,
    blueprints: Vec<BlueprintOption>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct BlueprintState {
    /// Name keys that are in the hangar, or that the user picked a blueprint for.
    done: HashSet<String>,
    /// Names Fleetyards doesn't know yet. Looked up again on every read, since the catalogue grows.
    unmatched: Vec<String>,
    /// Name keys already reported to Fleetyards as missing.
    reported: HashSet<String>,
    choices: Vec<BlueprintChoice>,
    /// Logs in logbackups/ already read, with their size; the game doesn't write to them any more.
    read: HashMap<PathBuf, u64>,
}

/// What one answer of `blueprint-imports/match` leads to.
#[derive(Default, Debug, PartialEq)]
struct BlueprintPlan {
    slugs: Vec<String>,
    /// Names that are settled: imported now or already in the hangar.
    done: Vec<String>,
    unmatched: Vec<String>,
    choices: Vec<BlueprintChoice>,
}

impl BlueprintPlan {
    fn new(matches: Vec<NameMatch>) -> Self {
        let mut plan = BlueprintPlan::default();
        for m in matches {
            match m.blueprints.as_slice() {
                [] => plan.unmatched.push(m.name),
                [one] => {
                    if !one.owned && !plan.slugs.contains(&one.slug) {
                        plan.slugs.push(one.slug.clone());
                    }
                    plan.done.push(m.name);
                }
                all if all.iter().all(|b| b.owned) => plan.done.push(m.name),
                _ => plan.choices.push(BlueprintChoice { name: m.name, options: m.blueprints }),
            }
        }
        plan
    }
}

/// What a read of the logs found.
struct LogNames {
    names: Vec<String>,
    name_keys: Vec<(String, Vec<String>)>,
    read: HashMap<PathBuf, u64>,
}

/// Reads the LIVE and HOTFIX logs under `install`, skipping backups in `read`.
/// `extra` are names from earlier reads that are looked up again.
fn read_logs(install: &Path, read: &HashMap<PathBuf, u64>, extra: Vec<String>) -> LogNames {
    let channels = blueprints::channel_dirs(install);
    let mut translation = blueprints::Translation::default();
    for file in channels.iter().flat_map(|c| blueprints::translation_files(c)) {
        if let Ok(f) = std::fs::File::open(&file) {
            translation.read(f);
        }
    }
    let markers = blueprints::Markers::new(&translation.markers);
    let mut found = Vec::new();
    let mut done = HashMap::new();
    for channel in &channels {
        let current = crate::telemetry::resolve(channel, "Game.log");
        for log in blueprints::log_files(channel) {
            let size = std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
            let backup = log != current;
            if backup && read.get(&log) == Some(&size) {
                continue;
            }
            match blueprints::read_log(&log, &markers) {
                Ok(receipts) => {
                    found.extend(receipts.into_iter().map(|r| r.name));
                    if backup {
                        done.insert(log, size);
                    }
                }
                Err(e) => eprintln!("[sync] could not read {}: {e}", log.display()),
            }
        }
    }
    let names = blueprints::unique_names(extra.iter().chain(&found).map(String::as_str));
    let name_keys = names.iter().filter_map(|n| Some((n.clone(), translation.keys_for(n)?.to_vec()))).collect();
    LogNames { names, name_keys, read: done }
}

/// Where the launcher installs the game unless told otherwise.
fn default_game_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        let dir = PathBuf::from(r"C:\Program Files\Roberts Space Industries\StarCitizen");
        return dir.is_dir().then_some(dir);
    }
    None
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
enum ItemState {
    Pending,
    NeedsChoice,
    NeedsHangar,
}

#[derive(Serialize, Deserialize, Clone)]
struct Item {
    /// The in-game player the session belongs to; checked against the RSI handle, never sent.
    player: String,
    state: ItemState,
    session: Session,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelRef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub slug: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub class_name: String,
    pub name: String,
    pub candidates: Vec<Candidate>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub class_name: String,
    pub name: String,
    pub model: ModelRef,
}

/// A flight Fleetyards answered as `invalid`; only kept to tell the user.
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Rejected {
    pub name: String,
    pub started_at: DateTime<Utc>,
    /// When Fleetyards refused it.
    pub at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Queue {
    items: Vec<Item>,
    wallet: Option<(String, Wallet)>,
    /// `Some((player, None))`: the player stopped tracking a contract.
    contract: Option<(String, Option<Contract>)>,
    choices: Vec<Choice>,
    suggestions: Vec<Suggestion>,
    unmatched: Vec<String>,
    rejected: Vec<Rejected>,
    last_slow_flush: Option<DateTime<Utc>>,
    blueprints: BlueprintState,
}

impl Queue {
    fn pending(&self) -> usize {
        self.items.iter().filter(|i| i.state == ItemState::Pending).count()
    }

    /// Returns whether the session was logged.
    fn apply(&mut self, settings: &mut Settings, r: SessionResult, now: DateTime<Utc>) -> bool {
        let Some(idx) = self.items.iter().position(|i| i.session.id == r.session_id) else { return false };
        let class = self.items[idx].session.class_name.clone();
        let name = self.items[idx].session.name.clone();
        match r.status.as_str() {
            "logged" => {
                self.items.remove(idx);
                return true;
            }
            "ambiguous" => {
                self.items[idx].state = ItemState::NeedsChoice;
                if !self.choices.iter().any(|c| c.class_name == class) {
                    self.choices.push(Choice { class_name: class, name, candidates: r.candidates });
                }
            }
            "notInHangar" => {
                // A remembered vehicle that is gone from the hangar.
                settings.vehicle_choices.remove(&class);
                self.items[idx].session.vehicle_id = None;
                match r.model {
                    Some(model) if !settings.dismissed.contains(&class) => {
                        self.items[idx].state = ItemState::NeedsHangar;
                        if !self.suggestions.iter().any(|s| s.class_name == class) {
                            self.suggestions.push(Suggestion { class_name: class, name, model });
                        }
                    }
                    _ => {
                        self.items.remove(idx);
                    }
                }
            }
            "unmatched" => {
                self.items.remove(idx);
                if !self.unmatched.contains(&class) {
                    self.unmatched.push(class);
                    if self.unmatched.len() > 50 {
                        self.unmatched.remove(0);
                    }
                }
            }
            // Fleetyards can't store it, and resending it unchanged gives the same answer.
            "invalid" => {
                let session = self.items.remove(idx).session;
                eprintln!("[sync] Fleetyards refused a flight: {}", serde_json::to_string(&session).unwrap_or_default());
                self.rejected.push(Rejected { name, started_at: session.started_at, at: now });
                if self.rejected.len() > MAX_REJECTED {
                    self.rejected.remove(0);
                }
            }
            other => eprintln!("[sync] unknown status {other:?} for flight {}", r.session_id),
        }
        false
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub username: String,
    pub rsi_handle: Option<String>,
    /// Supports Fleetyards, or works on it.
    pub supporter: bool,
}

#[derive(Deserialize)]
struct Me {
    id: String,
    username: String,
    #[serde(alias = "rsi_handle", rename = "rsiHandle")]
    rsi_handle: Option<String>,
    #[serde(default)]
    supporter: bool,
    #[serde(default)]
    maintainer: bool,
}

impl From<Me> for Account {
    fn from(me: Me) -> Self {
        Account {
            id: me.id,
            username: me.username,
            rsi_handle: me.rsi_handle.filter(|h| !h.is_empty()),
            supporter: me.supporter || me.maintainer,
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LastSync {
    pub at: DateTime<Utc>,
    pub ok: bool,
    pub message: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub client_configured: bool,
    pub linked: bool,
    /// The login is from before the overlay asked for everything it asks for now.
    pub outdated_login: bool,
    pub connecting: bool,
    pub account: Option<Account>,
    pub settings: Settings,
    pub telemetry: TelemetryStatus,
    pub player: String,
    pub queued: usize,
    pub blocked: Option<String>,
    pub last_sync: Option<LastSync>,
    pub choices: Vec<Choice>,
    pub suggestions: Vec<Suggestion>,
    pub unmatched: Vec<String>,
    pub rejected: Vec<Rejected>,
    pub blueprint_choices: Vec<BlueprintChoice>,
    pub blueprint_sync: Option<LastSync>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClientInfo {
    name: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Upload<'a> {
    client: ClientInfo,
    sessions: Vec<&'a Session>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wallet: Option<&'a Wallet>,
    /// Absent: unchanged. `null`: no contract tracked.
    #[serde(skip_serializing_if = "Option::is_none")]
    contract: Option<Option<&'a Contract>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionResult {
    session_id: Uuid,
    status: String,
    #[serde(default)]
    candidates: Vec<Candidate>,
    model: Option<ModelRef>,
}

#[derive(Deserialize)]
struct UploadResponse {
    #[serde(default)]
    results: Vec<SessionResult>,
}

struct Inner {
    app: AppHandle,
    settings: Settings,
    queue: Queue,
    tokens: Option<Tokens>,
    linked: bool,
    connecting: bool,
    account: Option<Account>,
    telemetry: TelemetryStatus,
    player: String,
    blocked: Option<String>,
    last_sync: Option<LastSync>,
    next_attempt: DateTime<Utc>,
    backoff: i64,
    blueprint_sync: Option<LastSync>,
    reading_logs: bool,
}

pub struct SyncState(Arc<Mutex<Inner>>);

/// A login is waiting for the browser.
pub(crate) async fn connecting(app: &AppHandle) -> bool {
    match app.try_state::<SyncState>() {
        Some(state) => state.0.lock().await.connecting,
        None => false,
    }
}

pub(crate) fn file(app: &AppHandle, config: bool, name: &str) -> Option<PathBuf> {
    let mut dir = if config { app.path().app_config_dir() } else { app.path().app_data_dir() }.ok()?;
    if let Some(p) = auth::profile() {
        dir = dir.join("profiles").join(p);
    }
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join(name))
}

pub(crate) fn load<T: for<'de> Deserialize<'de> + Default>(path: Option<PathBuf>) -> T {
    path.and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn same_player(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl Inner {
    fn save_settings(&self) {
        if let Some(p) = file(&self.app, true, "sync.json") {
            let _ = std::fs::write(p, serde_json::to_vec_pretty(&self.settings).unwrap());
        }
    }

    fn save_queue(&self) {
        if let Some(p) = file(&self.app, false, "sync-queue.json") {
            let _ = std::fs::write(p, serde_json::to_vec(&self.queue).unwrap());
        }
    }

    fn status(&self) -> Status {
        Status {
            client_configured: auth::client_id().is_some(),
            linked: self.linked,
            outdated_login: self.linked && self.tokens.as_ref().is_some_and(Tokens::outdated),
            connecting: self.connecting,
            account: self.account.clone(),
            settings: self.settings.clone(),
            telemetry: self.telemetry.clone(),
            player: self.player.clone(),
            queued: self.queue.items.len(),
            blocked: self.blocked.clone(),
            last_sync: self.last_sync.clone(),
            choices: self.queue.choices.clone(),
            suggestions: self.queue.suggestions.clone(),
            unmatched: self.queue.unmatched.clone(),
            rejected: self
                .queue
                .rejected
                .iter()
                .filter(|r| (Utc::now() - r.at).num_days() < REJECTED_DAYS)
                .cloned()
                .collect(),
            blueprint_choices: self.queue.blueprints.choices.clone(),
            blueprint_sync: self.blueprint_sync.clone(),
        }
    }

    fn emit(&self) {
        let _ = self.app.emit("sync-status", self.status());
    }

    fn collecting(&self) -> bool {
        self.linked && self.settings.enabled
    }

    fn take_records(&mut self, records: Vec<Output>) {
        if !self.collecting() {
            return;
        }
        let player = self.player.clone();
        for r in records {
            match r {
                Output::Session(mut s) => {
                    s.vehicle_id = self.settings.vehicle_choices.get(&s.class_name).cloned();
                    self.queue.items.push(Item { player: player.clone(), state: ItemState::Pending, session: s });
                    self.next_attempt = Utc::now();
                }
                Output::Wallet(w) if self.settings.wallet => self.queue.wallet = Some((player.clone(), w)),
                Output::Contract { contract, .. } if self.settings.contract => self.queue.contract = Some((player.clone(), contract)),
                _ => {}
            }
        }
        if self.queue.items.len() > MAX_QUEUE {
            let drop = self.queue.items.len() - MAX_QUEUE;
            self.queue.items.drain(..drop);
        }
        self.save_queue();
    }

    async fn access_token(&mut self) -> Result<String, String> {
        if let Some(t) = &self.tokens {
            if t.expires_at > Utc::now() {
                return Ok(t.access.clone());
            }
        }
        match auth::refresh().await {
            Ok(t) => {
                let access = t.access.clone();
                self.tokens = Some(t);
                Ok(access)
            }
            Err(AuthError::Revoked(m)) => {
                self.unlink();
                Err(format!("The Fleetyards login has ended ({m}). Please connect again."))
            }
            Err(AuthError::Other(m)) => Err(m),
        }
    }

    fn unlink(&mut self) {
        self.linked = false;
        self.tokens = None;
        self.account = None;
        self.queue = Queue::default();
        self.save_queue();
        crate::squad::wake();
        crate::enemies::wake();
        crate::markers::cloud::wake();
        crate::beacons::relogin();
    }

    fn http(&self) -> reqwest::Client {
        reqwest::Client::builder()
            .user_agent(auth::user_agent())
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap()
    }

    async fn load_account(&mut self) -> Result<(), String> {
        let token = self.access_token().await?;
        let res = self
            .http()
            .get(format!("{}/users/me", auth::api_base()))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            return Err(format!("Fleetyards: HTTP {}", res.status()));
        }
        let me: Me = res.json().await.map_err(|e| e.to_string())?;
        self.account = Some(me.into());
        Ok(())
    }

    /// Why nothing can be uploaded right now, if anything stops it.
    fn upload_blocker(&self) -> Option<String> {
        if !self.linked || !self.settings.enabled {
            return None;
        }
        let account = self.account.as_ref()?;
        let Some(handle) = &account.rsi_handle else {
            return Some("Add your RSI handle to your Fleetyards profile; the overlay only syncs that player's game data.".into());
        };
        if !self.player.is_empty() && !same_player(&self.player, handle) {
            return Some(format!(
                "In game as {}, but the Fleetyards account's RSI handle is {handle}. Nothing from this player is synced.",
                self.player
            ));
        }
        None
    }

    async fn flush(&mut self, force: bool) {
        if !self.collecting() {
            return;
        }
        let now = Utc::now();
        if !force && now < self.next_attempt {
            return;
        }
        if self.account.is_none() {
            if let Err(e) = self.load_account().await {
                return self.failed(now, e);
            }
        }
        self.blocked = self.upload_blocker();
        let Some(handle) = self.account.as_ref().and_then(|a| a.rsi_handle.clone()) else { return };

        // Records from another player (a shared PC) are dropped, not held back.
        let mine = |p: &str| p.is_empty() || same_player(p, &handle);
        self.queue.items.retain(|i| mine(&i.player));
        if self.queue.wallet.as_ref().is_some_and(|(p, _)| !mine(p)) {
            self.queue.wallet = None;
        }
        if self.queue.contract.as_ref().is_some_and(|(p, _)| !mine(p)) {
            self.queue.contract = None;
        }

        let slow_due = force || self.queue.last_slow_flush.is_none_or(|t| (now - t).num_seconds() >= SLOW_FLUSH);
        let pending: Vec<&Session> =
            self.queue.items.iter().filter(|i| i.state == ItemState::Pending).map(|i| &i.session).take(MAX_BATCH).collect();
        let wallet = self.queue.wallet.as_ref().filter(|_| slow_due && self.settings.wallet).map(|(_, w)| w);
        let contract = self.queue.contract.as_ref().filter(|_| slow_due && self.settings.contract).map(|(_, c)| c.as_ref());
        if pending.is_empty() && wallet.is_none() && contract.is_none() {
            self.save_queue();
            return;
        }
        let body = serde_json::to_vec(&Upload {
            client: ClientInfo { name: "fy-overlay", version: env!("CARGO_PKG_VERSION") },
            sessions: pending,
            wallet,
            contract,
        })
        .unwrap();
        let sent_wallet = wallet.is_some();
        let sent_contract = contract.is_some();

        let token = match self.access_token().await {
            Ok(t) => t,
            Err(e) => return self.failed(now, e),
        };
        let res = self
            .http()
            .post(format!("{}/hangar/game-sync", auth::api_base()))
            .bearer_auth(token)
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .await;
        let res = match res {
            Ok(r) => r,
            Err(e) => return self.failed(now, format!("Fleetyards is not reachable: {e}")),
        };
        let status = res.status();
        match status.as_u16() {
            200..=299 => {}
            401 => {
                self.tokens = None;
                return self.failed(now, "Fleetyards refused the login; retrying with a fresh token.".into());
            }
            403 => {
                return self.failed(now, "The login lacks the game sync permission. Connect again to grant it.".into())
            }
            404 => return self.failed(now, format!("Fleetyards doesn't offer game sync yet ({ISSUE}). Records stay queued.")),
            _ => {
                let text = res.text().await.unwrap_or_default();
                return self.failed(now, format!("Fleetyards: HTTP {status} {}", text.chars().take(200).collect::<String>()));
            }
        }
        let parsed: UploadResponse = match res.json().await {
            Ok(r) => r,
            Err(e) => return self.failed(now, format!("unexpected answer from Fleetyards: {e}")),
        };

        let before = self.queue.pending();
        let mut logged = 0;
        for r in parsed.results {
            logged += self.queue.apply(&mut self.settings, r, now) as usize;
        }
        self.save_settings();
        if sent_wallet {
            self.queue.wallet = None;
        }
        if sent_contract {
            self.queue.contract = None;
        }
        if sent_wallet || sent_contract {
            self.queue.last_slow_flush = Some(now);
        }
        self.backoff = 0;
        // More than one batch goes out right away. Flights that got no usable
        // answer wait, or they would be sent again every minute.
        let pending = self.queue.pending();
        self.next_attempt = if pending > 0 && pending < before { now } else { now + chrono::Duration::seconds(SLOW_FLUSH) };
        self.last_sync = Some(LastSync {
            at: now,
            ok: true,
            message: format!("{logged} flight{} logged", if logged == 1 { "" } else { "s" }),
        });
        self.save_queue();
    }

    fn failed(&mut self, now: DateTime<Utc>, message: String) {
        self.backoff = (self.backoff * 2).clamp(300, 3600);
        self.next_attempt = now + chrono::Duration::seconds(self.backoff);
        self.last_sync = Some(LastSync { at: now, ok: false, message });
        self.save_queue();
    }

    async fn put_json(&mut self, path: &str, body: serde_json::Value) -> Result<reqwest::Response, String> {
        let token = self.access_token().await?;
        let res = self
            .http()
            .put(format!("{}{path}", auth::api_base()))
            .bearer_auth(token)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Fleetyards is not reachable: {e}"))?;
        match res.status().as_u16() {
            200..=299 => Ok(res),
            401 => {
                self.tokens = None;
                Err("Fleetyards refused the login; retrying with a fresh token.".into())
            }
            403 => Err("The login lacks the permission to change your hangar. Update its permissions above.".into()),
            status => Err(format!("Fleetyards: HTTP {status}")),
        }
    }

    async fn import_blueprints(&mut self, slugs: &[String], unmatched: &[String]) -> Result<usize, String> {
        #[derive(Deserialize)]
        struct Imported {
            imported: usize,
        }
        let body = serde_json::json!({ "slugs": slugs, "unmatchedNames": unmatched });
        let res = self.put_json("/hangar/blueprint-imports", body).await?;
        Ok(res.json::<Imported>().await.map_err(|e| format!("unexpected answer from Fleetyards: {e}"))?.imported)
    }

    /// Looks up what the logs found and imports every name that means one blueprint.
    async fn sync_blueprints(&mut self, found: LogNames) -> Result<String, String> {
        let state = &self.queue.blueprints;
        let waiting: HashSet<String> = state.choices.iter().map(|c| blueprints::name_key(&c.name)).collect();
        let names: Vec<String> = found
            .names
            .into_iter()
            .filter(|n| {
                let key = blueprints::name_key(n);
                !state.done.contains(&key) && !waiting.contains(&key)
            })
            .collect();
        if names.is_empty() {
            self.queue.blueprints.read.extend(found.read);
            return Ok("no new blueprints".into());
        }
        let name_keys: Vec<serde_json::Value> = found
            .name_keys
            .iter()
            .filter(|(n, _)| names.contains(n))
            .map(|(name, keys)| serde_json::json!({ "name": name, "keys": keys }))
            .collect();
        let mut body = serde_json::json!({ "names": names });
        if !name_keys.is_empty() {
            body["nameKeys"] = name_keys.into();
        }
        let res = self.put_json("/hangar/blueprint-imports/match", body).await?;
        let matches: Vec<NameMatch> = res.json().await.map_err(|e| format!("unexpected answer from Fleetyards: {e}"))?;
        let plan = BlueprintPlan::new(matches);

        let state = &self.queue.blueprints;
        let report: Vec<String> = plan.unmatched.iter().filter(|n| !state.reported.contains(&blueprints::name_key(n))).cloned().collect();
        let imported = if plan.slugs.is_empty() && report.is_empty() { 0 } else { self.import_blueprints(&plan.slugs, &report).await? };

        let state = &mut self.queue.blueprints;
        state.done.extend(plan.done.iter().map(|n| blueprints::name_key(n)));
        state.reported.extend(report.iter().map(|n| blueprints::name_key(n)));
        state.unmatched = plan.unmatched;
        state.choices.extend(plan.choices);
        state.read.extend(found.read);
        Ok(format!("{imported} blueprint{} added to your hangar", if imported == 1 { "" } else { "s" }))
    }

    /// Sessions waiting on `class` go out again with `vehicle_id`.
    fn release(&mut self, class: &str, vehicle_id: Option<&str>) {
        for i in self.queue.items.iter_mut().filter(|i| i.session.class_name == class && i.state != ItemState::Pending) {
            i.state = ItemState::Pending;
            i.session.vehicle_id = vehicle_id.map(str::to_string);
        }
        self.next_attempt = Utc::now();
    }
}

/// Reads the game logs and imports the blueprints in them. The logs run to
/// hundreds of megabytes, so they're read without holding the lock.
async fn read_blueprints(inner: Arc<Mutex<Inner>>) {
    let (install, read, extra) = {
        let mut s = inner.lock().await;
        if !s.linked || !s.settings.blueprints || s.reading_logs {
            return;
        }
        let Some(install) = s.settings.game_dir.clone().or_else(default_game_dir) else { return };
        s.reading_logs = true;
        (install, s.queue.blueprints.read.clone(), s.queue.blueprints.unmatched.clone())
    };
    let found = tauri::async_runtime::spawn_blocking(move || read_logs(&install, &read, extra)).await;
    let mut s = inner.lock().await;
    s.reading_logs = false;
    let Ok(found) = found else { return };
    // Switched off or disconnected while the logs were read.
    if !s.linked || !s.settings.blueprints {
        return;
    }
    let result = s.sync_blueprints(found).await;
    s.blueprint_sync = Some(match result {
        Ok(message) => LastSync { at: Utc::now(), ok: true, message },
        Err(message) => LastSync { at: Utc::now(), ok: false, message },
    });
    s.save_queue();
    s.emit();
}

fn spawn_read_blueprints(inner: &Arc<Mutex<Inner>>) {
    tauri::async_runtime::spawn(read_blueprints(inner.clone()));
}

/// `<install>/<CHANNEL>/Bin64/StarCitizen.exe` → `<install>`.
fn install_dir(exe: &Path) -> Option<PathBuf> {
    Some(exe.parent()?.parent()?.parent()?.to_path_buf())
}

pub fn start(app: &AppHandle) {
    let settings: Settings = load(file(app, true, "sync.json"));
    let queue: Queue = load(file(app, false, "sync-queue.json"));
    let linked = auth::stored_refresh_token().is_some();
    let inner = Arc::new(Mutex::new(Inner {
        app: app.clone(),
        settings,
        queue,
        tokens: None,
        linked,
        connecting: false,
        account: None,
        telemetry: TelemetryStatus { state: "no-game".into(), ..Default::default() },
        player: String::new(),
        blocked: None,
        last_sync: None,
        next_attempt: Utc::now(),
        backoff: 0,
        blueprint_sync: None,
        reading_logs: false,
    }));
    app.manage(SyncState(inner.clone()));

    let (tx, mut rx) = mpsc::channel::<Event>(64);
    tauri::async_runtime::spawn(telemetry::run(tx));
    tauri::async_runtime::spawn(async move {
        {
            let mut s = inner.lock().await;
            if s.linked {
                if let Err(e) = s.load_account().await {
                    s.last_sync = Some(LastSync { at: Utc::now(), ok: false, message: e });
                }
                s.blocked = s.upload_blocker();
            }
            s.emit();
        }
        spawn_read_blueprints(&inner);
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        loop {
            tokio::select! {
                ev = rx.recv() => {
                    let Some(ev) = ev else { break };
                    let mut s = inner.lock().await;
                    match ev {
                        Event::Status(t) => {
                            // The game closed: its last session's log is complete.
                            if t.state == "no-game" && s.telemetry.state != "no-game" {
                                spawn_read_blueprints(&inner);
                            }
                            s.telemetry = t;
                        }
                        Event::Game(exe) => {
                            let dir = install_dir(&exe);
                            if dir.is_some() && dir != s.settings.game_dir {
                                s.settings.game_dir = dir;
                                s.save_settings();
                                spawn_read_blueprints(&inner);
                            }
                        }
                        Event::Player(p) => {
                            s.player = p;
                            s.blocked = s.upload_blocker();
                        }
                        Event::Records(r) => {
                            s.take_records(r);
                            s.flush(false).await;
                        }
                    }
                    s.emit();
                }
                _ = tick.tick() => {
                    let mut s = inner.lock().await;
                    s.flush(false).await;
                    s.emit();
                }
            }
        }
    });
}

/// An access token for the other modules. Refresh tokens rotate, so only this
/// module asks for new ones.
pub struct Token {
    pub access: String,
    pub scopes: Vec<String>,
    pub user_id: String,
}

pub enum TokenError {
    Unlinked,
    Other(String),
}

/// The hangar ship the player picked for a class name.
pub async fn vehicle_choice(app: &AppHandle, class_name: &str) -> Option<String> {
    app.state::<SyncState>().0.lock().await.settings.vehicle_choices.get(class_name).cloned()
}

/// `fresh`: the last token was refused, get a new one.
pub async fn token(app: &AppHandle, fresh: bool) -> Result<Token, TokenError> {
    let state = app.state::<SyncState>();
    let mut s = state.0.lock().await;
    if !s.linked {
        return Err(TokenError::Unlinked);
    }
    if fresh {
        s.tokens = None;
    }
    let result = s.access_token().await;
    if !s.linked {
        s.emit();
        return Err(TokenError::Unlinked);
    }
    let access = result.map_err(TokenError::Other)?;
    if s.account.is_none() {
        s.load_account().await.map_err(TokenError::Other)?;
    }
    let scopes = s.tokens.as_ref().map(|t| t.scopes.clone()).unwrap_or_default();
    let user_id = s.account.as_ref().map(|a| a.id.clone()).unwrap_or_default();
    Ok(Token { access, scopes, user_id })
}

pub async fn linked(app: &AppHandle) -> bool {
    app.state::<SyncState>().0.lock().await.linked
}

pub async fn enemies_enabled(app: &AppHandle) -> bool {
    app.state::<SyncState>().0.lock().await.settings.enemies
}

pub async fn markers_enabled(app: &AppHandle) -> bool {
    app.state::<SyncState>().0.lock().await.settings.markers
}

type Cmd<T> = Result<T, String>;

#[tauri::command]
pub async fn sync_status(state: tauri::State<'_, SyncState>) -> Cmd<Status> {
    Ok(state.0.lock().await.status())
}

/// Asks Fleetyards for the account again: the player may have become a supporter.
#[tauri::command]
pub async fn sync_account(state: tauri::State<'_, SyncState>) -> Cmd<Status> {
    let mut s = state.0.lock().await;
    if s.linked {
        let result = s.load_account().await;
        s.emit();
        result?;
    }
    Ok(s.status())
}

/// Also used while connected, to grant new permissions: unlike a disconnect,
/// that keeps the flights waiting for their upload.
#[tauri::command]
pub async fn sync_connect(app: AppHandle, state: tauri::State<'_, SyncState>) -> Cmd<Status> {
    {
        let mut s = state.0.lock().await;
        if s.connecting {
            return Err("A login is already open in the browser.".into());
        }
        s.connecting = true;
        s.emit();
    }
    // Not holding the lock while the browser is open.
    let result = auth::login(|url| {
        use tauri_plugin_opener::OpenerExt;
        app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
    })
    .await;
    let mut s = state.0.lock().await;
    s.connecting = false;
    let out = match result {
        Ok(tokens) => {
            s.tokens = Some(tokens);
            s.linked = true;
            let before = s.account.take();
            let r = s.load_account().await;
            // Another account this time: what waits belongs to the first one.
            if matches!((&before, &s.account), (Some(b), Some(a)) if b.id != a.id) {
                s.queue = Queue::default();
                s.save_queue();
            }
            s.blocked = s.upload_blocker();
            crate::squad::wake();
            crate::enemies::wake();
            crate::markers::cloud::wake();
            crate::beacons::relogin();
            r
        }
        Err(e) => Err(e.to_string()),
    };
    s.emit();
    if out.is_ok() {
        spawn_read_blueprints(&state.0);
    }
    out.map(|_| s.status())
}

#[tauri::command]
pub async fn sync_disconnect(state: tauri::State<'_, SyncState>) -> Cmd<Status> {
    auth::disconnect().await;
    let mut s = state.0.lock().await;
    s.unlink();
    s.blocked = None;
    s.last_sync = None;
    s.emit();
    Ok(s.status())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Toggles {
    enabled: bool,
    wallet: bool,
    contract: bool,
    blueprints: bool,
    enemies: bool,
    markers: bool,
}

#[tauri::command]
pub async fn sync_set_settings(state: tauri::State<'_, SyncState>, toggles: Toggles) -> Cmd<Status> {
    let mut s = state.0.lock().await;
    s.settings.enabled = toggles.enabled;
    s.settings.wallet = toggles.wallet;
    s.settings.contract = toggles.contract;
    let read_logs = toggles.blueprints && !s.settings.blueprints;
    s.settings.blueprints = toggles.blueprints;
    let enemies_changed = toggles.enemies != s.settings.enemies;
    s.settings.enemies = toggles.enemies;
    let markers_changed = toggles.markers != s.settings.markers;
    s.settings.markers = toggles.markers;
    // Switching something off also drops what was waiting for it.
    if !toggles.enabled {
        s.queue.items.clear();
        s.queue.choices.clear();
        s.queue.suggestions.clear();
    }
    if !toggles.wallet {
        s.queue.wallet = None;
    }
    if !toggles.contract {
        s.queue.contract = None;
    }
    if !toggles.blueprints {
        s.queue.blueprints.choices.clear();
        s.blueprint_sync = None;
    }
    s.blocked = s.upload_blocker();
    s.save_settings();
    s.save_queue();
    s.emit();
    if enemies_changed {
        crate::enemies::wake();
    }
    if markers_changed {
        crate::markers::cloud::wake();
    }
    if read_logs {
        spawn_read_blueprints(&state.0);
    }
    Ok(s.status())
}

#[tauri::command]
pub async fn sync_now(state: tauri::State<'_, SyncState>) -> Cmd<Status> {
    let mut s = state.0.lock().await;
    s.flush(true).await;
    s.emit();
    spawn_read_blueprints(&state.0);
    Ok(s.status())
}

#[tauri::command]
pub async fn sync_choose_vehicle(state: tauri::State<'_, SyncState>, class_name: String, vehicle_id: String) -> Cmd<Status> {
    let mut s = state.0.lock().await;
    s.settings.vehicle_choices.insert(class_name.clone(), vehicle_id.clone());
    s.queue.choices.retain(|c| c.class_name != class_name);
    s.release(&class_name, Some(&vehicle_id));
    s.save_settings();
    s.flush(true).await;
    s.emit();
    Ok(s.status())
}

#[derive(Deserialize)]
struct Created {
    id: String,
}

#[tauri::command]
pub async fn sync_add_vehicle(state: tauri::State<'_, SyncState>, class_name: String) -> Cmd<Status> {
    let mut s = state.0.lock().await;
    let model = s
        .queue
        .suggestions
        .iter()
        .find(|x| x.class_name == class_name)
        .map(|x| x.model.clone())
        .ok_or("That suggestion is gone.")?;
    let token = s.access_token().await?;
    let res = s
        .http()
        .post(format!("{}/vehicles", auth::api_base()))
        .bearer_auth(token)
        .json(&serde_json::json!({ "modelId": model.id, "boughtVia": "ingame", "wanted": false }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if res.status() == reqwest::StatusCode::FORBIDDEN {
        return Err("The login lacks the permission to add ships. Update its permissions above.".into());
    }
    if !res.status().is_success() {
        return Err(format!("Fleetyards could not add {}: HTTP {}", model.name, res.status()));
    }
    let created: Created = res.json().await.map_err(|e| e.to_string())?;
    s.settings.vehicle_choices.insert(class_name.clone(), created.id.clone());
    s.queue.suggestions.retain(|x| x.class_name != class_name);
    s.release(&class_name, Some(&created.id));
    s.save_settings();
    s.flush(true).await;
    s.emit();
    Ok(s.status())
}

#[tauri::command]
pub async fn sync_dismiss(state: tauri::State<'_, SyncState>, class_name: String) -> Cmd<Status> {
    let mut s = state.0.lock().await;
    s.settings.dismissed.insert(class_name.clone());
    s.queue.suggestions.retain(|x| x.class_name != class_name);
    s.queue.choices.retain(|x| x.class_name != class_name);
    s.queue.items.retain(|i| !(i.session.class_name == class_name && i.state != ItemState::Pending));
    s.save_settings();
    s.save_queue();
    s.emit();
    Ok(s.status())
}

/// `slugs`: the blueprints the user received under `name`; empty for none of them.
#[tauri::command]
pub async fn sync_choose_blueprint(state: tauri::State<'_, SyncState>, name: String, slugs: Vec<String>) -> Cmd<Status> {
    let mut s = state.0.lock().await;
    let choice = s.queue.blueprints.choices.iter().find(|c| c.name == name).cloned().ok_or("That question is gone.")?;
    if slugs.iter().any(|slug| !choice.options.iter().any(|o| &o.slug == slug)) {
        return Err("That blueprint isn't one of the options.".into());
    }
    if !slugs.is_empty() {
        s.import_blueprints(&slugs, &[]).await?;
    }
    s.queue.blueprints.choices.retain(|c| c.name != name);
    s.queue.blueprints.done.insert(blueprints::name_key(&name));
    s.save_queue();
    s.emit();
    Ok(s.status())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue() -> (Queue, Uuid) {
        let id = Uuid::new_v4();
        let session = Session {
            id,
            class_name: "ANVL_Asgard".into(),
            name: "Anvil Asgard".into(),
            manufacturer: String::new(),
            vehicle_type: "spaceship".into(),
            crew_role: "pilot".into(),
            game_version: "5.0.205".into(),
            channel: "ptu".into(),
            started_at: Utc::now(),
            ended_at: Utc::now(),
            start_location: None,
            end_location: None,
            quantum_jumps: Vec::new(),
            vehicle_id: None,
        };
        let items = vec![Item { player: "Pilot".into(), state: ItemState::Pending, session }];
        (Queue { items, ..Default::default() }, id)
    }

    #[test]
    fn supporters_and_maintainers_get_the_supporter_looks() {
        let account = |json: &str| Account::from(serde_json::from_str::<Me>(json).unwrap());
        assert!(!account(r#"{ "id": "1", "username": "a" }"#).supporter);
        assert!(!account(r#"{ "id": "1", "username": "a", "supporter": false, "maintainer": false, "supporterTier": 0 }"#).supporter);
        assert!(account(r#"{ "id": "1", "username": "a", "supporter": true, "supporterTier": 1 }"#).supporter);
        assert!(account(r#"{ "id": "1", "username": "a", "maintainer": true }"#).supporter);
    }

    /// Answers in the shape Fleetyards sends (`results` of fleetyards/fleetyards#6827).
    fn answer(q: &mut Queue, id: Uuid, rest: &str) -> bool {
        let json = format!(r#"{{"sessions":[],"results":[{{"sessionId":"{id}","vehicleId":null,"logEntryId":null,{rest}}}]}}"#);
        let mut parsed: UploadResponse = serde_json::from_str(&json).unwrap();
        q.apply(&mut Settings::default(), parsed.results.remove(0), Utc::now())
    }

    #[test]
    fn logged_leaves_the_queue() {
        let (mut q, id) = queue();
        assert!(answer(&mut q, id, r#""status":"logged","candidates":[]"#));
        assert!(q.items.is_empty() && q.rejected.is_empty());
    }

    #[test]
    fn invalid_leaves_the_queue_and_is_shown() {
        let (mut q, id) = queue();
        assert!(!answer(&mut q, id, r#""status":"invalid","candidates":[]"#));
        assert!(q.items.is_empty());
        assert_eq!(q.rejected.len(), 1);
        assert_eq!(q.rejected[0].name, "Anvil Asgard");
    }

    #[test]
    fn an_unknown_status_keeps_the_flight() {
        let (mut q, id) = queue();
        assert!(!answer(&mut q, id, r#""status":"somethingNew","candidates":[]"#));
        assert_eq!(q.pending(), 1);
    }

    /// Answers in the shape `PUT /v1/hangar/blueprint-imports/match` sends.
    fn plan(json: &str) -> BlueprintPlan {
        BlueprintPlan::new(serde_json::from_str(json).unwrap())
    }

    #[test]
    fn a_name_with_one_blueprint_is_imported_unless_owned() {
        let p = plan(
            r#"[{"name":"5CA 'Akura'","blueprints":[{"slug":"akura","name":"5CA 'Akura'","owned":false,"wanted":true}]},
                {"name":"Rifle","blueprints":[{"slug":"rifle","name":"Rifle","owned":true,"wanted":false}]}]"#,
        );
        assert_eq!(p.slugs, ["akura"]);
        assert_eq!(p.done, ["5CA 'Akura'", "Rifle"]);
        assert!(p.unmatched.is_empty() && p.choices.is_empty());
    }

    #[test]
    fn a_shared_name_is_asked_about_and_an_unknown_one_reported() {
        let p = plan(
            r#"[{"name":"Argus Helmet","blueprints":[{"slug":"a","name":"Argus Helmet","owned":false,"wanted":false},{"slug":"b","name":"Argus Helmet","owned":true,"wanted":false}]},
                {"name":"Owned Twice","blueprints":[{"slug":"c","name":"Owned Twice","owned":true,"wanted":false},{"slug":"d","name":"Owned Twice","owned":true,"wanted":false}]},
                {"name":"Nothing Like It","blueprints":[]}]"#,
        );
        assert!(p.slugs.is_empty());
        assert_eq!(p.choices.len(), 1);
        assert_eq!(p.choices[0].options.len(), 2);
        assert_eq!(p.done, ["Owned Twice"]);
        assert_eq!(p.unmatched, ["Nothing Like It"]);
    }

    #[test]
    fn older_settings_read_blueprints_by_default() {
        let s: Settings = serde_json::from_str(r#"{"enabled":true,"wallet":true}"#).unwrap();
        assert!(s.blueprints && s.wallet && !s.contract);
    }

    #[test]
    fn reads_the_logs_of_live_and_hotfix_only() {
        let install = std::env::temp_dir().join(format!("fy-overlay-install-{}", std::process::id()));
        let line = |name: &str| format!("<x> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {name}: \" [1] to queue.");
        for (channel, name) in [("LIVE", "Aspis"), ("HOTFIX", "Aither"), ("PTU", "Ptu Only")] {
            let dir = install.join(channel).join("logbackups");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(install.join(channel).join("Game.log"), line(name)).unwrap();
            std::fs::write(dir.join("old.log"), line("Old")).unwrap();
        }
        let found = read_logs(&install, &HashMap::new(), vec!["Earlier".into()]);
        assert_eq!(found.names, ["Earlier", "Old", "Aspis", "Aither"]);
        // Backups are only read once; Game.log every time.
        let again = read_logs(&install, &found.read, Vec::new());
        assert_eq!(again.names, ["Aspis", "Aither"]);
        std::fs::remove_dir_all(install).unwrap();
    }

    #[test]
    fn ambiguous_and_not_in_hangar_wait_for_the_user() {
        let (mut q, id) = queue();
        answer(&mut q, id, r#""status":"ambiguous","candidates":[{"id":"a","name":"Asgard (1)"},{"id":"b","name":"Asgard (2)"}]"#);
        assert_eq!((q.pending(), q.items.len(), q.choices[0].candidates.len()), (0, 1, 2));
        let (mut q, id) = queue();
        answer(&mut q, id, r#""status":"notInHangar","candidates":[],"model":{"id":"m","name":"Asgard","slug":"asgard"}"#);
        assert_eq!((q.pending(), q.items.len(), q.suggestions.len()), (0, 1, 1));
    }
}
