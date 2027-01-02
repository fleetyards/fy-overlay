//! Switches parts of the ship from the dashboard, and plays emotes and the like on foot, through the game's own
//! `TriggerGameAction` (5.0+). No keys are pressed. The game only takes part once the player
//! allows it with **Game Telemetry Actions** in its options, and offers no combat actions.

use std::sync::Mutex;
use std::time::Duration;

use tonic::Code;

use crate::telemetry::{pb, request, Client};

/// All the overlay may ask for. The game's list also has ejecting and self-destruction.
/// Always the state to go to, never a toggle: a second tap can't undo the first. The two to ATC
/// are requests: whether the game takes a second one as withdrawing the first isn't known.
const ALLOWED: [&str; 34] = [
    "v_deploy_landing_system",
    "v_retract_landing_system",
    "v_open_all_doors",
    "v_close_all_doors",
    "v_unlock_all_doors",
    "v_lights_on",
    "v_lights_off",
    "v_vtol_on",
    "v_vtol_off",
    "v_ifcs_vector_decoupling_on",
    "v_ifcs_vector_decoupling_off",
    "v_ifcs_gsafe_on",
    "v_ifcs_gsafe_off",
    "v_ifcs_speed_limiter_on",
    "v_ifcs_speed_limiter_off",
    "v_lock_all_doors",
    "v_unlock_all_ports",
    "v_lock_all_ports",
    "v_light_amplification_on",
    "v_light_amplification_off",
    "v_transform_deploy",
    "v_transform_retract",
    "v_master_mode_set_nav",
    "v_master_mode_set_scm",
    "v_ifcs_gravity_compensation_on",
    "v_ifcs_gravity_compensation_off",
    "v_ifcs_wind_compensation_on",
    "v_ifcs_wind_compensation_off",
    "v_ifcs_proximity_assist_on",
    "v_ifcs_proximity_assist_off",
    "v_ifcs_stability_on",
    "v_ifcs_stability_off",
    "v_atc_request",
    "v_atc_loading_area_request",
];

/// What the player does themselves. The game only has toggles for the helmet and the flashlight, and tells
/// no state of them: the dashboard asks twice before the helmet where there is no air.
const ON_FOOT: [&str; 40] = [
    "toggle_flashlight",
    "toggleEquipHelmet",
    "visor_wipe",
    "mobiglas",
    "v_starmap",
    "pc_pit_inventory",
    "emote_wave",
    "emote_salute",
    "emote_agree",
    "emote_disagree",
    "emote_point",
    "emote_come",
    "emote_greet",
    "emote_wait",
    "emote_clap",
    "emote_cheer",
    "emote_dance",
    "emote_laugh",
    "emote_sit",
    "emote_sleep",
    "emote_bow",
    "emote_attention",
    "emote_atease",
    "emote_launch",
    "emote_whistle",
    "emote_flex",
    "emote_flirt",
    "emote_gasp",
    "emote_gloat",
    "emote_taunt",
    "emote_threaten",
    "emote_angry",
    "emote_rude",
    "emote_chicken",
    "emote_blah",
    "emote_bored",
    "emote_burp",
    "emote_cry",
    "emote_failure",
    "emote_smell",
];

fn allowed(action: &str) -> bool {
    ALLOWED.contains(&action) || ON_FOOT.contains(&action)
}

const ANSWERS_WITHIN: Duration = Duration::from_secs(3);
const SWITCHED_OFF: &str = "The game doesn't allow it yet. Switch on Game Telemetry Actions in its options, under Comms, FOIP, VR & Head Tracking.";

struct Link {
    client: Client,
    pass: Option<String>,
}

static LINK: Mutex<Option<Link>> = Mutex::new(None);

pub(crate) fn connected(client: Client, pass: Option<String>) {
    if let Ok(mut link) = LINK.lock() {
        *link = Some(Link { client, pass });
    }
}

pub(crate) fn disconnected() {
    if let Ok(mut link) = LINK.lock() {
        *link = None;
    }
}

/// Of what the game offers, what the dashboard has a use for.
pub(crate) fn usable(list: &pb::ListTriggerableActionsResponse) -> Vec<String> {
    list.actions.iter().map(|a| &a.action_name).filter(|n| allowed(n)).cloned().collect()
}

/// What to tell the player, if anything.
fn verdict(status: pb::TriggerGameActionStatus, on_foot: bool) -> Result<(), String> {
    use pb::TriggerGameActionStatus as S;
    match status {
        S::Ok => Ok(()),
        S::RateLimited => Err("That was too fast for the game. Try again in a moment.".into()),
        S::MapInactive if on_foot => Err("The game doesn't take that right now.".into()),
        S::MapInactive => Err("The game doesn't take that right now. Are you in the pilot's seat?".into()),
        S::Filtered => Err("The game blocks this right now.".into()),
        S::UnknownAction => Err("This version of the game doesn't know this action.".into()),
        S::HoldNotAllowed | S::Failed | S::Unspecified => Err("The game couldn't do that.".into()),
    }
}

fn refusal(code: Code) -> String {
    match code {
        Code::PermissionDenied => SWITCHED_OFF,
        Code::Unauthenticated => "The game refused the passphrase.",
        Code::Unimplemented => "This version of the game can't be switched from outside.",
        Code::ResourceExhausted => "That was too fast for the game. Try again in a moment.",
        _ => "The game didn't answer.",
    }
    .into()
}

#[tauri::command]
pub async fn ship_action(action: String) -> Result<(), String> {
    if !allowed(&action) {
        return Err("The overlay doesn't use this action.".into());
    }
    let link = LINK.lock().ok().and_then(|l| l.as_ref().map(|l| (l.client.clone(), l.pass.clone())));
    let Some((mut client, pass)) = link else { return Err("The game isn't connected.".into()) };
    let on_foot = ON_FOOT.contains(&action.as_str());
    let call = client.trigger_game_action(request(pb::TriggerGameActionRequest { action_name: action, hold_ms: None }, pass.as_deref()));
    match tokio::time::timeout(ANSWERS_WITHIN, call).await {
        Ok(Ok(answer)) => verdict(answer.get_ref().status(), on_foot),
        Ok(Err(e)) => Err(refusal(e.code())),
        Err(_) => Err("The game didn't answer.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(names: &[&str]) -> pb::ListTriggerableActionsResponse {
        let actions = names.iter().map(|n| pb::TriggerableAction { action_name: n.to_string(), ..Default::default() }).collect();
        pb::ListTriggerableActionsResponse { actions }
    }

    #[test]
    fn only_harmless_actions_are_used() {
        assert_eq!(usable(&offer(&["v_eject", "v_lights_on", "v_self_destruct"])), ["v_lights_on"]);
        assert_eq!(usable(&offer(&["emote_wave", "v_emergency_exit", "toggleEquipHelmet"])), ["emote_wave", "toggleEquipHelmet"]);
    }

    #[test]
    fn says_what_to_switch_on() {
        assert!(refusal(Code::PermissionDenied).contains("Game Telemetry Actions"));
        assert!(verdict(pb::TriggerGameActionStatus::Ok, false).is_ok());
        assert!(verdict(pb::TriggerGameActionStatus::MapInactive, false).unwrap_err().contains("pilot"));
        assert!(!verdict(pb::TriggerGameActionStatus::MapInactive, true).unwrap_err().contains("pilot"));
    }

    #[tokio::test]
    async fn refuses_others_before_asking_the_game() {
        assert_eq!(ship_action("v_self_destruct".into()).await, Err("The overlay doesn't use this action.".into()));
    }

    /// Needs two of `scripts/mock-game`, see the README there.
    #[tokio::test]
    #[ignore]
    async fn switches_the_mock() {
        for (port, works) in [(2977, true), (2978, false)] {
            let channel = tonic::transport::Endpoint::from_shared(format!("http://127.0.0.1:{port}")).unwrap().connect().await.unwrap();
            let mut client = Client::new(channel);
            let list = client.list_triggerable_actions(request(pb::ListTriggerableActionsRequest {}, None)).await.unwrap();
            assert_eq!(usable(list.get_ref()).len(), ALLOWED.len());
            connected(client.clone(), None);
            for (action, lit) in [("v_lights_on", true), ("v_lights_off", false)] {
                let answer = ship_action(action.into()).await;
                if !works {
                    assert_eq!(answer, Err(SWITCHED_OFF.into()));
                    continue;
                }
                answer.unwrap();
                let mut frames = client.telemetry_stream(request(pb::TelemetryStreamRequest {}, None)).await.unwrap().into_inner();
                let seen = loop {
                    let frame = frames.message().await.unwrap().unwrap();
                    if let Some(v) = frame.vehicle.and_then(|v| v.state) {
                        break v.lights_enabled;
                    }
                };
                assert_eq!(seen, lit);
            }
            disconnected();
        }
    }
}
