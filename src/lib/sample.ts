import { ALL_FOOT_ACTIONS } from "./footActions";
import { ALL_ACTIONS } from "./shipActions";
// Made-up data for the dashboard while it is being customized, so every panel
// can be seen and placed without the game.
import type { FleetContracts } from "./contracts";
import type { Actor, DashboardSnapshot, OutfitPiece, Vehicle } from "./telemetry";

/** The dashboard shows other panels in a ship than out of one. */
export const SCENES = [
  { id: "ship", title: "In a ship" },
  { id: "route", title: "Route set" },
  { id: "jump", title: "Quantum jump" },
  { id: "foot", title: "On foot" },
] as const;
export type Scene = (typeof SCENES)[number]["id"];

const HOUR = 3_600_000;
const full = (current: number) => ({ current, max: 100 });
const spot = (display_name: string) => ({ id: display_name, display_name });

const active = { enabled: true, active: true };
const idle = { enabled: true, active: false };

/** The whole way, as the route shows it. */
const JUMP = { eta_seconds: 194, remaining_distance_m: 22_460_000_000 };

const vehicle = (className: string, scene: Scene): Vehicle => ({
  name: className,
  class_name: className,
  lights_enabled: true,
  doors: { open_state: "DOOR_OPEN_STATE_CLOSED", lock_state: "DOOR_LOCK_STATE_LOCKED" },
  annunciators: Object.fromEntries(["pwr", "wpn", "thr", "shld", "cool", "qdrv", "radr", "prox", "hit", "misl"].map((l) => [l, `ANNUNCIATOR_STATE_${l === "prox" ? "MINOR_ON" : "NOMINAL"}`])),
  flight: {
    state: { is_landed: false, gear: "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED", vtol: "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED", transformation: "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED" },
    settings: { ifcs_coupled: active, ifcs_g_safe: active, ifcs_cruise_mode: idle, ifcs_speed_limiter: idle, ifcs_gravity_compensation: active, ifcs_wind_compensation: active, ifcs_proximity_assist: idle, ifcs_stability: active, flight_light_amplification: false },
    instruments: {
      speed: 214,
      hydrogen_fuel: 0.86,
      quantum_fuel: 0.72,
      g_meter: { current: 1.2, max: 10 },
      boost: { engaged: false, reserves: 0.94, critical: false },
      altitude: 2_480,
      radar_altitude: 340,
      vertical_speed_indicator: 8,
      heading: 127,
    },
  },
  power: { powerplants: true, engines: true, weapons: true, coolers: true, life_support: true, gravity_generators: false, sensors: true, shield_generators: true, shield_emitters: true },
  shields: { level: 0.82, faces: [0.9, 0.74, 0.8, 0.84] },
  health: 0.96,
  master_mode: { mode: "VEHICLE_MASTER_MODE_NAVIGATION", spooled: true },
  quantum_travel: {
    state: `QUANTUM_TRAVEL_STATE_${scene === "jump" ? "TRAVELING" : scene === "route" ? "ALIGNING" : "IDLE"}`,
    spool_ratio: 1,
    calibration_ratio: scene === "route" ? 0.64 : 0,
    ...(scene === "route" && { destination: spot("Hurston"), ...JUMP }),
    ...(scene === "jump" && { destination: spot("Hurston"), eta_seconds: 74, remaining_distance_m: 8_560_000_000 }),
  },
});

const actor = (scene: Scene, now: number): Actor => {
  const ship = scene !== "foot";
  return {
    vitals: {
      health: full(ship ? 100 : 78),
      oxygen: full(92),
      hunger: full(80),
      thirst: full(64),
      body_temperature: { current: 36.8, max: 60 },
      heart_rate: ship ? 74 : 96,
      gravity: 0.98,
      pressure: 1,
      intoxication_level: 0,
    },
    state: {
      locomotion: ship ? "ACTOR_LOCOMOTION_STATE_SEATED" : "ACTOR_LOCOMOTION_STATE_ON_FOOT",
      crew_role: "",
      crime_stat: 0,
      location: {
        hierarchy: ["Stanton System", "Crusader", ship ? "Daymar" : "Shubin Mining Facility SCD-1"].map(spot),
        jurisdiction: spot("Crusader Industries"),
        armistice_zone: false,
      },
      tracked_contract: {
        details: {
          contract_id: "sample-1",
          title: "Clear the Outpost",
          giver_name: "Example Security",
          current_objective: { text: "Locate the supplies" },
          objectives_completed: 1,
          objectives_total: 3,
          ends_at_unix_ms: now + 1.4 * HOUR,
        },
      },
    },
    environment: { external_temperature: 24, ambient_radiation_rate: 0, breathable_atmosphere: true },
  };
};

/** `own` is what is known of the player: their ship and armour look like themselves. */
export function sampleSnapshot(scene: Scene, own: { ship?: string; outfit?: OutfitPiece[] }, now = Date.now()): DashboardSnapshot {
  const ship = scene !== "foot";
  return {
    status: { state: "connected", detail: null, port: null, gameVersion: null, channel: null, ship: null },
    jump: scene === "jump" ? { distanceM: JUMP.remaining_distance_m, etaSeconds: JUMP.eta_seconds } : null,
    actions: [...ALL_ACTIONS, ...ALL_FOOT_ACTIONS],
    sections: {
      ...(ship && {
        vehicle: { state: vehicle(own.ship ?? "ANVL_Carrack", scene) },
        weapons: {
          preset_name: "",
          weapons: [
            { name: "KLWE_LaserRepeater_S3", is_powered: true, ready_to_fire: true },
            { name: "KLWE_LaserRepeater_S3", is_powered: true, ready_to_fire: true },
          ],
          countermeasures: [
            { type: "COUNTERMEASURE_TYPE_DECOY", amount: 24 },
            { type: "COUNTERMEASURE_TYPE_NOISE", amount: 6 },
          ],
        },
      }),
      actor: actor(scene, now),
      game: {
        state: "GAME_STATE_IN_GAME",
        debug: { fps: 87, frame_time_ms: 11.5, vram: { used_mb: 7_400, budget_mb: 12_288 }, network: { ping_ms: 34, packet_loss_percent: 0 }, server: { fps: 28 } },
      },
    },
    injuries: ship ? [] : [{ part: "left_arm", severity: "minor", tier: 3, at: new Date(now - 4 * 60_000).toISOString() }],
    missions: [
      {
        id: "sample-1",
        title: "Clear the Outpost",
        state: "active",
        objectives: [
          { text: "Go to the outpost", state: "completed" },
          { text: "Locate the supplies", state: "active" },
        ],
        details: { name: null, giver: null, reputation: [{ amount: 175, with: "Example Security" }], blueprints: [], url: "" },
      },
      { id: "sample-2", title: "Haul Medical Supplies", state: "active", objectives: [{ text: "Deliver 16 SCU of Medical Supplies", state: "active" }], details: null },
      { id: "sample-3", title: "Patrol the Belt", state: "completed", objectives: [], details: null },
    ],
    outfit: own.outfit ?? [],
  };
}

const job = { url: "", rewardRate: null, rewardType: "fixed" };
export const sampleFleets = (now = Date.now()): FleetContracts[] => [
  {
    slug: "sample",
    name: "Example fleet",
    mine: [
      { ...job, id: "1", title: "Haul construction materials", kind: "transport", state: "in_progress", reward: "180000", maxReward: "180000", deadline: new Date(now + 30 * HOUR).toISOString(), progress: { fraction: 0.3, delivered: "96", requested: "320", unit: "scu" } },
    ],
    open: [
      { ...job, id: "2", title: "Clear the bunkers", kind: "mission", state: "open", reward: "60000", maxReward: "60000", deadline: null, progress: { fraction: 0, delivered: "0", requested: "0", unit: null } },
    ],
  },
];
