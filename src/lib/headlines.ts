import type { Item } from "./data";
import { flatten, num, sum, type Value } from "./stats";

export interface Headline {
  /** Used to line up the same stat in compare mode and to pick the better/worse direction. */
  key: string;
  label: string;
  value: Value | undefined;
  unit?: string;
}

type Def = { key: string; label: string; unit?: string; value: (item: Item) => Value | undefined };

const path = (label: string, p: string, unit?: string): Def => ({
  key: p,
  label,
  unit,
  value: (i) => num(i, p) ?? stringAt(i, p),
});

function stringAt(item: Item, p: string): string | undefined {
  let cur: unknown = item.stats;
  for (const k of p.split(".")) cur = cur && typeof cur === "object" ? (cur as Record<string, unknown>)[k] : undefined;
  return typeof cur === "string" ? cur : undefined;
}

function alpha(item: Item): number | undefined {
  const dmg = sum(item, "typeData.damagePerShot");
  if (dmg === undefined) return undefined;
  return dmg * (num(item, "typeData.pelletsPerShot") ?? 1);
}

function dps(item: Item): number | undefined {
  const a = alpha(item);
  const rate = num(item, "typeData.fireRate");
  return a !== undefined && rate !== undefined ? (a * rate) / 60 : undefined;
}

const SHIP_WEAPON: Def[] = [
  { key: "dps", label: "DPS", value: dps },
  { key: "alpha", label: "Damage per shot", value: alpha },
  path("Fire rate", "typeData.fireRate", "rpm"),
  path("Projectile speed", "typeData.speed", "m/s"),
  path("Range", "typeData.range", "m"),
  path("Ammo", "typeData.maxAmmo"),
  path("Heat per shot", "typeData.heatPerShot"),
  path("Power draw", "typeData.powerConsumption"),
];

const DURABILITY: Def[] = [
  path("Health", "durability.health", "HP"),
  path("Mass", "durability.mass", "kg"),
];

const ARMOUR: Def[] = [
  path("Damage reduction", "damageReduction", "%"),
  path("Temperature", "temperatureRating"),
  path("Radiation protection", "radiationProtection"),
  path("Radiation scrub rate", "radiationScrubRate"),
  path("G-force tolerance", "gForceTolerance"),
  path("Storage", "storage.capacity"),
  path("Volume", "volume"),
];

const SHIP: Def[] = [
  path("Hull health", "metrics.hullHealth", "HP"),
  path("SCM speed", "speeds.scmSpeed", "m/s"),
  path("Max speed", "speeds.maxSpeed", "m/s"),
  path("Cargo", "metrics.cargo", "SCU"),
  path("Crew", "crew.value"),
  path("Crew (min)", "crew.min"),
  path("Crew (max)", "crew.max"),
  path("Mass", "metrics.mass", "kg"),
  path("Length", "metrics.length", "m"),
  path("Beam", "metrics.beam", "m"),
  path("Height", "metrics.height", "m"),
];

const FALLBACK_COUNT = 8;

function defsFor(item: Item): Def[] {
  if (item.kind === "model") return SHIP;
  if (item.kind === "equipment") {
    const defs = ARMOUR.filter((d) => d.value(item) !== undefined);
    return defs.length ? defs : fallback(item);
  }
  if (num(item, "typeData.fireRate") !== undefined && item.stats?.typeData) return [...SHIP_WEAPON, ...DURABILITY];
  return [...fallback(item), ...DURABILITY];
}

/** First few numeric stats for item types without a curated list. */
function fallback(item: Item): Def[] {
  return flatten(item)
    .filter((r) => typeof r.value === "number" && !r.path.startsWith("durability."))
    .slice(0, FALLBACK_COUNT)
    .map((r) => ({ key: r.path, label: r.label, value: () => r.value }));
}

export function headlines(item: Item): Headline[] {
  return defsFor(item)
    .map((d) => ({ key: d.key, label: d.label, unit: d.unit, value: d.value(item) }))
    .filter((h) => h.value !== undefined);
}

/** Headlines for two items lined up by key, so compare mode shows a stat even if only one side has it. */
export function pairedHeadlines(a: Item, b: Item): { key: string; label: string; unit?: string; a?: Value; b?: Value }[] {
  const ha = headlines(a);
  const hb = headlines(b);
  const keys = [...new Set([...ha.map((h) => h.key), ...hb.map((h) => h.key)])];
  return keys.map((key) => {
    const x = ha.find((h) => h.key === key);
    const y = hb.find((h) => h.key === key);
    return { key, label: (x ?? y)!.label, unit: (x ?? y)!.unit, a: x?.value, b: y?.value };
  });
}
