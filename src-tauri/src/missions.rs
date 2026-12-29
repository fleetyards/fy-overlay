//! The contracts the player has accepted in the game, from its `Game.log`: the
//! telemetry only knows the tracked one. What they can bring, reputation and
//! blueprints, comes from the mission catalogue on Fleetyards.
//!
//! The lines this reads are the same in every language of the game; only the
//! texts in them are not. A contract without an ending goes once the player
//! leaves the server: those that are kept are accepted again on the next one.
//!
//! Only the dashboard shows them. Fleetyards is asked for a contract by its
//! name in the game files, without the account; nothing else leaves here.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{auth, blueprints};

const POLL: Duration = Duration::from_secs(1);
const CHUNK: u64 = 1 << 20;
const RETRY: Duration = Duration::from_secs(300);
/// A contract with more is odd, and nobody would read them.
const MAX_OBJECTIVES: usize = 100;
const NOBODY: &str = "00000000-0000-0000-0000-000000000000";
const ADDED: &str = "<SHUDEvent_OnNotification> Added notification \"";

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Active,
    Completed,
    Failed,
    /// Of a contract: abandoned. Of an objective: no longer asked for.
    Withdrawn,
}

impl State {
    /// "MISSION_STATE_COMPLETED", "MISSION_OBJECTIVE_STATE_INPROGRESS" …
    fn parse(state: &str) -> Self {
        match state.rsplit('_').next() {
            Some("COMPLETED") => State::Completed,
            Some("FAILED") => State::Failed,
            Some("INPROGRESS") => State::Active,
            _ => State::Withdrawn,
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Objective {
    #[serde(skip)]
    id: String,
    text: String,
    state: State,
}

/// How the game files name a contract.
#[derive(Clone, Debug, PartialEq)]
struct Definition {
    id: String,
    generator: String,
    contract: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Mission {
    id: String,
    title: String,
    state: State,
    /// Those the game told the player about.
    objectives: Vec<Objective>,
    details: Option<Details>,
    #[serde(skip)]
    definition: Option<Definition>,
    /// How the game's language says "Contract Accepted".
    #[serde(skip)]
    accepted: String,
}

impl Mission {
    fn new(id: String, accepted: String, text: &str, definition: Option<Definition>) -> Self {
        Mission { id, title: title(text).into(), state: State::Active, objectives: Vec::new(), details: None, definition, accepted }
    }
}

/// What Fleetyards knows about a contract.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Details {
    name: Option<String>,
    giver: Option<String>,
    reputation: Vec<Reputation>,
    /// It can give one of these.
    blueprints: Vec<String>,
    url: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
struct Reputation {
    amount: i64,
    with: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reward {
    kind: String,
    amount: Option<f64>,
    org_name: Option<String>,
    outcome: Option<String>,
}

/// `GET /v1/missions/{slug}`, as far as it is used.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    sc_ref: String,
    slug: String,
    name: Option<String>,
    org: Option<Named>,
    #[serde(default)]
    rewards: Vec<Reward>,
    #[serde(default)]
    blueprints: Vec<Named>,
}

impl Entry {
    fn details(self, site: &str) -> Details {
        let reputation = |r: Reward| {
            let amount = r.amount.filter(|a| r.kind == "reputation" && *a > 0.0 && r.outcome.as_deref().is_none_or(|o| o == "completed"))?;
            Some(Reputation { amount: amount as i64, with: r.org_name })
        };
        Details {
            url: format!("{site}/missions/{}", self.slug),
            name: self.name,
            giver: self.org.map(|o| o.name),
            reputation: self.rewards.into_iter().filter_map(reputation).collect(),
            blueprints: self.blueprints.into_iter().map(|b| b.name).collect(),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Line {
    /// The first the log has of most contracts.
    Defined { mission: String, definition: Definition },
    /// A notification about a contract, or about one of its objectives.
    Told { mission: String, objective: Option<String>, what: String, text: String },
    Objective { mission: String, objective: String, state: State },
    Ended { mission: String, state: State },
    LeftServer,
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    text.split_once(start)?.1.split_once(end).map(|(found, _)| found.trim())
}

fn word<'a>(text: &'a str, before: &str) -> Option<&'a str> {
    text.split_once(before)?.1.split_whitespace().next()
}

fn parse(line: &str) -> Option<Line> {
    if line.contains("<CLocalMissionPhaseMarker::CreateMarker>") {
        let mission = between(line, "missionId [", "]")?.to_string();
        let definition = Definition {
            id: line.split_once("contractDefinitionId")?.1.split_once('[')?.1.split_once(']')?.0.to_string(),
            generator: between(line, "generator name [", "]")?.to_string(),
            contract: between(line, ", contract [", "]")?.to_string(),
        };
        return Some(Line::Defined { mission, definition });
    }
    if let Some((_, rest)) = line.split_once(ADDED) {
        // `Contract Accepted:  Break Supply Chain <EM4>[175 Rep]</EM4>: " [31] to queue. …`
        let (text, rest) = rest.split_once("\" [")?;
        let mission = between(rest, "MissionId: [", "]").filter(|m| !m.is_empty() && *m != NOBODY)?.to_string();
        let objective = between(rest, "ObjectiveId: [", "]").filter(|o| !o.is_empty()).map(str::to_string);
        let text = blueprints::plain_text(text);
        let (what, text) = text.split_once(':')?;
        let text = text.trim().trim_end_matches(':').trim().to_string();
        return Some(Line::Told { mission, objective, what: what.trim().to_string(), text });
    }
    if line.contains("<ObjectiveUpserted>") || line.contains("<ObjectiveComplete>") {
        let (mission, objective) = (word(line, "mission_id ")?.to_string(), word(line, "objective_id ")?.to_string());
        return Some(Line::Objective { mission, objective, state: State::parse(word(line, " - state ")?) });
    }
    if line.contains("<MissionEnded>") {
        return Some(Line::Ended { mission: word(line, "mission_id ")?.to_string(), state: State::parse(word(line, "mission_state ")?) });
    }
    line.contains("> [Notice] <Channel Disconnected>").then_some(Line::LeftServer)
}

/// "Break Supply Chain [175 Rep]" → "Break Supply Chain": the details have it,
/// with whom.
fn title(text: &str) -> &str {
    match text.rsplit_once(" [") {
        Some((title, tag)) if tag.ends_with(']') && tag.starts_with(|c: char| c.is_ascii_digit()) => title.trim(),
        _ => text,
    }
}

#[derive(Default)]
struct Log {
    missions: Vec<Mission>,
    /// Of contracts nothing else is known of yet.
    definitions: HashMap<String, Definition>,
    /// What was said about contracts not known to be accepted, and how. Only in
    /// other languages: English says which are.
    said: HashMap<String, (String, String)>,
    path: Option<PathBuf>,
    /// How far it is read.
    read: u64,
    /// What the last read cut off.
    rest: Vec<u8>,
    /// A notification can go over several lines.
    unfinished: String,
    version: u64,
}

impl Log {
    fn clear(&mut self) {
        *self = Log { path: self.path.take(), version: self.version + 1, ..Default::default() };
    }

    fn mission(&mut self, id: &str) -> Option<&mut Mission> {
        self.missions.iter_mut().find(|m| m.id == id)
    }

    fn take(&mut self, line: Line) {
        self.version += 1;
        match line {
            Line::Defined { mission, definition } => {
                if let Some(m) = self.mission(&mission) {
                    m.definition = Some(definition);
                } else if let Some((what, text)) = self.said.remove(&mission) {
                    self.missions.push(Mission::new(mission, what, &text, Some(definition)));
                } else {
                    self.definitions.insert(mission, definition);
                }
            }
            Line::Told { mission, objective: None, what, text } => {
                if let Some(m) = self.mission(&mission) {
                    // Accepted again after a reconnect: what there is to do is
                    // told again too.
                    if m.state == State::Active && m.accepted == what {
                        m.objectives.clear();
                    }
                    return;
                }
                // Other languages say it differently, but only an accepted
                // contract has markers.
                let definition = self.definitions.remove(&mission);
                if what == "Contract Accepted" || definition.is_some() {
                    self.missions.push(Mission::new(mission, what, &text, definition));
                } else if !what.starts_with("Contract ") {
                    self.said.insert(mission, (what, text));
                }
            }
            Line::Told { mission, objective: Some(id), what, text } => {
                let Some(m) = self.mission(&mission) else { return };
                let over = match what.as_str() {
                    "Objective Complete" => Some(State::Completed),
                    "Objective Failed" => Some(State::Failed),
                    "Objective Withdrawn" => Some(State::Withdrawn),
                    _ => None,
                };
                let room = m.objectives.len() < MAX_OBJECTIVES;
                match m.objectives.iter_mut().find(|o| o.id == id) {
                    Some(o) => {
                        let again = !o.text.is_empty();
                        if !again {
                            o.text = text;
                        }
                        if o.state == State::Active {
                            // The second time it is over, in any language.
                            o.state = over.unwrap_or(if again && what != "New Objective" { State::Completed } else { State::Active });
                        }
                    }
                    None if room => m.objectives.push(Objective { id, text, state: over.unwrap_or(State::Active) }),
                    None => {}
                }
            }
            Line::Objective { mission, objective: id, state } => {
                let Some(m) = self.mission(&mission) else { return };
                let room = m.objectives.len() < MAX_OBJECTIVES;
                match m.objectives.iter_mut().find(|o| o.id == id) {
                    Some(o) => o.state = state,
                    None if room => m.objectives.push(Objective { id, text: String::new(), state }),
                    None => {}
                }
            }
            Line::Ended { mission, state } => {
                self.definitions.remove(&mission);
                if let Some(m) = self.mission(&mission) {
                    m.state = state;
                }
            }
            Line::LeftServer => {
                self.definitions.clear();
                self.said.clear();
                self.missions.retain(|m| m.state != State::Active);
            }
        }
    }

    fn add(&mut self, bytes: &[u8]) {
        self.rest.extend_from_slice(bytes);
        let Some(end) = self.rest.iter().rposition(|b| *b == b'\n') else { return };
        let rest = self.rest.split_off(end + 1);
        let whole = std::mem::replace(&mut self.rest, rest);
        for line in String::from_utf8_lossy(&whole).lines() {
            if self.unfinished.is_empty() || self.unfinished.len() > 4096 {
                self.unfinished = line.to_string();
            } else {
                // The time stands before every line, also within a text.
                self.unfinished += " ";
                self.unfinished += line.strip_prefix('<').and_then(|l| l.split_once("> ")).map_or(line, |(_, l)| l);
            }
            if self.unfinished.split_once(ADDED).is_some_and(|(_, rest)| !rest.contains("\" [")) {
                continue;
            }
            let line = std::mem::take(&mut self.unfinished);
            if let Some(line) = parse(&line) {
                self.take(line);
            }
        }
    }

    /// Those with something to show, the latest first.
    fn shown(&self) -> Vec<Mission> {
        let shown = |m: &Mission| {
            let mut m = m.clone();
            m.objectives.retain(|o| !o.text.is_empty());
            m
        };
        self.missions.iter().rev().map(shown).collect()
    }
}

enum Looked {
    Found(Details),
    Unknown,
    /// Fleetyards couldn't be asked.
    Failed(Instant),
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Log) -> R) -> R {
    f(LOG.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// The running game's log; None while there is no game.
pub fn game(log: Option<&Path>) {
    with(|l| {
        if l.path.as_deref() != log {
            l.clear();
            l.path = log.map(Path::to_path_buf);
        }
    });
}

/// The contracts, and a number that changes with them.
pub fn current(known: u64) -> Option<(u64, Vec<Mission>)> {
    with(|l| (l.version != known).then(|| (l.version, l.shown())))
}

/// Reads what the game added since the last time, all of it at first.
fn poll() {
    let Some((path, start)) = with(|l| l.path.clone().map(|p| (p, l.read))) else { return };
    let Ok(mut file) = File::open(&path) else { return };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return };
    let mut at = start;
    if len < start {
        // A new game writes a new log.
        with(Log::clear);
        at = 0;
    }
    if file.seek(SeekFrom::Start(at)).is_err() {
        return;
    }
    while at < len {
        let mut bytes = Vec::new();
        match file.by_ref().take(CHUNK).read_to_end(&mut bytes) {
            Ok(n) if n > 0 => at += n as u64,
            _ => return,
        }
        let same = with(|l| {
            let same = l.path.as_ref() == Some(&path);
            if same {
                l.add(&bytes);
                l.read = at;
            }
            same
        });
        if !same {
            return;
        }
    }
}

/// What the catalogue may call a contract. The game counts some that are
/// otherwise the same ("…_2"), and equal names have their id at the end.
fn slugs(d: &Definition) -> Vec<String> {
    let slug = |text: &str| {
        let words: Vec<_> = text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
        words.join("-").to_ascii_lowercase()
    };
    let counted = d.contract.rsplit_once('_').filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let mut names: Vec<_> = counted.map(|(name, _)| name).into_iter().chain([d.contract.as_str()]).map(|c| slug(&format!("{}_{c}", d.generator))).collect();
    names.extend(names.clone().iter().map(|n| format!("{n}-{}", d.id.replace('-', ""))));
    names
}

async fn look_up(definition: &Definition) -> Looked {
    for slug in slugs(definition) {
        let res = reqwest::Client::new()
            .get(format!("{}/missions/{slug}", auth::api_base()))
            .header("User-Agent", auth::user_agent())
            .timeout(Duration::from_secs(15))
            .send()
            .await;
        let Ok(res) = res else { return Looked::Failed(Instant::now()) };
        if res.status() == 404 {
            continue;
        }
        if !res.status().is_success() {
            return Looked::Failed(Instant::now());
        }
        match res.json::<Entry>().await {
            Ok(entry) if entry.sc_ref.eq_ignore_ascii_case(&definition.id) => return Looked::Found(entry.details(&auth::site())),
            // One of the same name.
            Ok(_) => {}
            Err(e) if e.is_decode() => return Looked::Unknown,
            Err(_) => return Looked::Failed(Instant::now()),
        }
    }
    Looked::Unknown
}

/// Fills in what the catalogue knows; one question per contract and game.
async fn complete(looked: &mut HashMap<String, Looked>) {
    let open: Vec<Definition> = with(|l| l.missions.iter().filter(|m| m.details.is_none()).filter_map(|m| m.definition.clone()).collect());
    for definition in open {
        let ask = match looked.get(&definition.id) {
            None => true,
            Some(Looked::Failed(at)) => at.elapsed() > RETRY,
            Some(_) => false,
        };
        if ask {
            looked.insert(definition.id.clone(), look_up(&definition).await);
        }
        let Some(Looked::Found(details)) = looked.get(&definition.id) else { continue };
        with(|l| {
            for m in l.missions.iter_mut().filter(|m| m.details.is_none() && m.definition.as_ref().is_some_and(|d| d.id == definition.id)) {
                m.details = Some(details.clone());
            }
            l.version += 1;
        });
    }
}

fn ticks() -> tokio::time::Interval {
    let mut tick = tokio::time::interval(POLL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    tick
}

/// The dashboard is the only one to show them.
pub fn start() {
    tauri::async_runtime::spawn(async {
        let mut tick = ticks();
        loop {
            tick.tick().await;
            if crate::dashboard::busy() {
                tauri::async_runtime::spawn_blocking(poll).await.ok();
            }
        }
    });
    // On its own, so that a slow Fleetyards doesn't hold up the log.
    tauri::async_runtime::spawn(async {
        let mut tick = ticks();
        let mut looked = HashMap::new();
        loop {
            tick.tick().await;
            if crate::dashboard::busy() {
                complete(&mut looked).await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "11111111-2222-3333-4444-555555555555";
    const GOAL: &str = "aaaaaaaa-0000-0000-0000-000000000001";

    fn marker() -> String {
        format!("<2026-12-28T14:40:28.099Z> [Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{ID}], generator name [NorthRock_CareerBoard], contract [CB_MG_R_Attack_Single_2], contractDefinitionId[4048a43b-0c2a-48eb-8210-1994ac4e98c8], objectiveId [{GOAL}], markerEntityId [1], zoneHostId [2], position [x: 1, y: 2, z: 3] [Team_MissionFeatures][Missions]\n")
    }

    fn told(text: &str, objective: &str) -> String {
        format!("<2026-12-28T14:40:28.105Z> [Notice] <SHUDEvent_OnNotification> Added notification \"{text}: \" [31] to queue. New queue size: 1, MissionId: [{ID}], ObjectiveId: [{objective}] [Team_CoreGameplayFeatures][Missions][Comms]\n<2026-12-28T14:40:28.105Z>    \"{text}: \" [31]\n")
    }

    fn pushed(what: &str) -> String {
        format!("<2026-12-28T15:05:40.631Z> [Notice] {what} [Team_GameServices][Missions]\n")
    }

    fn read(parts: &[String]) -> Log {
        let mut log = Log::default();
        log.add(parts.concat().as_bytes());
        log
    }

    #[test]
    fn follows_a_contract_to_its_end() {
        let mut log = read(&[marker(), told("Contract Accepted:  Break Supply Chain <EM4>[175 Rep]</EM4>", ""), told("New Objective: Go to Fort Marius", GOAL)]);
        let m = log.shown().remove(0);
        assert_eq!((m.title.as_str(), m.state), ("Break Supply Chain", State::Active));
        assert_eq!((m.objectives[0].text.as_str(), m.objectives[0].state), ("Go to Fort Marius", State::Active));

        // In pieces, and a text over two lines.
        let more = [
            pushed(&format!("<ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id {ID} - objective_id hidden - state MISSION_OBJECTIVE_STATE_INPROGRESS - created 1 - flags=Hidden|")),
            pushed(&format!("<ObjectiveComplete> Received ObjectiveComplete push message for: mission_id {ID} - objective_id {GOAL} - state MISSION_OBJECTIVE_STATE_COMPLETED")),
            told("New Objective: Destroy\n<2026-12-28T15:05:40.631Z> all supplies", "second"),
        ]
        .concat();
        let (a, b) = more.as_bytes().split_at(150);
        log.add(a);
        log.add(b);
        let m = log.shown().remove(0);
        let seen: Vec<_> = m.objectives.iter().map(|o| (o.text.as_str(), o.state)).collect();
        assert_eq!(seen, [("Go to Fort Marius", State::Completed), ("Destroy all supplies", State::Active)]);

        log.add(pushed(&format!("<MissionEnded> Received MissionEnded push message for: mission_id {ID} - mission_state MISSION_STATE_FAILED")).as_bytes());
        assert_eq!(log.shown()[0].state, State::Failed);
    }

    #[test]
    fn other_languages_work_through_the_marker() {
        assert_eq!(read(&[marker(), told("Auftrag angenommen: Nachschub zerstören", "")]).shown()[0].title, "Nachschub zerstören");
        // The marker can be late.
        assert_eq!(read(&[told("Auftrag angenommen: Nachschub zerstören", ""), marker()]).shown()[0].title, "Nachschub zerstören");
        // Offered, not accepted.
        assert!(read(&[told("Contract Available: Rental Offer", "")]).shown().is_empty());
    }

    #[test]
    fn an_objective_told_again_is_over() {
        let start = [marker(), told("Contract Accepted: Work", ""), told("New Objective: Go there", GOAL)].concat();
        let state = |more: &str| read(&[start.clone(), told(more, GOAL)]).shown()[0].objectives[0].state;
        assert_eq!(state("Objective Complete: Go there\n<2026-12-28T15:05:40.631Z> "), State::Completed);
        assert_eq!(state("Ziel erreicht: Go there"), State::Completed);
        assert_eq!(state("Objective Withdrawn: Go there"), State::Withdrawn);
        assert_eq!(state("New Objective: Go there"), State::Active);
        assert_eq!(state("Objective Failed: Go there"), State::Failed);
        let late = read(&[marker(), told("Contract Accepted: Work", ""), told("Objective Complete: Go there", GOAL)]);
        assert_eq!(late.shown()[0].objectives[0].state, State::Completed);
        // Other news about the contract change nothing.
        assert_eq!(read(&[start.clone(), told("Contract Updated: Work", "")]).shown()[0].objectives.len(), 1);
        // After a reconnect everything is told again, under new ids.
        let again = read(&[start.clone(), told("Contract Accepted: Work", ""), told("New Objective: Go there", "new")]);
        assert_eq!(again.shown()[0].objectives.len(), 1);
    }

    #[test]
    fn leaving_the_server_ends_what_is_open() {
        let accepted = [marker(), told("Contract Accepted: Work", "")].concat();
        let left = pushed("<Channel Disconnected> cause=1");
        assert!(read(&[accepted.clone(), left.clone()]).shown().is_empty());
        assert_eq!(read(&[accepted.clone(), left.clone(), accepted.clone()]).shown().len(), 1);
        let ended = pushed(&format!("<MissionEnded> Received MissionEnded push message for: mission_id {ID} - mission_state MISSION_STATE_COMPLETED"));
        assert_eq!(read(&[accepted, ended, left]).shown()[0].state, State::Completed);
    }

    #[test]
    fn finds_its_page_in_the_catalogue() {
        let mut d = read(&[marker(), told("Contract Accepted: Work", "")]).missions.remove(0).definition.unwrap();
        assert_eq!(slugs(&d)[..2], ["northrock-careerboard-cb-mg-r-attack-single", "northrock-careerboard-cb-mg-r-attack-single-2"]);
        d.contract = "PowerOn-Antenna_E".into();
        assert_eq!(slugs(&d), ["northrock-careerboard-poweron-antenna-e", "northrock-careerboard-poweron-antenna-e-4048a43b0c2a48eb82101994ac4e98c8"]);
    }

    #[test]
    fn keeps_what_a_completed_contract_brings() {
        let entry: Entry = serde_json::from_str(
            r#"{"scRef":"x","slug":"a-b","name":"Work","org":{"name":"Northrock"},"blueprints":[{"id":"1","name":"Helmet","slug":"h"}],"rewards":[
            {"kind":"reputation","amount":175,"orgName":"Northrock","outcome":"completed"},{"kind":"reputation","amount":100,"orgName":"Northrock","outcome":"not_completed"},{"kind":"currency","calculated":true}]}"#,
        )
        .unwrap();
        let d = entry.details("https://fleetyards.net");
        assert_eq!(d.reputation, [Reputation { amount: 175, with: Some("Northrock".into()) }]);
        assert_eq!((d.url.as_str(), d.blueprints), ("https://fleetyards.net/missions/a-b", vec!["Helmet".to_string()]));
    }

    /// Prints what a real log has: FY_OVERLAY_GAME_LOG=<Game.log> cargo test -- --ignored real_log --nocapture
    #[test]
    #[ignore]
    fn real_log() {
        let mut log = Log::default();
        log.add(&std::fs::read(std::env::var("FY_OVERLAY_GAME_LOG").unwrap()).unwrap());
        for m in log.shown() {
            println!("{:?} {} {:?}", m.state, m.title, m.objectives.iter().map(|o| (&o.text, o.state)).collect::<Vec<_>>());
        }
    }
}
