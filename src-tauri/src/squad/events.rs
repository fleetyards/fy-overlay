//! Fleet events and their squads. Everybody confirmed for an event meets in one
//! squad from 15 minutes before the start.
//!
//! The overlay reminds the player of an event, and while the game runs it joins
//! the squad for them, unless they switched that off, are in another squad or
//! left this one before.

use std::collections::HashSet;

use chrono::TimeDelta;

use super::*;
use crate::{notify, window};

const LOOK_IN_GAME: Duration = Duration::from_secs(60);
const LOOK_IDLE: Duration = Duration::from_secs(5 * 60);
/// For a Fleetyards that has no event squads yet.
const LOOK_UNSUPPORTED: Duration = Duration::from_secs(30 * 60);
const LOOK_AT_LEAST: Duration = Duration::from_secs(5);

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Fleet {
    pub name: String,
}

/// An event the player is confirmed for, running or about to start.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SquadEvent {
    pub id: String,
    /// Tells the dates of a recurring event apart.
    pub occurrence_date: Option<String>,
    pub title: String,
    pub fleet: Fleet,
    /// From when its squad can be joined.
    pub opens_at: DateTime<Utc>,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// The player left its squad: only they join it again.
    pub left: bool,
}

/// The event a squad belongs to.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EventRef {
    pub id: String,
    pub occurrence_date: Option<String>,
    pub title: String,
    pub ends_at: DateTime<Utc>,
}

impl SquadEvent {
    fn open(&self, now: DateTime<Utc>) -> bool {
        self.opens_at <= now && now < self.ends_at
    }

    fn owns(&self, squad: Option<&Squad>) -> bool {
        squad.and_then(|q| q.event.as_ref()).is_some_and(|e| e.id == self.id && e.occurrence_date == self.occurrence_date)
    }
}

impl Status {
    /// Not in a squad, or only still in the one of an event that is over.
    fn free(&self, now: DateTime<Utc>) -> bool {
        self.squad.as_ref().is_none_or(|q| q.event.as_ref().is_some_and(|e| e.ends_at <= now))
    }

    /// The event whose squad to join without being asked.
    fn event_to_join(&self, now: DateTime<Utc>) -> Option<&SquadEvent> {
        if !(self.join_events && self.game && self.free(now)) {
            return None;
        }
        self.events.iter().filter(|e| e.open(now) && !e.left).max_by_key(|e| e.starts_at)
    }

    /// An event often runs over, so its squad is only left when the game is
    /// started again some time after the end.
    fn long_over(&self, now: DateTime<Utc>) -> bool {
        self.squad.as_ref().and_then(|q| q.event.as_ref()).is_some_and(|e| e.ends_at + TimeDelta::hours(2) <= now)
    }

    fn reminder(&self, event: &SquadEvent, now: DateTime<Utc>) -> (String, &'static str) {
        let minutes = ((event.starts_at - now).num_seconds() + 59) / 60;
        let title = if minutes > 0 {
            format!("{} starts in {minutes} min", event.title)
        } else {
            format!("{} is running", event.title)
        };
        let text = if event.owns(self.squad.as_ref()) {
            if self.sharing {
                "You're in its squad: the members see your live status while you play."
            } else {
                "You're in its squad, without sharing your live status."
            }
        } else if self.join_events && !self.game && self.free(now) {
            "You join its squad when you start the game, and the members see your live status."
        } else {
            "You can join its squad on the squad page."
        };
        (title, text)
    }
}

async fn fetch(app: &AppHandle) -> Result<(), ApiError> {
    let events = call::<Vec<SquadEvent>>(app, reqwest::Method::GET, "/events").await;
    if let Ok(events) = &events {
        with(|s| s.events = events.clone().unwrap_or_default());
        emit();
    }
    events.map(|_| ())
}

async fn join(app: &AppHandle, id: &str) -> Cmd {
    let result = match call(app, reqwest::Method::POST, &format!("/events/{id}/members")).await {
        Err(ApiError::NotFound) => Err(ApiError::Other("This event's squad isn't open to you right now.".into())),
        r => r,
    };
    changed(result)
}

/// One look at the events. `started` is set when the game has just been started.
async fn look(app: &AppHandle, started: bool, reminded: &mut HashSet<(String, Option<String>)>) -> Result<(), ApiError> {
    // The squad first, then the events: whoever leaves in between has their
    // event marked as left, or still counts as being in a squad.
    refresh(app).await?;
    let now = Utc::now();
    if started && with(|s| s.long_over(now)).unwrap_or(false) {
        if let Err(e) = squad_leave(app.clone()).await {
            eprintln!("[squad] leaving the squad of a past event: {e}");
        }
    }
    let free = with(|s| s.free(now)).unwrap_or(false);
    fetch(app).await?;

    if let Some(id) = with(|s| s.event_to_join(now).map(|e| e.id.clone())).flatten().filter(|_| free) {
        if let Err(e) = join(app, &id).await {
            eprintln!("[squad] joining an event's squad: {e}");
        }
    }

    let reminders = with(|s| {
        let due = s.events.iter().filter(|e| e.open(now) && !e.left);
        due.filter(|e| reminded.insert((e.id.clone(), e.occurrence_date.clone()))).map(|e| s.reminder(e, now)).collect::<Vec<_>>()
    });
    for (title, text) in reminders.unwrap_or_default() {
        let app = app.clone();
        // Waits for the desktop, on Linux for up to ten seconds.
        tauri::async_runtime::spawn_blocking(move || {
            let open = |app: &AppHandle, _: Option<&str>| window::open(app, Some("squad"));
            if let Err(e) = notify::show(&app, &title, text, &[("squad", "Open squad page")], open) {
                eprintln!("[squad] notification: {e}");
            }
        });
    }
    Ok(())
}

/// How long until the next look: the usual time, or until the next squad opens.
fn next_look(events: &[SquadEvent], game: bool, now: DateTime<Utc>) -> Duration {
    let usual = if game { LOOK_IN_GAME } else { LOOK_IDLE };
    let opens = events.iter().filter_map(|e| (e.opens_at - now).to_std().ok()).min();
    opens.map_or(usual, |o| (o + Duration::from_secs(1)).clamp(LOOK_AT_LEAST, usual))
}

pub(super) async fn run(app: AppHandle) {
    let wake = &STATE.get().expect("started").wake_events;
    let mut game = false;
    let mut reminded = HashSet::new();
    loop {
        let running = vitals::game();
        let before = std::mem::replace(&mut game, running);
        let wait = match look(&app, running && !before, &mut reminded).await {
            Ok(()) => with(|s| next_look(&s.events, running, Utc::now())),
            Err(ApiError::NotFound) => Some(LOOK_UNSUPPORTED),
            Err(ApiError::Other(_)) => Some(LOOK_IDLE),
            Err(ApiError::Unlinked | ApiError::NoScope) => None,
        };
        match wait {
            Some(d) => {
                let _ = tokio::time::timeout(d, wake.notified()).await;
            }
            None => wake.notified().await,
        }
    }
}

#[tauri::command]
pub async fn squad_join_event(app: AppHandle, id: String) -> Cmd {
    if !with(|s| s.events.iter().any(|e| e.id == id)).unwrap_or(false) {
        return Err("This event is over.".into());
    }
    join(&app, &id).await
}

/// Switches joining the squads of events by itself on or off.
#[tauri::command]
pub fn squad_set_join_events(app: AppHandle, on: bool) -> Cmd {
    with(|s| s.join_events = on);
    save(&app);
    emit();
    if on {
        wake();
    }
    snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minutes: i64) -> DateTime<Utc> {
        DateTime::UNIX_EPOCH + TimeDelta::days(20_000) + TimeDelta::minutes(minutes)
    }

    /// Starts at minute `start` and lasts an hour.
    fn event(id: &str, start: i64) -> SquadEvent {
        SquadEvent {
            id: id.into(),
            occurrence_date: None,
            title: "Op".into(),
            fleet: Fleet { name: "Fleet".into() },
            opens_at: at(start - 15),
            starts_at: at(start),
            ends_at: at(start + 60),
            left: false,
        }
    }

    fn squad(event: Option<&SquadEvent>) -> Option<Squad> {
        let event = event.map(|e| EventRef {
            id: e.id.clone(),
            occurrence_date: e.occurrence_date.clone(),
            title: e.title.clone(),
            ends_at: e.ends_at,
        });
        Some(Squad { code: "ABC234".into(), event, members: Vec::new() })
    }

    fn status(events: Vec<SquadEvent>) -> Status {
        Status { game: true, events, ..Status::new(Settings::default(), true) }
    }

    fn picks(s: &Status, minute: i64) -> Option<&str> {
        s.event_to_join(at(minute)).map(|e| e.id.as_str())
    }

    #[test]
    fn joins_from_the_opening_until_the_end() {
        let s = status(vec![event("a", 60)]);
        assert_eq!([44, 45, 119, 120].map(|m| picks(&s, m)), [None, Some("a"), Some("a"), None]);
        // Of two at once, the one that started last.
        assert_eq!(picks(&status(vec![event("a", 0), event("b", 30)]), 40), Some("b"));
    }

    #[test]
    fn joins_only_while_wanted() {
        let base = status(vec![event("a", 0)]);
        assert_eq!(picks(&Status { join_events: false, ..base.clone() }, 0), None);
        assert_eq!(picks(&Status { game: false, ..base.clone() }, 0), None);
        assert_eq!(picks(&status(vec![SquadEvent { left: true, ..event("a", 0) }]), 0), None);
        // Another squad stays, one of an event that is over doesn't.
        assert_eq!(picks(&Status { squad: squad(None), ..base.clone() }, 0), None);
        assert_eq!(picks(&Status { squad: squad(Some(&event("b", 0))), ..base.clone() }, 0), None);
        assert_eq!(picks(&Status { squad: squad(Some(&event("b", -120))), ..base }, 0), Some("a"));
    }

    #[test]
    fn a_squad_outlives_its_event_for_a_while() {
        let s = Status { squad: squad(Some(&event("a", 0))), ..status(Vec::new()) };
        assert!(!s.long_over(at(179)) && s.long_over(at(180)));
        assert!(!Status { squad: squad(None), ..s }.long_over(at(999)));
    }

    #[test]
    fn a_reminder_says_what_happens() {
        let e = event("a", 60);
        let mut s = status(vec![e.clone()]);
        s.set_squad(squad(Some(&e)));
        let (title, text) = s.reminder(&e, at(45));
        assert_eq!(title, "Op starts in 15 min");
        assert!(text.contains("the members see your live status"));
        s.set_sharing(false).unwrap();
        assert!(s.reminder(&e, at(45)).1.contains("without sharing"));

        s.set_squad(None);
        s.game = false;
        assert!(s.reminder(&e, at(45)).1.contains("when you start the game"));
        s.join_events = false;
        assert!(s.reminder(&e, at(45)).1.contains("squad page"));
        assert_eq!(s.reminder(&e, at(60)).0, "Op is running");
    }

    #[test]
    fn another_date_of_the_same_event_is_another_squad() {
        let first = SquadEvent { occurrence_date: Some("2026-12-23".into()), ..event("a", 0) };
        let second = SquadEvent { occurrence_date: Some("2026-12-24".into()), ..event("a", 1440) };
        assert!(first.owns(squad(Some(&first)).as_ref()));
        assert!(!second.owns(squad(Some(&first)).as_ref()));
    }

    #[test]
    fn looks_again_when_the_next_squad_opens() {
        let events = [event("a", 0), event("b", 16)];
        assert_eq!(next_look(&events, false, at(0)), Duration::from_secs(61));
        assert_eq!(next_look(&events, true, at(0)), LOOK_IN_GAME);
        assert_eq!(next_look(&events, false, at(1)), LOOK_AT_LEAST);
        assert_eq!(next_look(&events, false, at(2)), LOOK_IDLE);
    }

    #[test]
    fn reads_the_answer_of_fleetyards() {
        let e: Vec<SquadEvent> = serde_json::from_str(
            r#"[{"id":"1","title":"Op","fleet":{"id":"2","name":"Fleet","slug":"fleet"},"left":false,
                 "opensAt":"2026-12-23T18:45:00Z","startsAt":"2026-12-23T19:00:00Z","endsAt":"2026-12-23T23:00:00Z"}]"#,
        )
        .unwrap();
        assert_eq!((e[0].fleet.name.as_str(), &e[0].occurrence_date), ("Fleet", &None));
    }
}
