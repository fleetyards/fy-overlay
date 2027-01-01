import type { TileName } from "../components/TileIcon.vue";

export interface ShipAction {
  /** The game's name for it. The overlay only asks for those in src-tauri/src/actions.rs. */
  action: string;
  title: string;
}
const to = (action: string, title: string): ShipAction => ({ action, title });
const assist = (on: string, off: string, name: string) => ({ On: to(off, `Switch ${name} off`), Off: to(on, `Switch ${name} on`) });

/** The tiles of the Ship panel, as its options list them. The player picks and orders them. */
export const TILES = [
  "Gear", "Doors", "Door lock", "Unlock ports", "Lock ports", "ATC", "Loading area", "Lights", "Night vision", "VTOL", "Wings", "Mode",
  "Coupled", "G-safe", "Cruise", "Limiter", "Gravity", "Wind", "Proximity", "Stability",
] as const satisfies readonly TileName[];
export const DEFAULT_TILES: readonly TileName[] = ["Gear", "Doors", "Unlock ports", "ATC", "Lights", "VTOL", "Coupled", "G-safe", "Cruise", "Limiter"];

/** What a tap on a tile does, by what the tile says. The game has no action for cruise. */
const ACTIONS: Partial<Record<TileName, Record<string, ShipAction>>> = {
  Gear: { Down: to("v_retract_landing_system", "Raise the gear"), Up: to("v_deploy_landing_system", "Lower the gear") },
  // Locked doors take two taps, so one by mistake opens nothing.
  Doors: { Open: to("v_close_all_doors", "Close all doors"), Closed: to("v_open_all_doors", "Open all doors"), Locked: to("v_unlock_all_doors", "Unlock all doors") },
  "Door lock": { Locked: to("v_unlock_all_doors", "Unlock all doors"), Unlocked: to("v_lock_all_doors", "Lock all doors") },
  // The game doesn't tell whether the ports are locked, so each way has its own button and no state.
  "Unlock ports": { "": to("v_unlock_all_ports", "Unlock all ports") },
  "Lock ports": { "": to("v_lock_all_ports", "Lock all ports") },
  // One request for both, as on the game's own key: ATC knows whether the ship is docked.
  ATC: { "": to("v_atc_request", "Ask ATC to land or take off") },
  "Loading area": { "": to("v_atc_loading_area_request", "Ask ATC for a loading area") },
  Lights: assist("v_lights_on", "v_lights_off", "the lights"),
  VTOL: assist("v_vtol_on", "v_vtol_off", "VTOL"),
  "Night vision": assist("v_light_amplification_on", "v_light_amplification_off", "night vision"),
  Wings: { Out: to("v_transform_retract", "Fold the wings in"), In: to("v_transform_deploy", "Fold the wings out") },
  Mode: { SCM: to("v_master_mode_set_nav", "Switch to navigation mode"), NAV: to("v_master_mode_set_scm", "Switch to SCM mode") },
  // Not seen yet how the game reports it decoupled, so there is a way back from "Not now" too.
  Coupled: { ...assist("v_ifcs_vector_decoupling_off", "v_ifcs_vector_decoupling_on", "coupled mode"), "Not now": to("v_ifcs_vector_decoupling_off", "Switch coupled mode on") },
  "G-safe": assist("v_ifcs_gsafe_on", "v_ifcs_gsafe_off", "G-safe"),
  Limiter: assist("v_ifcs_speed_limiter_on", "v_ifcs_speed_limiter_off", "the speed limiter"),
  Gravity: assist("v_ifcs_gravity_compensation_on", "v_ifcs_gravity_compensation_off", "gravity compensation"),
  Wind: assist("v_ifcs_wind_compensation_on", "v_ifcs_wind_compensation_off", "wind compensation"),
  Proximity: assist("v_ifcs_proximity_assist_on", "v_ifcs_proximity_assist_off", "the proximity assist"),
  Stability: assist("v_ifcs_stability_on", "v_ifcs_stability_off", "the stability assist"),
};

/** Null if there is none, or the game doesn't offer it. */
export function shipAction(tile: TileName, value: string, offered: readonly string[]): ShipAction | null {
  const found = ACTIONS[tile]?.[value];
  return found && offered.includes(found.action) ? found : null;
}
/** Tiles that only ask for something, and have no state to show. */
export const isCommand = (tile: TileName) => !!ACTIONS[tile]?.[""];
/** All of them, for the example data. */
export const ALL_ACTIONS = Object.values(ACTIONS).flatMap((a) => Object.values(a).map((x) => x.action));
