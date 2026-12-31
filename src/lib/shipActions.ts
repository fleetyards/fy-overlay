import type { TileName } from "../components/TileIcon.vue";

export interface ShipAction {
  /** The game's name for it. The overlay only asks for those in src-tauri/src/actions.rs. */
  action: string;
  title: string;
}
const to = (action: string, title: string): ShipAction => ({ action, title });
const assist = (on: string, off: string, name: string) => ({ On: to(off, `Switch ${name} off`), Off: to(on, `Switch ${name} on`) });

/** What a tap on a tile does, by what the tile says. The game has no action for cruise. */
const ACTIONS: Partial<Record<TileName, Record<string, ShipAction>>> = {
  Gear: { Down: to("v_retract_landing_system", "Raise the gear"), Up: to("v_deploy_landing_system", "Lower the gear") },
  // Locked doors take two taps, so one by mistake opens nothing.
  Doors: { Open: to("v_close_all_doors", "Close all doors"), Closed: to("v_open_all_doors", "Open all doors"), Locked: to("v_unlock_all_doors", "Unlock all doors") },
  Lights: assist("v_lights_on", "v_lights_off", "the lights"),
  VTOL: assist("v_vtol_on", "v_vtol_off", "VTOL"),
  // Not seen yet how the game reports it decoupled, so there is a way back from "Not now" too.
  Coupled: { ...assist("v_ifcs_vector_decoupling_off", "v_ifcs_vector_decoupling_on", "coupled mode"), "Not now": to("v_ifcs_vector_decoupling_off", "Switch coupled mode on") },
  "G-safe": assist("v_ifcs_gsafe_on", "v_ifcs_gsafe_off", "G-safe"),
  Limiter: assist("v_ifcs_speed_limiter_on", "v_ifcs_speed_limiter_off", "the speed limiter"),
};

/** Null if there is none, or the game doesn't offer it. */
export function shipAction(tile: TileName, value: string, offered: readonly string[]): ShipAction | null {
  const found = ACTIONS[tile]?.[value];
  return found && offered.includes(found.action) ? found : null;
}
/** All of them, for the example data. */
export const ALL_ACTIONS = Object.values(ACTIONS).flatMap((a) => Object.values(a).map((x) => x.action));
