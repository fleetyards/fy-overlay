// The game's telemetry as the inspector and the dashboard show it. Fields are
// named like in src-tauri/proto; the game leaves out what doesn't apply.

export interface TelemetryStatus {
  state: string;
  detail: string | null;
  port: number | null;
  gameVersion: string | null;
  channel: string | null;
  ship: string | null;
}

const STATES: Record<string, { label: string; tone: string }> = {
  connected: { label: "Connected", tone: "success" },
  starting: { label: "Game loading", tone: "neutral" },
  "not-enabled": { label: "Telemetry off", tone: "warning" },
  passphrase: { label: "Passphrase needed", tone: "warning" },
  error: { label: "Stream stopped", tone: "danger" },
  "no-game": { label: "Game not running", tone: "neutral" },
};

export function connection(t: TelemetryStatus | undefined) {
  return STATES[t?.state ?? ""] ?? { label: t?.state || "Starting", tone: "neutral" };
}

/** What to do about a missing connection, if there is something. */
export function connectionHint(t: TelemetryStatus | undefined): string | null {
  if (t?.state === "not-enabled") return "Open the in-game console and enter server.game.telemetry.enabled 1.";
  if (t?.state === "passphrase") return `The game wants its telemetry passphrase (Options → Game Telemetry). ${t.detail ?? ""}`;
  if (t?.state === "error") return t.detail;
  return null;
}

export interface Gauge { current: number; max: number }
/** Whether the ship can do it, and does. */
export interface Availability { enabled: boolean; active: boolean }
interface Place { id: string; display_name: string }

export interface Vehicle {
  name: string;
  class_name: string;
  lights_enabled: boolean;
  doors?: { open_state: string; lock_state: string };
  annunciators?: Record<string, string>;
  flight?: {
    state?: { is_landed: boolean; gear?: string; vtol?: string; transformation?: string };
    settings?: Record<string, Availability | boolean>;
    instruments?: {
      speed: number;
      hydrogen_fuel: number;
      quantum_fuel?: number;
      g_meter?: Gauge;
      boost?: { engaged: boolean; reserves: number; critical: boolean };
      altitude?: number;
      radar_altitude: number;
      vertical_speed_indicator: number;
      heading: number;
    };
  };
  power?: Record<string, boolean>;
  shields?: { level: number; faces: number[] };
  health?: number;
  master_mode?: { mode: string; spooled: boolean };
  quantum_travel?: {
    state: string;
    spool_ratio: number;
    calibration_ratio: number;
    destination?: Place;
    eta_seconds?: number;
    remaining_distance_m?: number;
  };
}

export interface Weapons {
  preset_name: string;
  weapons: { name: string; is_powered: boolean; ready_to_fire: boolean }[];
  countermeasures: { type: string; amount: number }[];
}

export interface Actor {
  vitals?: {
    health?: Gauge;
    oxygen?: Gauge;
    hunger?: Gauge;
    thirst?: Gauge;
    body_temperature?: Gauge;
    heart_rate: number;
    gravity?: number;
    pressure?: number;
    intoxication_level?: number;
  };
  state?: {
    locomotion?: string;
    crew_role: string;
    location?: { hierarchy: Place[]; jurisdiction?: Place; armistice_zone: boolean };
    tracked_contract?: { details?: TrackedContract };
    crime_stat: number;
  };
  environment?: { external_temperature: number; ambient_radiation_rate: number; breathable_atmosphere: boolean };
}

export interface Game {
  state: string;
  debug?: {
    fps: number;
    frame_time_ms: number;
    vram?: { used_mb: number; budget_mb: number };
    network?: { ping_ms: number; packet_loss_percent: number };
    server?: { fps: number };
  };
}

export type BodyPart = "head" | "torso" | "left_arm" | "right_arm" | "left_leg" | "right_leg";

export interface TrackedContract {
  contract_id?: string;
  title: string;
  giver_name: string;
  current_objective?: { text: string };
  objectives_completed: number;
  objectives_total: number;
  ends_at_unix_ms?: number;
}

/** A contract accepted in the game, from its log: src-tauri/src/missions.rs. */
export interface Mission {
  id: string;
  title: string;
  state: "active" | "completed" | "failed" | "withdrawn";
  objectives: { text: string; state: "active" | "completed" | "failed" | "withdrawn" }[];
  /** What Fleetyards knows about it. */
  details: { name: string | null; giver: string | null; reputation: { amount: number; with: string | null }[]; blueprints: string[]; url: string } | null;
}

/** From the game's log: src-tauri/src/injuries.rs. */
export interface Injury {
  part: BodyPart;
  severity: "minor" | "moderate" | "severe";
  /** The medical tier that can treat it: 1 the best, 3 a med pen. */
  tier: number;
  at: string;
}

/** A worn piece of armour, from the game's log: src-tauri/src/outfit.rs. */
export interface OutfitPiece {
  slot: "undersuit" | "torso" | "arms" | "legs" | "helmet" | "backpack";
  /** The game's name for it, as in "kap_combat_light_core_02_03_01". */
  className: string;
}

export interface DashboardSnapshot {
  status: TelemetryStatus;
  /** How long the running quantum jump was at its start. */
  jump: { distanceM: number; etaSeconds: number } | null;
  sections: { vehicle?: { state?: Vehicle }; weapons?: Weapons; actor?: Actor; game?: Game };
  injuries: Injury[];
  missions: Mission[];
  outfit: OutfitPiece[];
  /** What the game lets the overlay switch. */
  actions: string[];
}

/** "QUANTUM_TRAVEL_STATE_TRAVELING" without its enum's prefix → "Traveling"; null when unspecified. */
export function enumLabel(value: string | undefined, prefix: string): string | null {
  const name = value?.replace(`${prefix}_`, "");
  if (!name || name === "UNSPECIFIED") return null;
  return name[0] + name.slice(1).toLowerCase().replace(/_/g, " ");
}

/** The share of a gauge that is left, 0–1. */
export function share(g: Gauge | undefined): number | null {
  return g && g.max > 0 ? Math.min(1, Math.max(0, g.current / g.max)) : null;
}

/** A value without a maximum of its own is only a share if it can be one. */
export function fraction(v: number | undefined): number | null {
  return typeof v === "number" && v >= 0 && v <= 1.0001 ? Math.min(1, v) : null;
}

export function distance(m: number | undefined): { value: string; unit: string } | null {
  if (typeof m !== "number") return null;
  const abs = Math.abs(m);
  if (abs >= 1e9) return { value: (m / 1e9).toFixed(2), unit: "Gm" };
  if (abs >= 1e6) return { value: (m / 1e6).toFixed(1), unit: "Mm" };
  if (abs >= 1e4) return { value: (m / 1e3).toFixed(1), unit: "km" };
  return { value: m.toFixed(0), unit: "m" };
}

/** A ship weapon's class name, readable: "KLWE_LaserRepeater_S3" → "KLWE Laser Repeater S3". */
export const weaponLabel = (name: string) => name.replace(/_/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2");
