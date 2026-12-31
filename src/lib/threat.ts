// How dangerous a ship is to the player's own, from the item data alone.
import type { Item } from "./data";
import { format, num } from "./stats";

export interface Level {
  key: "very-low" | "low" | "even" | "high" | "extreme";
  label: string;
}

export interface Threat {
  /** Absent when a figure is missing. */
  level?: Level;
  missing?: { ship: string; what: string };
  factors: { label: string; text: string }[];
}

// The lowest score of each level. 1 is twice the danger of an even fight, 2 four times.
const LEVELS: [number, Level][] = [
  [4, { key: "extreme", label: "Extreme" }],
  [1, { key: "high", label: "High" }],
  [-1, { key: "even", label: "Even" }],
  [-4, { key: "low", label: "Low" }],
  [-Infinity, { key: "very-low", label: "Very low" }],
];

interface Figures {
  dps: number;
  hull: number;
  /** Degrees per second, between pitch and yaw. */
  turn: number;
}

function figures(ship: Item): Figures | string {
  const dps = num(ship, "burstDps");
  const hull = num(ship, "metrics.hullHealth");
  const pitch = num(ship, "speeds.pitch");
  const yaw = num(ship, "speeds.yaw");
  // Zero is also what a ship has whose guns aren't in the data, so it doesn't say "unarmed".
  if (!dps) return "gun figures";
  if (!hull) return "hull figures";
  if (!pitch || !yaw) return "turn rates";
  return { dps, hull, turn: Math.sqrt(pitch * yaw) };
}

function times(ratio: number): string {
  if (Math.abs(ratio - 1) < 0.05) return "About the same as yours";
  return `${ratio >= 10 ? Math.round(ratio) : ratio.toFixed(ratio < 0.1 ? 2 : 1)}× yours`;
}

/**
 * How long the player's guns need for the target's hull, against how long its
 * guns need for theirs, and how much better it turns. All are ratios, so
 * swapping the ships gives the opposite score.
 */
export function compare(target: Item, mine: Item): Threat {
  const its = figures(target);
  const own = figures(mine);
  if (typeof its === "string") return { missing: { ship: target.name, what: its }, factors: [] };
  if (typeof own === "string") return { missing: { ship: mine.name, what: own }, factors: [] };

  const guns = its.dps / own.dps;
  const hull = its.hull / own.hull;
  const turn = its.turn / own.turn;
  const score = Math.log2(guns * hull * turn);

  const factors = [
    { label: "Firepower", text: times(guns) },
    { label: "Hull", text: times(hull) },
    { label: "Turn rate", text: times(turn) },
  ];
  const itsSpeed = num(target, "speeds.scmSpeedBoosted");
  const ownSpeed = num(mine, "speeds.scmSpeedBoosted");
  if (itsSpeed && ownSpeed) factors.push({ label: "Top combat speed", text: `${format(itsSpeed)} m/s, yours ${format(ownSpeed)}` });

  return { level: LEVELS.find(([from]) => score >= from)![1], factors };
}
