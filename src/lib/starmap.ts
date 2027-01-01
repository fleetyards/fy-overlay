// What the overlay puts on the web app's map (src/web/frontend/components/Starmap):
// where the names the game gives are, and the markers, as that map takes them.
import type { LivePin } from "@/live";
import { toScene, UNIT, type StarmapItem, type StarmapScene, type StarmapVector } from "@/frontend/components/Starmap/layout";
import { LocationKindEnum, type Location, type MarkerKindEnum } from "@/services/fyApi";
import type { Marker, TheirMarker } from "./markers";
import type { Place } from "./squad";

/** From src-tauri/src/starmap.rs. */
export interface Here {
  connected: boolean;
  path: Place[];
  jump: { destination: Place | null; remainingM: number | null } | null;
}

/** The short name of a system in the game's ids and in markers: "stanton" of "stanton-system". */
const shortName = (system: Pick<Location, "slug">) => system.slug.split("-")[0];

/** Of "NyxSolarSystem", "Stanton2b" or "stanton". */
export function systemNamed<S extends Pick<Location, "slug">>(systems: S[], id: string | null | undefined): S | null {
  const start = id?.toLowerCase();
  return (start && systems.find((s) => start.startsWith(shortName(s)))) || null;
}
export const systemOf = <S extends Pick<Location, "slug">>(systems: S[], path: Place[] | null | undefined) => systemNamed(systems, path?.[0]?.id);

const BODIES = ["star", "planet", "moon"];

/** What an item lies in, from the nearest out to the star. */
export function around(scene: StarmapScene, item: StarmapItem): StarmapItem[] {
  const found: StarmapItem[] = [];
  for (let at: StarmapItem | undefined = item; at && !found.includes(at); at = scene.items.find((i) => i.key === at!.anchor)) found.push(at);
  return found.slice(1);
}
const bodyOf = (scene: StarmapScene, item: StarmapItem) => around(scene, item).find((i) => BODIES.includes(i.role));

const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/**
 * The innermost of these names, outermost first, the map knows. Some names
 * are there many times: then the one on the body named before it, or none.
 */
export function findPlace(scene: StarmapScene, names: (string | null | undefined)[]): StarmapItem | null {
  const known = names.filter((n): n is string => !!n?.trim());
  for (let i = known.length - 1; i >= 0; i--) {
    const hits = scene.items.filter((p) => same(p.name, known[i]));
    if (hits.length === 1) return hits[0];
    const on = hits.filter((p) => {
      const body = bodyOf(scene, p);
      return body && known.slice(0, i).some((n) => same(n, body.name));
    });
    if (on.length === 1) return on[0];
  }
  return null;
}

/** Where a path from the telemetry is. Only the star or system: somewhere in space. */
export function locate(scene: StarmapScene, path: Place[] | null | undefined): StarmapItem | null {
  const found = findPlace(scene, (path ?? []).map((p) => p.displayName));
  return found?.role === "star" ? null : found;
}

/** In metres, between two points of a scene. */
export const gap = (a: StarmapVector, b: StarmapVector) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]) * UNIT;

/** On the way from `from` to `to`, with `left` metres to go. */
export function along(from: StarmapVector, to: StarmapVector, left: number): StarmapVector {
  const whole = gap(from, to);
  const share = whole > 0 ? Math.min(1, Math.max(0, left / whole)) : 0;
  return [0, 1, 2].map((i) => to[i] + (from[i] - to[i]) * share) as StarmapVector;
}

/** The system on screen, with the star's place in the game's own coordinates. */
export interface Opened {
  id: string;
  scene: StarmapScene;
  star: StarmapVector;
}

/** Where a marker is in the open system: in space exactly there, on the ground at its place, since planets turn. */
export function markerAt(m: Marker, { scene, star }: Opened): { position: StarmapVector; item: StarmapItem | null } | null {
  const position = toScene(m.spot.pos, star, UNIT);
  if (!m.spot.body) return { position, item: null };
  const at = findPlace(scene, (m.near ?? "").split(" · ").reverse());
  const bodies = scene.items.filter((i) => i.role === "planet" || i.role === "moon");
  const item = at && at.role !== "star" ? at : bodies.sort((a, b) => gap(a.position, position) - gap(b.position, position))[0];
  return item ? { position: item.position, item } : null;
}

/** A marker as the web app's map takes it. Of one in a system that isn't open, only the system is known. */
export function onMap(m: Marker | TheirMarker, systems: Location[], opened: Opened | null): LivePin | null {
  const system = systemNamed(systems, m.spot.system);
  if (!system) return null;
  const item = opened?.id === system.id ? markerAt(m, opened)?.item : null;
  return {
    id: m.id,
    name: m.name,
    note: m.note,
    kind: m.kind as MarkerKindEnum,
    near: m.near,
    position: { system: m.spot.system, body: m.spot.body, pos: m.spot.pos },
    squad: m.squad,
    friends: m.friends,
    fleets: m.fleets,
    location: { ...system, kind: LocationKindEnum.SYSTEM },
    path: [...(item && opened ? [item, ...around(opened.scene, item)].map((i) => i.key) : []), system.id],
    ...("from" in m && m.from ? { user: { username: m.from } } : {}),
  };
}
