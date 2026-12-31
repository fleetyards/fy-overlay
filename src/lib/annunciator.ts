// The lamps of the annunciator panel: labels and order as on the ones in the game's ships.
export interface Lamp {
  label: string;
  title: string;
  /** off: doesn't apply or has no power. on: lit, but nothing to worry about. */
  tone: "off" | "ok" | "on" | "warn" | "bad";
  /** Blinks: can't wait. */
  flash?: boolean;
}

const SHIP = [
  { key: "pwr", label: "PWR", title: "Power" },
  { key: "wpn", label: "WPN", title: "Weapons" },
  { key: "thr", label: "THR", title: "Thrusters" },
  { key: "shld", label: "SHLD", title: "Shields" },
  { key: "prox", label: "PROX", title: "Proximity" },
  { key: "qdrv", label: "QTM", title: "Quantum drive" },
  { key: "radr", label: "RADR", title: "Radar" },
  { key: "misl", label: "MISL", title: "Missile" },
  { key: "cool", label: "COOL", title: "Coolers" },
  { key: "hit", label: "HIT", title: "Hit" },
];

/**
 * By what the game says about each, "ANNUNCIATOR_STATE_MINOR_ON" and the like. Only what it
 * lets flash blinks, such as a hit: shields that are down or weapons that are offline are
 * "MAJOR_ON", often for long, and off once the player has shut them down.
 */
export const shipLamps = (states: Record<string, string>): Lamp[] =>
  SHIP.map(({ key, label, title }) => {
    const s = states[key] ?? "";
    return { label, title, tone: s.includes("_MAJOR_") ? "bad" : s.includes("_MINOR_") ? "warn" : s.endsWith("_NOMINAL") ? "ok" : "off", flash: s.endsWith("_FLASHING") };
  });
