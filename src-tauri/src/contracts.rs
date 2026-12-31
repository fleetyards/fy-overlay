//! The contracts of the player's fleets, for the dashboard: the ones they work
//! on, and those open to take. Read only: they are taken and answered for on
//! the website.

use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::{auth, sync};

/// Either lets the overlay read fleets; it asks for the first.
const SCOPES: [&str; 2] = ["fleet:read", "fleet"];
/// How many a fleet gets on the panel, of its own and of the open ones each.
const SHOWN: usize = 5;
/// What the player has in hand is sorted here, so all of it is needed.
const IN_HAND: usize = 50;
const MAX_FLEETS: usize = 10;

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
struct Progress {
    /// 0–1 of the goods delivered.
    fraction: f64,
    delivered: String,
    requested: String,
    /// "scu" or "units"; `None` if the goods are counted differently.
    unit: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all(serialize = "camelCase", deserialize = "camelCase"))]
struct Contract {
    id: String,
    title: String,
    slug: String,
    /// transport, procurement, crafting or mission, or one a newer Fleetyards knows.
    kind: String,
    state: String,
    /// fixed, per_unit or none; the amounts are decimals in aUEC.
    reward_type: String,
    reward: String,
    reward_rate: Option<String>,
    max_reward: String,
    deadline: Option<DateTime<Utc>>,
    progress: Progress,
    /// Its page on the website.
    #[serde(default)]
    url: String,
}

#[derive(Deserialize)]
struct List {
    items: Vec<Contract>,
}

#[derive(Deserialize, Clone)]
struct Fleet {
    name: String,
    slug: String,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct FleetContracts {
    slug: String,
    name: String,
    mine: Vec<Contract>,
    open: Vec<Contract>,
}

#[derive(Serialize, Debug)]
pub struct Contracts {
    /// "unlinked", "no-scope" (connect the account again) or "ready".
    access: &'static str,
    /// Why some fleets couldn't be read, and which; the others are there.
    problem: Option<String>,
    failed: Vec<String>,
    /// Only those with contracts to show.
    fleets: Vec<FleetContracts>,
}

#[derive(Debug, Clone)]
pub(crate) enum Problem {
    Unlinked,
    NoScope,
    /// The token has ended.
    Refused,
    /// This fleet has no contracts, or doesn't let the player read them.
    Closed,
    Other(String),
}

async fn token(app: &AppHandle, fresh: bool) -> Result<String, Problem> {
    match sync::token(app, fresh).await {
        Ok(t) if t.scopes.iter().any(|s| SCOPES.contains(&s.as_str())) => Ok(t.access),
        Ok(_) => Err(Problem::NoScope),
        Err(sync::TokenError::Unlinked) => Err(Problem::Unlinked),
        Err(sync::TokenError::Other(m)) => Err(Problem::Other(m)),
    }
}

pub(crate) async fn get<T: serde::de::DeserializeOwned>(token: &str, path: &str) -> Result<T, Problem> {
    let res = reqwest::Client::new()
        .get(format!("{}/{path}", auth::api_base()))
        .header("User-Agent", auth::user_agent())
        .bearer_auth(token)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| Problem::Other(format!("Fleetyards is not reachable: {e}")))?;
    match res.status().as_u16() {
        200..=299 => res.json().await.map_err(|e| Problem::Other(format!("unexpected answer from Fleetyards: {e}"))),
        401 => Err(Problem::Refused),
        403 | 404 => Err(Problem::Closed),
        status => Err(Problem::Other(format!("Fleetyards: HTTP {status}"))),
    }
}

/// Slugs go into URLs.
fn safe(slug: &str) -> bool {
    !slug.is_empty() && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// What the player works on, also while a late delivery waits for an answer.
fn mine(slug: &str) -> String {
    format!("fleets/{slug}/contracts?mine=true&inHand=true&perPage={IN_HAND}&q[stateIn][]=open&q[stateIn][]=in_progress&q[stateIn][]=fulfilled&q[stateIn][]=expired")
}

/// Enough of them: the player's own are taken out.
fn open(slug: &str) -> String {
    format!("fleets/{slug}/contracts?perPage={}&q[stateIn][]=open", IN_HAND + SHOWN)
}

/// What there is to do comes first, what only waits for others last.
fn urgency(state: &str) -> u8 {
    match state {
        "in_progress" => 0,
        "open" => 1,
        "expired" => 2,
        _ => 3,
    }
}

fn sort(fleet: &Fleet, mut mine: List, open: List, site: &str) -> FleetContracts {
    let page = |mut c: Contract| {
        c.url = format!("{site}/fleets/{}/contracts/{}", fleet.slug, c.slug);
        c
    };
    mine.items.sort_by_key(|c| urgency(&c.state));
    let own: Vec<_> = mine.items.iter().map(|c| c.id.clone()).collect();
    let mine: Vec<_> = mine.items.into_iter().take(SHOWN).map(page).collect();
    let open = open.items.into_iter().filter(|c| !own.contains(&c.id)).take(SHOWN).map(page).collect();
    FleetContracts { slug: fleet.slug.clone(), name: fleet.name.clone(), mine, open }
}

async fn load(app: &AppHandle, fresh: bool) -> Result<Contracts, Problem> {
    // One for all requests: each renewing it would end that of the others.
    let token = &token(app, fresh).await?;
    let mut fleets: Vec<Fleet> = get(token, "fleets/my").await.map_err(|p| if let Problem::Closed = p { Problem::NoScope } else { p })?;
    fleets.retain(|f| safe(&f.slug));
    fleets.truncate(MAX_FLEETS);
    let site = auth::site();
    let boards = join_all(fleets.iter().map(|f| {
        let site = &site;
        async move {
            let (mine, open) = (mine(&f.slug), open(&f.slug));
            let (mine, open) = tokio::try_join!(get::<List>(token, &mine), get::<List>(token, &open))?;
            Ok(sort(f, mine, open, site))
        }
    }))
    .await;
    let mut out = Contracts { access: "ready", problem: None, failed: Vec::new(), fleets: Vec::new() };
    for (fleet, board) in fleets.iter().zip(boards) {
        match board {
            Ok(b) if b.mine.is_empty() && b.open.is_empty() => {}
            Ok(b) => out.fleets.push(b),
            Err(Problem::Closed) => {}
            Err(Problem::Other(m)) => {
                out.problem = Some(m);
                out.failed.push(fleet.slug.clone());
            }
            Err(p) => return Err(p),
        }
    }
    Ok(out)
}

/// The dashboard asks while its panel is there.
#[tauri::command]
pub async fn contracts_load(app: AppHandle) -> Result<Contracts, String> {
    let without = |access| Ok(Contracts { access, problem: None, failed: Vec::new(), fleets: Vec::new() });
    let found = match load(&app, false).await {
        Err(Problem::Refused) => load(&app, true).await,
        found => found,
    };
    match found {
        Ok(c) => Ok(c),
        Err(Problem::Unlinked) => without("unlinked"),
        Err(Problem::NoScope | Problem::Closed) => without("no-scope"),
        Err(Problem::Refused) => Err("Fleetyards: HTTP 401".into()),
        Err(Problem::Other(m)) => Err(m),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(ids: &[&str]) -> List {
        let items: Vec<_> = ids
            .iter()
            .map(|id| {
                serde_json::json!({
                    "id": id, "title": "Buy 800 SCU Titanium", "slug": format!("job-{id}"), "kind": "procurement", "state": "open", "rewardType": "fixed",
                    "reward": "120000.0", "rewardRate": null, "maxReward": "120000.0", "deadline": "2026-12-31T18:00:00Z",
                    "progress": { "fraction": 0.25, "delivered": "200.0", "requested": "800.0", "unit": "scu", "complete": false }, "personal": false
                })
            })
            .collect();
        serde_json::from_value(serde_json::json!({ "items": items, "meta": {} })).unwrap()
    }

    #[test]
    fn the_players_own_are_not_offered_again() {
        let fleet = Fleet { name: "Nova".into(), slug: "nova".into() };
        let board = sort(&fleet, list(&["a"]), list(&["a", "b", "c", "d", "e", "f", "g"]), "https://fleetyards.net");
        let ids = |l: &[Contract]| l.iter().map(|c| c.id.clone()).collect::<Vec<_>>().join("");
        assert_eq!((ids(&board.mine), ids(&board.open)), ("a".into(), "bcdef".into()));
        assert_eq!(board.mine[0].url, "https://fleetyards.net/fleets/nova/contracts/job-a");
    }

    #[test]
    fn work_in_progress_comes_before_what_waits_for_a_payout() {
        let fleet = Fleet { name: "Nova".into(), slug: "nova".into() };
        let mut mine = list(&["a", "b", "c", "d", "e", "f", "g"]);
        for (c, state) in mine.items.iter_mut().zip(["fulfilled", "fulfilled", "fulfilled", "fulfilled", "fulfilled", "expired", "in_progress"]) {
            c.state = state.into();
        }
        // "e" is the player's too, though there is no room for it.
        let board = sort(&fleet, mine, list(&["e", "h"]), "");
        let ids = |l: &[Contract]| l.iter().map(|c| c.id.clone()).collect::<Vec<_>>().join("");
        assert_eq!((ids(&board.mine), ids(&board.open)), ("gfabc".into(), "h".into()));
    }

    #[test]
    fn only_slugs_go_into_urls() {
        assert!(safe("nova-logistics_2"));
        for bad in ["", "../users", "a/b", "a?b", "a b"] {
            assert!(!safe(bad), "{bad}");
        }
    }
}
