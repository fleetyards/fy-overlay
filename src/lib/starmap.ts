// What the map shows: the places of a system, which of them matter from how
// far away, and where the names the game gives are. The rules follow the
// starmap on fleetyards.net (components/Starmap/layout.ts).
import type { Place } from "./squad";

export type Vec3 = [number, number, number];

/** A place as `GET /v1/locations/{system}/starmap` sends it; metres. */
export interface ApiPlace {
  id: string;
  name: string | null;
  slug: string;
  kind: string;
  position: Vec3;
  radius?: number | null;
  color?: string | null;
  parentId?: string | null;
  parentName?: string | null;
  lagrangePoint?: boolean;
  gateway?: boolean;
  docking?: boolean;
}

export type Role = "star" | "planet" | "moon" | "place";

export interface Item {
  id: string;
  name: string;
  kind: string;
  role: Role;
  /** Metres from the star, z up. */
  pos: Vec3;
  radius: number;
  color: string;
  /** The planet, moon or star it belongs to. */
  body: Item | null;
  /** It shows when the camera is this close, in metres; null: always. */
  near: number | null;
  /** Lower keeps its name where two would overlap. */
  rank: number;
}

export interface Starmap {
  items: Item[];
  byId: Map<string, Item>;
  star: Item | null;
  /** From the star to the farthest planet. */
  extent: number;
}

/** From src-tauri/src/starmap.rs. */
export interface Here {
  connected: boolean;
  path: Place[];
  jump: { destination: Place | null; remainingM: number | null } | null;
}

export const SYSTEMS = [
  { id: "stanton", name: "Stanton" },
  { id: "pyro", name: "Pyro" },
  { id: "nyx", name: "Nyx" },
];

const KINDS: Record<string, string> = {
  star: "Star",
  planet: "Planet",
  moon: "Moon",
  station: "Station",
  city: "City",
  spaceport: "Spaceport",
  outpost: "Outpost",
  asteroid: "Asteroid",
  jump_point: "Jump point",
  district: "Area",
  point_of_interest: "Point of interest",
  nav_point: "Navigation point",
  clinic: "Clinic",
};
export const kindTitle = (kind: string) => KINDS[kind] ?? "Place";

const BODIES = new Set(["star", "planet", "moon"]);
const CONTAINERS = new Set(["station", "city", "spaceport", "outpost"]);
/** A clinic in a station is the same point at any zoom. */
const INSIDE = 20_000;

export const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const length = (a: Vec3) => Math.hypot(a[0], a[1], a[2]);
export const gap = (a: Vec3, b: Vec3) => length(sub(a, b));

const minor = (p: ApiPlace) => (p.kind === "outpost" && /\bshelter\b/i.test(p.name ?? "")) || (p.kind === "station" && !p.docking && !p.gateway);

/** From how far a place on or around a body shows, in the body's radii. */
function bodyReach(p: ApiPlace): number {
  if (p.kind === "moon" || p.kind === "planet") return 140;
  if (minor(p)) return p.kind === "station" ? 9 : 2.5;
  if (p.kind === "station") return 40;
  return p.kind === "city" || p.kind === "spaceport" || p.kind === "district" ? 16 : 5;
}

/** ... and one alone in space, in parts of the system. */
function spaceReach(p: ApiPlace): number | null {
  if (p.gateway || p.docking || p.kind === "jump_point") return null;
  return p.kind === "station" ? 0.35 : 0.12;
}

function rankOf(p: ApiPlace, role: Role): number {
  if (role !== "place") return { star: 0, planet: 1, moon: 2 }[role];
  if (minor(p)) return 6;
  return p.gateway || ["station", "city", "spaceport", "jump_point"].includes(p.kind) ? 4 : 5;
}

const COLORS: Record<Role, string> = { star: "#ffd27a", planet: "#8fb3d9", moon: "#9aa4b1", place: "#92bce0" };

export function buildStarmap(places: ApiPlace[]): Starmap {
  const raw = new Map(places.map((p) => [p.id, p]));
  const up = (p: ApiPlace) => (p.parentId ? raw.get(p.parentId) : undefined);
  const star = places.find((p) => p.kind === "star");
  const origin: Vec3 = star?.position ?? [0, 0, 0];

  function bodyOf(p: ApiPlace): ApiPlace | undefined {
    if (p === star) return undefined;
    // The game hangs Lagrange points under their planet, but far away from it.
    const seen = new Set<string>();
    for (let at: ApiPlace | undefined = p; at && !seen.has(at.id); at = up(at)) {
      seen.add(at.id);
      if (at.lagrangePoint) return star;
      if (at !== p && BODIES.has(at.kind)) return at;
    }
    return star;
  }
  const inside = (p: ApiPlace) => {
    const parent = up(p);
    return !!parent && CONTAINERS.has(parent.kind) && !parent.lagrangePoint && gap(p.position, parent.position) < INSIDE;
  };

  const shown = places.filter((p) => p === star || !inside(p));
  const extent = Math.max(1e9, ...shown.filter((p) => p.kind === "planet").map((p) => gap(p.position, origin)));
  const byId = new Map<string, Item>();
  for (const p of shown) {
    // A planet under a planet is its moon, as Pyro IV is Pyro V's.
    const role: Role = p.kind === "star" ? "star" : p.kind === "moon" || (p.kind === "planet" && up(p)?.kind === "planet") ? "moon" : p.kind === "planet" ? "planet" : "place";
    byId.set(p.id, {
      id: p.id,
      name: p.name ?? p.slug,
      kind: p.kind,
      role,
      pos: sub(p.position, origin),
      radius: p.radius ?? 0,
      color: p.color ?? COLORS[role],
      body: null,
      near: null,
      rank: rankOf(p, role),
    });
  }
  for (const p of shown) {
    const item = byId.get(p.id)!;
    const body = bodyOf(p);
    item.body = (body && byId.get(body.id)) ?? null;
    if (item.role === "star" || item.role === "planet") continue;
    const share = spaceReach(p);
    if (item.body && item.body.role !== "star" && item.body.radius) item.near = item.body.radius * bodyReach(p);
    else item.near = share === null ? null : extent * share;
  }
  const items = [...byId.values()].sort((a, b) => a.rank - b.rank);
  // A place inside another is found there.
  for (const p of places) {
    const parent = up(p);
    if (!byId.has(p.id) && parent && byId.has(parent.id)) byId.set(p.id, byId.get(parent.id)!);
  }
  return { items, byId, star: star ? byId.get(star.id)! : null, extent };
}

/** "NyxSolarSystem", "Stanton2b" → "nyx", "stanton". */
export function systemOf(path: Place[] | null | undefined): string | null {
  const id = path?.[0]?.id.toLowerCase() ?? "";
  return SYSTEMS.find((s) => id.startsWith(s.id))?.id ?? null;
}

const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/**
 * The innermost of these names, outermost first, the map knows. Some names
 * are there many times: then the one on the body named before it, or none.
 */
export function findPlace(map: Starmap, names: (string | null | undefined)[]): Item | null {
  const known = names.filter((n): n is string => !!n?.trim());
  for (let i = known.length - 1; i >= 0; i--) {
    const hits = map.items.filter((p) => same(p.name, known[i]));
    if (hits.length === 1) return hits[0];
    const on = hits.filter((p) => p.body && known.slice(0, i).some((n) => same(n, p.body!.name)));
    if (on.length === 1) return on[0];
  }
  return null;
}

/** Where a path from the telemetry is. Only the star or system: somewhere in space. */
export function locate(map: Starmap, path: Place[] | null | undefined): Item | null {
  const found = findPlace(map, (path ?? []).map((p) => p.displayName));
  return found?.role === "star" ? null : found;
}

/** On the way from `from` to `to`, with `left` metres to go. */
export function along(from: Vec3, to: Vec3, left: number): Vec3 {
  const whole = gap(from, to);
  const share = whole > 0 ? Math.min(1, Math.max(0, left / whole)) : 0;
  return [0, 1, 2].map((i) => to[i] + (from[i] - to[i]) * share) as Vec3;
}

/** How much of an item shows, 0–1, with the camera this far from it or its body. */
export function visibility(item: Item, distance: number): number {
  return item.near === null ? 1 : Math.min(1, Math.max(0, 2 - distance / item.near));
}
