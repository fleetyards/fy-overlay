import { humanize, type Item } from "./data";

export type Value = number | string | boolean;

export interface Row {
  /** Dotted path into item.stats, e.g. "typeData.damagePerShot.physical". */
  path: string;
  label: string;
  value: Value;
}

const MAX_ARRAY = 12;

// Keys whose subtree is layout or bookkeeping, not something a player reads:
// hold positions, attachment hardpoints, grid cells, fleetchart offsets.
const NOISE = new Set([
  "position", "orientation", "placedIn", "source", "editable", "hardpoints", "gridCells",
  "fleetchartOffsetBeam", "fleetchartOffsetLength", "cargoHolds", "hullParts", "hullDoors",
  "powerRanges", "servicingAreas", "storageContainers", "weaponRacks", "aimAssist",
]);

/** Flattens an item's stats into labelled rows; arrays of objects become "name" rows when possible. */
export function flatten(item: Item): Row[] {
  const rows: Row[] = [];
  const walk = (value: unknown, path: string[]) => {
    if (value === null || value === undefined) return;
    if (Array.isArray(value)) {
      value.slice(0, MAX_ARRAY).forEach((v, i) => {
        const name = v && typeof v === "object" && "name" in v ? String((v as { name: unknown }).name) : String(i + 1);
        walk(v, [...path, name]);
      });
      return;
    }
    if (typeof value === "object") {
      for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
        if ((k === "name" && path.length) || NOISE.has(k)) continue;
        walk(v, [...path, k]);
      }
      return;
    }
    if (typeof value === "number" || typeof value === "string" || typeof value === "boolean") {
      // "typeData" is a container name, not information for the reader.
      const visible = path.filter((p) => p !== "typeData");
      rows.push({ path: path.join("."), label: visible.map(humanize).join(" › "), value });
    }
  };
  walk(item.stats ?? {}, []);
  return rows;
}

export function get(item: Item, path: string): unknown {
  let cur: unknown = item.stats;
  for (const key of path.split(".")) {
    if (cur === null || typeof cur !== "object") return undefined;
    cur = (cur as Record<string, unknown>)[key];
  }
  return cur;
}

export function num(item: Item, path: string): number | undefined {
  const v = get(item, path);
  return typeof v === "number" && Number.isFinite(v) ? v : undefined;
}

/** Sum of all numeric leaves under a path (e.g. total damage over all damage types). */
export function sum(item: Item, path: string): number | undefined {
  const v = get(item, path);
  if (!v || typeof v !== "object") return typeof v === "number" ? v : undefined;
  const total = Object.values(v as Record<string, unknown>).reduce<number>(
    (acc, x) => acc + (typeof x === "number" ? x : 0),
    0,
  );
  return total;
}

// Stats where a smaller number is the better one. Matched against the last
// path segment, case-insensitive; everything else counts higher as better.
const LOWER_IS_BETTER = [
  /heat/, /signature/, /^em$/, /^ir$/, /^cs$/, /consumption/, /draw/, /spread/, /recoil/,
  /cooldown/, /delay/, /spool/, /timetill/, /overheatfixtime/, /reload/, /mass/, /^volume$/,
  /cost/, /fee/, /minutes/, /^secondsto/, /charge.*time/, /falloff/, /^weight$/, /fueluse/, /fuelrequirement/, /calibration/,
  /radiationscrubrate/,
];
// Stats that are not better or worse (dimensions, counts that depend on the design).
const NEUTRAL = [/^size$/, /^x$/, /^y$/, /^z$/, /length/, /beam/, /height/, /offset/, /angle/, /^min$/, /^start$/];

/** +1 when a higher value is better, -1 when lower is better, 0 when neither. */
export function direction(path: string): -1 | 0 | 1 {
  const last = path.split(".").pop()!.toLowerCase();
  if (NEUTRAL.some((r) => r.test(last))) return 0;
  return LOWER_IS_BETTER.some((r) => r.test(last)) || LOWER_IS_BETTER.some((r) => r.test(path.toLowerCase().replace(/\./g, "")))
    ? -1
    : 1;
}

/** "better" / "worse" / undefined for value a compared with b. */
export function verdict(path: string, a: Value | undefined, b: Value | undefined): "better" | "worse" | undefined {
  if (typeof a !== "number" || typeof b !== "number" || a === b) return undefined;
  const dir = direction(path);
  if (dir === 0) return undefined;
  return (a > b) === (dir === 1) ? "better" : "worse";
}

export function format(value: Value | undefined, unit = ""): string {
  if (value === undefined) return "–";
  if (typeof value === "boolean") return value ? "Yes" : "No";
  if (typeof value === "string") return value;
  const abs = Math.abs(value);
  const digits = abs >= 1000 ? 0 : abs >= 100 ? 1 : abs >= 1 ? 2 : 3;
  const text = value.toLocaleString("en-US", { maximumFractionDigits: digits });
  return unit ? `${text} ${unit}` : text;
}
