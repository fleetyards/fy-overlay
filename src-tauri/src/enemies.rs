//! The kill-on-sight list: players the user wants to recognise again, each
//! with a note. Private to the user.
//!
//! The list in `<config>/kill-on-sight.json` works without an account. With one,
//! it is the same list as on Fleetyards (docs/game-sync.md): changes made here
//! are marked until Fleetyards has them, then its list replaces this one.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::{auth, sync};

const SCOPE: &str = "game:enemies";
const MAX_NAME_LENGTH: usize = 60;
const MAX_NOTE_LENGTH: usize = 200;
/// How often to look for changes made on another computer, in seconds.
const LOOK_EVERY: u64 = 15 * 60;
/// Opening the list looks too, but not more often than this.
const LOOK_AGAIN: Duration = Duration::from_secs(60);
const BACKOFF: [u64; 4] = [30, 60, 300, 900];

/// Two windows can change the list; a change reads and writes the whole file.
/// Never held while waiting for Fleetyards.
static LOCK: Mutex<()> = Mutex::new(());

/// What Fleetyards doesn't have yet.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
enum Change {
    #[default]
    None,
    Added,
    Edited,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Enemy {
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub added_at: DateTime<Utc>,
    #[serde(default)]
    change: Change,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
struct Book {
    /// The Fleetyards account the unmarked entries come from.
    account: Option<String>,
    enemies: Vec<Enemy>,
    /// Names Fleetyards still has to remove, before it gets the marked entries.
    removed: Vec<String>,
}

/// In-game names are RSI handles: letters, digits, `_` and `-`.
fn clean_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a player name.".into());
    }
    if name.len() > MAX_NAME_LENGTH || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return Err("That's not a player name: they only have letters, digits, _ and -.".into());
    }
    Ok(name.to_string())
}

fn clean_note(note: &str) -> String {
    note.trim().chars().take(MAX_NOTE_LENGTH).collect()
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl Book {
    fn find(&mut self, name: &str) -> Option<&mut Enemy> {
        self.enemies.iter_mut().find(|e| same(&e.name, name))
    }

    fn add(&mut self, name: &str, note: &str, now: DateTime<Utc>) -> Result<(), String> {
        let name = clean_name(name)?;
        if let Some(e) = self.find(&name) {
            return Err(format!("{} is already on the list.", e.name));
        }
        self.enemies.insert(0, Enemy { name, note: clean_note(note), added_at: now, change: Change::Added });
        Ok(())
    }

    fn set_note(&mut self, name: &str, note: &str) -> Result<(), String> {
        let e = self.find(name).ok_or_else(|| format!("{name} is no longer on the list."))?;
        e.note = clean_note(note);
        if e.change == Change::None {
            e.change = Change::Edited;
        }
        Ok(())
    }

    fn remove(&mut self, name: &str) {
        self.enemies.retain(|e| !same(&e.name, name));
        // Also one that was never sent: it may be on its way right now.
        if !self.removed.iter().any(|r| same(r, name)) {
            self.removed.push(name.trim().to_string());
        }
    }

    fn waiting(&self) -> usize {
        self.removed.len() + self.enemies.iter().filter(|e| e.change != Change::None).count()
    }

    /// Before the first sync with an account. What another account's list held
    /// stays with that account; players added here go along.
    fn adopt(&mut self, account: &str) {
        if self.account.as_deref() == Some(account) {
            return;
        }
        self.account = Some(account.to_string());
        self.enemies.retain(|e| e.change == Change::Added);
        self.removed.clear();
    }

    /// Takes over Fleetyards' answer to `sent`. Changes made since then stay marked.
    fn merge(&mut self, sent: &Book, answer: Answer) {
        self.removed.retain(|r| !sent.removed.iter().any(|s| same(s, r)));
        for old in sent.enemies.iter().filter(|e| e.change != Change::None && !answer.refused.contains(&e.name)) {
            if let Some(e) = self.find(&old.name) {
                if e == old {
                    e.change = Change::None;
                } else if e.added_at == old.added_at {
                    e.change = Change::Edited;
                }
            }
        }
        let mut enemies: Vec<Enemy> = self.enemies.iter().filter(|e| e.change != Change::None).cloned().collect();
        for e in answer.enemies {
            if !enemies.iter().any(|l| same(&l.name, &e.name)) && !self.removed.iter().any(|r| same(r, &e.name)) {
                enemies.push(e);
            }
        }
        enemies.sort_by_key(|e| std::cmp::Reverse(e.added_at));
        self.enemies = enemies;
    }
}

/// An unreadable file is an error, not an empty list: the next change would overwrite it.
fn read(path: &Path) -> Result<Book, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("Could not read {}: {e}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Book::default()),
        Err(e) => Err(format!("Could not read {}: {e}", path.display())),
    }
}

/// Through a second file, so a crash while writing leaves the old list.
fn write(path: &Path, book: &Book) -> Result<(), String> {
    let new = path.with_extension("json.new");
    let json = serde_json::to_vec_pretty(book).map_err(|e| e.to_string())?;
    std::fs::write(&new, json)
        .and_then(|()| std::fs::rename(&new, path))
        .map_err(|e| format!("Could not save the list: {e}"))
}

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    sync::file(app, true, "kill-on-sight.json").ok_or_else(|| "The settings folder is missing.".into())
}

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- Fleetyards -------------------------------------------------------------

struct Answer {
    enemies: Vec<Enemy>,
    /// Entries Fleetyards didn't take, e.g. because its list is full.
    refused: Vec<String>,
}

#[derive(Debug, PartialEq)]
enum Problem {
    Unlinked,
    Off,
    NoScope,
    Unavailable,
    Expired,
    Other(String),
}

/// Sends what is marked in `book` and gets the list as it is then. Every step
/// can be repeated, so after an error the next try simply starts over.
async fn exchange(base: &str, token: &str, book: &Book) -> Result<Answer, Problem> {
    let http = reqwest::Client::builder()
        .user_agent(auth::user_agent())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| Problem::Other(e.to_string()))?;
    let send = |request: reqwest::RequestBuilder| async move {
        let res = request
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| Problem::Other(format!("Fleetyards is not reachable: {e}")))?;
        match res.status().as_u16() {
            200..=299 | 400 => Ok(res),
            401 => Err(Problem::Expired),
            403 => Err(Problem::NoScope),
            404 => Err(Problem::Unavailable),
            status => Err(Problem::Other(format!("Fleetyards: HTTP {status}"))),
        }
    };

    for name in &book.removed {
        send(http.delete(format!("{base}/enemies/{name}"))).await?;
    }
    let mut refused = Vec::new();
    for e in book.enemies.iter().filter(|e| e.change != Change::None) {
        let mut body = serde_json::json!({ "addedAt": e.added_at });
        // A player added here without a note may have one on Fleetyards already.
        if e.change == Change::Edited || !e.note.is_empty() {
            body["note"] = e.note.clone().into();
        }
        if send(http.put(format!("{base}/enemies/{}", e.name)).json(&body)).await?.status() == 400 {
            refused.push(e.name.clone());
        }
    }
    let res = send(http.get(format!("{base}/enemies"))).await?;
    let enemies = res.json().await.map_err(|e| Problem::Other(format!("unexpected answer from Fleetyards: {e}")))?;
    Ok(Answer { enemies, refused })
}

#[derive(Clone, Default)]
struct Link {
    /// "local", "off", "no-scope", "unavailable", "synced", "error"
    state: &'static str,
    problem: Option<String>,
    looked: Option<Instant>,
}

struct Shared {
    link: Mutex<Link>,
    wake: Notify,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

fn link() -> Link {
    SHARED.get().map(|s| s.link.lock().unwrap_or_else(|e| e.into_inner()).clone()).unwrap_or_default()
}

fn set_link(link: Link) {
    if let Some(s) = SHARED.get() {
        *s.link.lock().unwrap_or_else(|e| e.into_inner()) = link;
    }
}

/// The login or the settings changed, or there is something to send.
pub fn wake() {
    if let Some(s) = SHARED.get() {
        s.wake.notify_one();
    }
}

/// The list may be looked at now.
pub fn look() {
    if link().looked.is_none_or(|t| t.elapsed() > LOOK_AGAIN) {
        wake();
    }
}

async fn sync_once(app: &AppHandle) -> Result<Vec<String>, Problem> {
    if !sync::enemies_enabled(app).await {
        return Err(Problem::Off);
    }
    let mut fresh = false;
    loop {
        let token = match sync::token(app, fresh).await {
            Ok(t) => t,
            Err(sync::TokenError::Unlinked) => return Err(Problem::Unlinked),
            Err(sync::TokenError::Other(m)) => return Err(Problem::Other(m)),
        };
        if !token.scopes.iter().any(|s| s == SCOPE) {
            return Err(Problem::NoScope);
        }
        let sent = update(app, |book| {
            book.adopt(&token.user_id);
            Ok(())
        })
        .map_err(Problem::Other)?;
        match exchange(&auth::api_base(), &token.access, &sent).await {
            Err(Problem::Expired) if !fresh => fresh = true,
            Err(Problem::Expired) => return Err(Problem::Other("Fleetyards refused the login.".into())),
            Err(e) => return Err(e),
            Ok(answer) => {
                let refused = answer.refused.clone();
                update(app, |book| {
                    // Another account was connected in the meantime.
                    if book.account == sent.account {
                        book.merge(&sent, answer);
                    }
                    Ok(())
                })
                .map_err(Problem::Other)?;
                return Ok(refused);
            }
        }
    }
}

async fn run(app: AppHandle) {
    let wake = &SHARED.get().expect("started").wake;
    let mut tries = 0usize;
    loop {
        let result = sync_once(&app).await;
        let (state, problem) = match &result {
            Ok(refused) if refused.is_empty() => ("synced", None),
            Ok(refused) => ("error", Some(format!("Fleetyards didn't take {}. The list there may be full.", refused.join(", ")))),
            Err(Problem::Unlinked) => ("local", None),
            Err(Problem::Off) => ("off", None),
            Err(Problem::NoScope) => ("no-scope", None),
            Err(Problem::Unavailable) => ("unavailable", None),
            Err(Problem::Expired) => ("error", None),
            Err(Problem::Other(m)) => ("error", Some(m.clone())),
        };
        set_link(Link { state, problem, looked: Some(Instant::now()) });
        emit(&app);
        let wait = match result {
            Err(Problem::Unlinked | Problem::Off | Problem::NoScope) => None,
            Err(Problem::Other(_) | Problem::Expired) => {
                tries += 1;
                Some(BACKOFF[(tries - 1).min(BACKOFF.len() - 1)])
            }
            Ok(_) | Err(Problem::Unavailable) => {
                tries = 0;
                Some(LOOK_EVERY)
            }
        };
        match wait {
            Some(s) => {
                let _ = tokio::time::timeout(Duration::from_secs(s), wake.notified()).await;
            }
            None => wake.notified().await,
        }
    }
}

/// After `sync::start`, which holds the login.
pub fn start(app: &AppHandle) {
    let _ = SHARED.set(Shared { link: Mutex::new(Link { state: "local", ..Default::default() }), wake: Notify::new() });
    tauri::async_runtime::spawn(run(app.clone()));
}

// ---- The windows ------------------------------------------------------------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enemies: Vec<Enemy>,
    state: &'static str,
    problem: Option<String>,
    /// Changes Fleetyards doesn't have yet.
    waiting: usize,
}

impl Status {
    fn new(book: Book) -> Self {
        let link = link();
        Status { waiting: book.waiting(), enemies: book.enemies, state: link.state, problem: link.problem }
    }
}

fn emit(app: &AppHandle) {
    if let Ok(status) = status(app) {
        let _ = app.emit("enemies", status);
    }
}

fn status(app: &AppHandle) -> Result<Status, String> {
    let _lock = lock();
    Ok(Status::new(read(&file(app)?)?))
}

fn update(app: &AppHandle, f: impl FnOnce(&mut Book) -> Result<(), String>) -> Result<Book, String> {
    let _lock = lock();
    let path = file(app)?;
    let before = read(&path)?;
    let mut book = before.clone();
    f(&mut book)?;
    if book != before {
        write(&path, &book)?;
    }
    Ok(book)
}

fn change(app: &AppHandle, f: impl FnOnce(&mut Book) -> Result<(), String>) -> Result<Status, String> {
    let status = Status::new(update(app, f)?);
    let _ = app.emit("enemies", &status);
    wake();
    Ok(status)
}

#[tauri::command(async)]
pub fn enemies_list(app: AppHandle) -> Result<Status, String> {
    look();
    status(&app)
}

#[tauri::command(async)]
pub fn enemies_add(app: AppHandle, name: String, note: String) -> Result<Status, String> {
    change(&app, |book| book.add(&name, &note, Utc::now()))
}

#[tauri::command(async)]
pub fn enemies_set_note(app: AppHandle, name: String, note: String) -> Result<Status, String> {
    change(&app, |book| book.set_note(&name, &note))
}

#[tauri::command(async)]
pub fn enemies_remove(app: AppHandle, name: String) -> Result<Status, String> {
    change(&app, |book| {
        book.remove(&name);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + s, 0).unwrap()
    }

    fn theirs(name: &str, note: &str, s: i64) -> Enemy {
        Enemy { name: name.into(), note: note.into(), added_at: at(s), change: Change::None }
    }

    fn answer(enemies: Vec<Enemy>) -> Answer {
        Answer { enemies, refused: Vec::new() }
    }

    fn names(book: &Book) -> Vec<&str> {
        book.enemies.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn adds_newest_first_and_each_player_once() {
        let mut book = Book::default();
        book.add(" Some_Pilot ", " camps the station ", at(0)).unwrap();
        book.add("Other-1", "", at(1)).unwrap();
        assert_eq!(names(&book), ["Other-1", "Some_Pilot"]);
        assert!(book.add("some_pilot", "new note", at(2)).is_err());
        assert_eq!(book.enemies[1].note, "camps the station");
    }

    #[test]
    fn refuses_what_is_no_player_name() {
        let long = "a".repeat(MAX_NAME_LENGTH + 1);
        for name in ["", "  ", "two words", "Pilöt", "a/b", long.as_str()] {
            assert!(Book::default().add(name, "", at(0)).is_err(), "{name}");
        }
    }

    #[test]
    fn notes_and_removal_ignore_case() {
        let mut book = Book::default();
        book.add("Some_Pilot", "", at(0)).unwrap();
        book.set_note("SOME_PILOT", "pirate").unwrap();
        assert_eq!(book.enemies[0].note, "pirate");
        assert!(book.set_note("Nobody", "x").is_err());
        book.remove("some_pilot");
        assert!(book.enemies.is_empty());
    }

    #[test]
    fn takes_over_the_list_on_fleetyards() {
        let mut book = Book { enemies: vec![theirs("Gone", "", 0)], ..Default::default() };
        book.add("Mine", "", at(5)).unwrap();
        let sent = book.clone();
        assert_eq!(sent.waiting(), 1);
        book.merge(&sent, answer(vec![theirs("Mine", "known there", 1), theirs("Theirs", "", 9)]));
        assert_eq!(names(&book), ["Theirs", "Mine"]);
        assert_eq!(book.enemies[1].note, "known there");
        assert_eq!(book.waiting(), 0);
    }

    #[test]
    fn keeps_what_changed_while_the_answer_was_on_its_way() {
        let mut book = Book { enemies: vec![theirs("Removed", "", 0), theirs("Noted", "", 1)], ..Default::default() };
        book.add("Sent", "", at(2)).unwrap();
        book.add("Dropped", "", at(3)).unwrap();
        let sent = book.clone();
        book.remove("Removed");
        book.remove("Dropped");
        book.set_note("Noted", "new").unwrap();
        book.set_note("Sent", "later").unwrap();
        book.add("New", "", at(4)).unwrap();
        let server = ["Removed", "Noted", "Sent", "Dropped"].iter().enumerate().map(|(i, n)| theirs(n, "", i as i64)).collect();
        book.merge(&sent, answer(server));
        assert_eq!(names(&book), ["New", "Sent", "Noted"]);
        assert_eq!(book.enemies[1].change, Change::Edited);
        assert_eq!((book.enemies[1].note.as_str(), book.enemies[2].note.as_str()), ("later", "new"));
        assert_eq!(book.removed, ["Removed", "Dropped"]);
    }

    #[test]
    fn removed_and_added_again_is_sent_as_both() {
        let mut book = Book { enemies: vec![theirs("Some_Pilot", "old", 0)], ..Default::default() };
        book.remove("Some_Pilot");
        let sent = book.clone();
        book.add("Some_Pilot", "", at(9)).unwrap();
        book.merge(&sent, answer(vec![]));
        assert_eq!((names(&book), book.enemies[0].change), (vec!["Some_Pilot"], Change::Added));
        assert!(book.removed.is_empty());
    }

    #[test]
    fn a_refused_player_stays_here_and_keeps_waiting() {
        let mut book = Book::default();
        book.add("Some_Pilot", "", at(0)).unwrap();
        let sent = book.clone();
        book.merge(&sent, Answer { enemies: vec![], refused: vec!["Some_Pilot".into()] });
        assert_eq!((names(&book), book.waiting()), (vec!["Some_Pilot"], 1));
    }

    #[test]
    fn another_account_only_gets_what_was_added_here() {
        let mut book = Book::default();
        book.add("Added", "", at(0)).unwrap();
        book.remove("Never_There");
        book.adopt("first");
        assert_eq!((names(&book), book.removed.len()), (vec!["Added"], 0));
        book.enemies.push(theirs("Of_First", "", 1));
        book.remove("Other");
        book.adopt("first");
        assert_eq!((book.enemies.len(), book.removed.len()), (2, 1));
        book.adopt("second");
        assert_eq!((names(&book), book.removed.len()), (vec!["Added"], 0));
    }

    #[test]
    fn keeps_the_list_on_disk_and_never_takes_a_broken_file_for_an_empty_one() {
        let path = std::env::temp_dir().join(format!("fy-overlay-enemies-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert_eq!(read(&path).unwrap(), Book::default());
        let mut book = Book::default();
        book.add("Some_Pilot", "pirate", at(0)).unwrap();
        book.remove("Other");
        write(&path, &book).unwrap();
        write(&path, &book).unwrap();
        assert_eq!(read(&path).unwrap(), book);
        std::fs::write(&path, "{").unwrap();
        assert!(read(&path).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    /// Against a running Fleetyards, with an empty list:
    /// `FY_TEST_API=http://…/v1 FY_TEST_TOKEN=… cargo test enemies -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn exchanges_with_fleetyards() {
        let (base, token) = (std::env::var("FY_TEST_API").unwrap(), std::env::var("FY_TEST_TOKEN").unwrap());
        let mut book = Book::default();
        book.add("Some_Pilot", "pirate", at(-200_000_000)).unwrap();
        book.add("Other-1", "", at(-100_000_000)).unwrap();
        for step in 0..3 {
            let sent = book.clone();
            let answer = exchange(&base, &token, &sent).await.unwrap();
            assert!(answer.refused.is_empty());
            book.merge(&sent, answer);
            assert_eq!(book.waiting(), 0);
            match step {
                0 => {
                    assert_eq!(names(&book), ["Other-1", "Some_Pilot"]);
                    assert_eq!((book.enemies[1].note.as_str(), book.enemies[1].added_at), ("pirate", at(-200_000_000)));
                    book.set_note("Some_Pilot", "").unwrap();
                    book.remove("other-1");
                }
                1 => {
                    assert_eq!((names(&book), book.enemies[0].note.as_str()), (vec!["Some_Pilot"], ""));
                    book.remove("Some_Pilot");
                }
                _ => assert!(book.enemies.is_empty()),
            }
        }
        assert_eq!(exchange(&base, "wrong", &book).await.err(), Some(Problem::Expired));
    }
}
