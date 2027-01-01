// How the crates get to where they are to stand. Packing knows no single crate, only how many of
// what, so each takes the way from the nearest one like it, and what is new drops into place.
import { Quaternion, Vector3 } from "three";
import { spotBox, type Crate, type Hold, type Packed } from "./pack";

const GLIDE_SECONDS = 0.55;
// As on fleetyards.net (GPLv3, fleetyards/fleetyards).
const DROP_SECONDS = 0.38;
const DROP_HEIGHT = 6.25;
/** Between two that drop. A large load is not loaded for longer, but faster. */
const STAGGER_SECONDS = 0.05;
const LOADING_SECONDS = 3;
/** Among more than this of one kind, looking for the nearest would hold up the window. */
const MANY = 400;

/** In the scale of the hold it is in, its longer side along x before it is turned. */
export interface Box { centre: Vector3; size: Vector3; yaw: number }
/** A crate as it is drawn. */
export interface Stand {
  /** Those with the same one can stand in for each other. */
  kind: string;
  crate: Crate;
  hold: number;
  to: Box;
  now: Box;
  /** On its way from there, since then. */
  from: Box | null;
  start: number;
  /** It drops in, rather than coming from another place. */
  drops: boolean;
  /** 0 to 1: one that drops in fades in. */
  seen: number;
}

const copy = (b: Box): Box => ({ centre: b.centre.clone(), size: b.size.clone(), yaw: b.yaw });
const boxAt = (centre: Vector3, { x, y, z }: Vector3): Box => (z > x ? { centre, size: new Vector3(z, y, x), yaw: Math.PI / 2 } : { centre, size: new Vector3(x, y, z), yaw: 0 });
export const boxOf = (hold: Hold, spot: Crate["spot"]): Box => {
  const { centre, size } = spotBox(spot, hold.dimensions);
  return boxAt(new Vector3(...centre), new Vector3(...size));
};
export const kindOf = (crate: Crate, colours: string[]) => [crate.positionId ?? colours[crate.goods], crate.size, crate.item?.id].join("|");

const inScene = (hold: Hold, at: Vector3) => at.clone().applyQuaternion(new Quaternion(...hold.rotation)).add(new Vector3(...hold.centre));
/** The same box, seen from another hold. */
function seenFrom(box: Box, was: Hold, is: Hold): Box {
  if (was === is) return copy(box);
  const back = new Quaternion(...is.rotation).invert();
  const centre = inScene(was, box.centre).sub(new Vector3(...is.centre)).applyQuaternion(back);
  const along = new Vector3(Math.cos(box.yaw), 0, -Math.sin(box.yaw)).applyQuaternion(back.multiply(new Quaternion(...was.rotation)));
  return { centre, size: box.size.clone(), yaw: Math.atan2(-along.z, along.x) };
}
/** Half a turn looks the same, so none turns further than it must. */
const nearly = (yaw: number, to: number) => yaw - Math.PI * Math.round((yaw - to) / Math.PI);

const place = (s: Stand) => [s.kind, s.hold, ...s.to.centre.toArray().map((n) => n.toFixed(2)), ...s.to.size.toArray().map((n) => n.toFixed(2)), s.to.yaw > 0].join("|");

/** Every crate where it is to stand. `before`: those drawn so far; `moves`: whether they move, from `time` on. */
export function stand({ holds }: Packed, colours: string[], before: Stand[], moves: boolean, time: number): Stand[] {
  const stands = holds.flatMap((hold, i) => hold.crates.map((crate): Stand => {
    const to = boxOf(hold, crate.spot);
    return { kind: kindOf(crate, colours), crate, hold: i, to, now: copy(to), from: null, start: 0, drops: false, seen: 1 };
  }));
  if (!moves) return stands;

  const add = (all: Map<string, Stand[]>, key: string, s: Stand) => all.set(key, [...(all.get(key) ?? []), s]);
  // Those that stay, or are on their way there already.
  const placed = new Map<string, Stand[]>();
  for (const s of before) add(placed, place(s), s);
  const rest: Stand[] = [];
  for (const s of stands) {
    const same = placed.get(place(s))?.pop();
    if (same) Object.assign(s, { now: same.now, from: same.from, start: same.start, drops: same.drops, seen: same.seen });
    else rest.push(s);
  }
  const free = new Map<string, Stand[]>();
  for (const s of [...placed.values()].flat()) if (s.seen) add(free, s.kind, s);
  const fresh: Stand[] = [];
  for (const s of rest) {
    const like = free.get(s.kind) ?? [];
    let nearest = like.length - 1;
    if (like.length <= MANY) {
      const goal = inScene(holds[s.hold], s.to.centre);
      let far = Infinity;
      like.forEach((o, i) => {
        const d = inScene(holds[o.hold], o.now.centre).distanceToSquared(goal);
        if (d < far) [far, nearest] = [d, i];
      });
    }
    const [was] = nearest < 0 ? [] : like.splice(nearest, 1);
    if (!was) {
      fresh.push(s);
      continue;
    }
    s.now = seenFrom(was.now, holds[was.hold], holds[s.hold]);
    s.now.yaw = nearly(s.now.yaw, s.to.yaw);
    s.from = copy(s.now);
    s.start = time;
  }
  // The lowest first, so that none waits in the air for the one below.
  fresh.sort((a, b) => a.crate.spot.z - b.crate.spot.z);
  const stagger = Math.min(STAGGER_SECONDS, LOADING_SECONDS / fresh.length);
  fresh.forEach((s, i) => {
    s.from = copy(s.to);
    s.from.centre.y += DROP_HEIGHT;
    Object.assign(s, { now: copy(s.from), start: time + i * stagger, drops: true, seen: 0 });
  });
  return stands;
}

/** Moves a crate along its way. Up a little on the way, over the others. */
export function glide(s: Stand, time: number) {
  if (!s.from) return;
  const done = Math.max(0, (time - s.start) / (s.drops ? DROP_SECONDS : GLIDE_SECONDS));
  if (done >= 1) {
    Object.assign(s, { now: copy(s.to), from: null, drops: false, seen: 1 });
    return;
  }
  if (s.drops) {
    s.now.centre.lerpVectors(s.to.centre, s.from.centre, (1 - done) ** 3);
    s.seen = time < s.start ? 0 : Math.min(1, done * 2.5 + 0.01);
    return;
  }
  const t = done * done * (3 - 2 * done);
  s.now.centre.lerpVectors(s.from.centre, s.to.centre, t);
  s.now.centre.y += Math.sin(Math.PI * t) * Math.min(2, s.from.centre.distanceTo(s.to.centre) * 0.25);
  s.now.size.lerpVectors(s.from.size, s.to.size, t);
  s.now.yaw = s.from.yaw + (s.to.yaw - s.from.yaw) * t;
}
