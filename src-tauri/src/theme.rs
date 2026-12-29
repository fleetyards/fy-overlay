//! How the overlay looks: the chosen shape and colour, for all its windows.
//! Which ones there are, which are for supporters and which one belongs to a
//! ship's maker is in src/lib/theme.ts; here they are only names.

use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::sync;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Theme {
    shape: String,
    colour: String,
    /// In a ship, the look of its maker.
    match_ship: bool,
    /// Off: the HUD keeps the default look.
    hud: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Theme { shape: "standard".into(), colour: "fleetyards".into(), match_ship: false, hud: true }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct State {
    #[serde(flatten)]
    theme: Theme,
    /// The code of the maker of the ship the player sits in, as in `DRAK_Cutlass_Black`.
    maker: Option<String>,
}

struct Shared {
    app: AppHandle,
    state: Mutex<State>,
}

static THEME: OnceLock<Shared> = OnceLock::new();

fn maker(class_name: &str) -> Option<String> {
    let (code, _) = class_name.split_once('_')?;
    (!code.is_empty()).then(|| code.to_ascii_uppercase())
}

pub fn start(app: &AppHandle) {
    let theme = sync::load(sync::file(app, true, "theme.json"));
    let _ = THEME.set(Shared { app: app.clone(), state: Mutex::new(State { theme, maker: None }) });
}

fn change(update: impl FnOnce(&mut State)) -> Option<State> {
    let shared = THEME.get()?;
    let (before, now) = {
        let mut state = shared.state.lock().unwrap();
        let before = state.clone();
        update(&mut state);
        (before, state.clone())
    };
    if before != now {
        let _ = shared.app.emit("theme", &now);
    }
    Some(now)
}

/// The ship the player sits in, by its class name. Called for every telemetry frame.
pub fn ship(class_name: Option<&str>) {
    let maker = class_name.and_then(maker);
    change(|s| s.maker = maker);
}

#[tauri::command]
pub fn theme_get() -> Option<State> {
    change(|_| {})
}

#[tauri::command(async)]
pub fn theme_set(app: AppHandle, theme: Theme) -> Result<Option<State>, String> {
    let file = sync::file(&app, true, "theme.json").ok_or("there is no folder for the settings")?;
    std::fs::write(file, serde_json::to_vec_pretty(&theme).unwrap()).map_err(|e| e.to_string())?;
    Ok(change(|s| s.theme = theme))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maker_is_the_code_before_the_name() {
        assert_eq!(maker("DRAK_Cutlass_Black").as_deref(), Some("DRAK"));
        assert_eq!(maker("anvl_Carrack").as_deref(), Some("ANVL"));
        assert_eq!(maker("Carrack"), None);
        assert_eq!(maker("_Carrack"), None);
        assert_eq!(maker(""), None);
    }

    #[test]
    fn a_file_without_all_fields_keeps_the_defaults() {
        let theme: Theme = serde_json::from_str(r#"{ "shape": "cut" }"#).unwrap();
        assert_eq!(theme, Theme { shape: "cut".into(), ..Default::default() });
        assert!(theme.hud);
    }

    #[test]
    fn the_windows_get_one_flat_object() {
        let state = State { theme: Theme::default(), maker: Some("DRAK".into()) };
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json, serde_json::json!({ "shape": "standard", "colour": "fleetyards", "matchShip": false, "hud": true, "maker": "DRAK" }));
    }
}
