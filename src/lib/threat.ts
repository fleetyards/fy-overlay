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
  factors: Factor[];
}

export interface Factor {
  label: string;
  text: string;
  /** Whether this speaks for the player's ship (good) or for the target. */
  tone: "good" | "even" | "worse" | "bad";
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

const same = (ratio: number) => Math.abs(ratio - 1) < 0.05;

function tone(ratio: number): Factor["tone"] {
  if (same(ratio)) return "even";
  if (ratio < 1) return "good";
  return ratio < 2 ? "worse" : "bad";
}

function times(ratio: number): string {
  if (same(ratio)) return "About the same as yours";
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

  const factors: Factor[] = [
    { label: "Firepower", text: times(guns), tone: tone(guns) },
    { label: "Hull", text: times(hull), tone: tone(hull) },
    { label: "Turn rate", text: times(turn), tone: tone(turn) },
  ];
  const itsSpeed = num(target, "speeds.scmSpeedBoosted");
  const ownSpeed = num(mine, "speeds.scmSpeedBoosted");
  if (itsSpeed && ownSpeed) factors.push({ label: "Boost speed", text: `${format(itsSpeed)} m/s, yours ${format(ownSpeed)}`, tone: tone(itsSpeed / ownSpeed) });

  return { level: LEVELS.find(([from]) => score >= from)![1], factors };
}
