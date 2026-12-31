// The "vitals" event, for the vitals HUD and its notifications. Mirrors vitals::Hud.
import type { Place } from "./squad";

export interface VitalsGauge { current: number; max: number }
export interface Vitals {
  live: boolean;
  reason: string | null;
  condition: "unknown" | "ok" | "downed" | "dead";
  since: string | null;
  health: VitalsGauge | null;
  oxygen: VitalsGauge | null;
  hunger: VitalsGauge | null;
  thirst: VitalsGauge | null;
  bodyTemperature: VitalsGauge | null;
  heartRate: number | null;
  breathable: boolean | null;
  radiation: number | null;
  ship: { className: string; hull: number | null; shields: number | null; lastHit: string | null } | null;
  /** Only on this HUD, never sent to the squad. */
  jump: { destination: Place | null; started: string; arrives: string | null } | null;
  place: string | null;
  /** null if the game's log hasn't told. */
  helmet: boolean | null;
  /** When the player got up from a seat, while they are up. */
  leftSeat: string | null;
}
