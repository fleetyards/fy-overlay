import { humanize, type Item } from "./data";
import { flatten, format, get, num, sum, type Value } from "./stats";

export interface Headline {
  /** Used to line up the same stat in compare mode and to pick the better/worse direction. */
  key: string;
  label: string;
  value: Value | undefined;
  unit?: string;
  /** Shown in place of `value` when a stat reads better as text ("2× S3 · 2× S1"); `value` still drives compare. */
  text?: string;
}

export interface Section {
  title: string;
  rows: Headline[];
}

type Def = {
  key: string;
  label: string;
  unit?: string;
  value: (item: Item) => Value | undefined;
  text?: (item: Item) => string | undefined;
};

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

// ---- Ships ------------------------------------------------------------------
// Grouped like the ship compare on fleetyards.net, with the same units. Layout
// noise in the dump (cargo hold positions, hull part lists, fleetchart offsets)
// is left out on purpose.

const arr = (item: Item, p: string): Record<string, unknown>[] => {
  const v = get(item, p);
  return Array.isArray(v) ? (v.filter((x) => x && typeof x === "object") as Record<string, unknown>[]) : [];
};
const n = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);
const isGround = (item: Item) => get(item, "metrics.isGroundVehicle") === true;
const flying = (d: Def): Def => ({ ...d, value: (i) => (isGround(i) ? undefined : d.value(i)) });

function weaponCount(item: Item): number | undefined {
  const sizes = arr(item, "weaponSizes");
  return sizes.length ? sizes.reduce((t, w) => t + (n(w.count) ?? 0), 0) : undefined;
}

function weaponText(item: Item): string | undefined {
  const sizes = arr(item, "weaponSizes")
    .filter((w) => n(w.size) !== undefined)
    .sort((a, b) => n(b.size)! - n(a.size)!);
  return sizes.length ? sizes.map((w) => `${n(w.count) ?? 1}× S${w.size}`).join(" · ") : undefined;
}

function sustainedText(item: Item): string | undefined {
  const lo = num(item, "sustainedDpsMin");
  const hi = num(item, "sustainedDpsMax");
  if (hi === undefined) return undefined;
  return lo !== undefined && Math.round(lo) !== Math.round(hi) ? `${format(lo)} – ${format(hi)}` : format(hi);
}

function largestContainer(item: Item): number | undefined {
  const sizes = arr(item, "cargoHolds").map((h) => n((h.maxContainerSize as { size?: unknown } | undefined)?.size) ?? 0);
  const max = Math.max(0, ...sizes);
  return max || undefined;
}

function crossSection(item: Item): number | undefined {
  const axes = ["x", "y", "z"].map((a) => num(item, `metrics.signatureCrossSection.${a}`));
  return axes.every((a) => a === undefined) ? undefined : Math.max(...axes.map((a) => a ?? 0));
}

function crossSectionText(item: Item): string | undefined {
  const axes = ["x", "y", "z"].map((a) => num(item, `metrics.signatureCrossSection.${a}`));
  return axes.every((a) => a === undefined) ? undefined : axes.map((a) => format(a)).join(" / ");
}

function dimensionsText(item: Item): string | undefined {
  const d = ["length", "beam", "height"].map((k) => num(item, `metrics.${k}`));
  return d.some((x) => x === undefined) ? undefined : `${d.map((x) => format(x)).join(" × ")} m`;
}

function massText(item: Item): string | undefined {
  const kg = num(item, "metrics.mass");
  if (kg === undefined) return undefined;
  return kg >= 10_000 ? `${format(kg / 1000)} t` : `${format(kg)} kg`;
}

function medicalText(item: Item): string | undefined {
  const tiers = arr(item, "metrics.medicalBeds.tiers")
    .map((t) => `T${t.tier}${n(t.beds) && n(t.beds)! > 1 ? ` ×${t.beds}` : ""}`);
  const respawn = num(item, "metrics.medicalBeds.respawnBeds");
  if (!tiers.length && !respawn) return undefined;
  return [...tiers, respawn ? "respawn" : ""].filter(Boolean).join(" · ");
}

function bayText(item: Item): string | undefined {
  const bays = arr(item, "dockCounts").map((d) => d.label).filter((l): l is string => typeof l === "string");
  return bays.length ? bays.join(" · ") : undefined;
}

function weaponRackSlots(item: Item): number | undefined {
  const racks = arr(item, "weaponRacks");
  if (!racks.length) return undefined;
  return racks.reduce((t, r) => t + (n(r.count) ?? 1) * (Array.isArray(r.slots) ? r.slots.length : 0), 0) || undefined;
}

function servicesText(item: Item): string | undefined {
  const s = get(item, "landingServices");
  return Array.isArray(s) && s.length ? s.map((x) => humanize(String(x))).join(" · ") : undefined;
}

const text = (key: string, label: string, fn: (i: Item) => string | undefined, value?: (i: Item) => Value | undefined): Def => ({
  key,
  label,
  value: value ?? fn,
  text: fn,
});

const named = (p: string) => (i: Item) => {
  const v = get(i, p);
  return typeof v === "string" ? humanize(v) : undefined;
};

const SHIP_HERO: Def[] = [
  path("Hull HP", "metrics.hullHealth"),
  path("Burst DPS", "burstDps"),
  flying(path("SCM speed", "speeds.scmSpeed", "m/s")),
  flying(path("Nav speed", "speeds.maxSpeed", "m/s")),
  { key: "metrics.cargo", label: "Cargo", unit: "SCU", value: (i) => num(i, "metrics.maxCargo") ?? num(i, "metrics.cargo") },
  path("Crew", "crew.value"),
];

const SHIP_SECTIONS: { title: string; defs: Def[] }[] = [
  {
    title: "Combat",
    defs: [
      text("sustainedDps", "Sustained DPS", sustainedText, (i) => num(i, "sustainedDpsMax")),
      path("Alpha strike", "alpha"),
      text("weapons", "Guns", weaponText, weaponCount),
      path("Weapon power pool", "metrics.weaponPoolSize"),
      text("metrics.signatureCrossSection", "Cross section x/y/z", crossSectionText, crossSection),
    ],
  },
  {
    title: "Flight",
    defs: [
      flying(path("Boost speed", "speeds.scmSpeedBoosted", "m/s")),
      flying(path("Acceleration", "speeds.mainAcceleration", "m/s²")),
      flying(path("Retro accel.", "speeds.retroAcceleration", "m/s²")),
      flying(path("0 → SCM", "speeds.secondsToScmSpeed", "s")),
      flying(path("SCM → stop", "speeds.secondsToStopFromScmSpeed", "s")),
      flying(path("Pitch", "speeds.pitch", "°/s")),
      flying(path("Yaw", "speeds.yaw", "°/s")),
      flying(path("Roll", "speeds.roll", "°/s")),
      path("Ground speed", "speeds.groundMaxSpeed", "m/s"),
      path("Reverse speed", "speeds.groundReverseSpeed", "m/s"),
      path("Ground accel.", "speeds.groundAcceleration", "m/s²"),
    ],
  },
  {
    title: "Cargo & crew",
    defs: [
      { key: "largestContainer", label: "Largest container", unit: "SCU", value: largestContainer },
      path("Personal inventory", "metrics.personalInventory", "SCU"),
      path("Beds", "metrics.beds"),
      text("medical", "Medical", medicalText),
      text("bays", "Vehicle bays", bayText),
      { key: "weaponRacks", label: "Weapon rack slots", value: weaponRackSlots },
      text("services", "Services", servicesText),
    ],
  },
  {
    title: "Fuel",
    defs: [
      path("Hydrogen", "metrics.hydrogenFuelTankSize", "SCU"),
      path("Quantum", "metrics.quantumFuelTankSize", "SCU"),
    ],
  },
  {
    title: "Insurance",
    defs: [
      path("Claim", "metrics.insurance.claimMinutes", "min"),
      path("Expedited claim", "metrics.insurance.expeditedClaimMinutes", "min"),
      path("Expedite fee", "metrics.insurance.expediteFee", "aUEC"),
    ],
  },
  {
    title: "Size",
    defs: [
      text("metrics.length", "L × B × H", dimensionsText, (i) => num(i, "metrics.length")),
      text("metrics.mass", "Mass", massText, (i) => num(i, "metrics.mass")),
      text("metrics.size", "Size class", named("metrics.size")),
      text("metrics.dockSize", "Landing pad", named("metrics.dockSize")),
    ],
  },
];

const FALLBACK_COUNT = 8;

function defsFor(item: Item): Def[] {
  if (item.kind === "model") return SHIP_HERO;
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

const toHeadline = (item: Item) => (d: Def): Headline => ({
  key: d.key,
  label: d.label,
  unit: d.unit,
  value: d.value(item),
  text: d.text?.(item),
});

export function headlines(item: Item): Headline[] {
  return defsFor(item)
    .map(toHeadline(item))
    .filter((h) => h.value !== undefined);
}

/** Curated stat groups below the headline tiles. Only ships have them; other items list all stats. */
export function sections(item: Item): Section[] {
  if (item.kind !== "model") return [];
  return SHIP_SECTIONS.map((s) => ({
    title: s.title,
    rows: s.defs.map(toHeadline(item)).filter((h) => h.value !== undefined),
  })).filter((s) => s.rows.length);
}

/** Headlines for two items lined up by key, so compare mode shows a stat even if only one side has it. */
export function pairedHeadlines(
  a: Item,
  b: Item,
): { key: string; label: string; unit?: string; a?: Value; b?: Value; aText?: string; bText?: string }[] {
  const all = (i: Item) => [...headlines(i), ...sections(i).flatMap((s) => s.rows)];
  const ha = all(a);
  const hb = all(b);
  const keys = [...new Set([...ha.map((h) => h.key), ...hb.map((h) => h.key)])];
  return keys.map((key) => {
    const x = ha.find((h) => h.key === key);
    const y = hb.find((h) => h.key === key);
    return { key, label: (x ?? y)!.label, unit: (x ?? y)!.unit, a: x?.value, b: y?.value, aText: x?.text, bText: y?.text };
  });
}
