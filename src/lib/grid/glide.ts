// How the crates get from where they stand to where they are to stand. Packing knows no single
// crate, only how many of what, so each takes the way from the nearest one like it.
import { Quaternion, Vector3 } from "three";
import { spotBox, type Crate, type Hold, type Packed } from "./pack";

export const GLIDE_SECONDS = 0.55;
/** Among more than this of one kind, looking for the nearest would hold up the window. */
const MANY = 400;

/** A box in the scale of the hold it is in. */
interface Box { centre: Vector3; size: Vector3 }
/** A crate as it is drawn. */
export interface Stand {
  /** Those with the same one can stand in for each other. */
  kind: string;
  hold: number;
  to: Box;
  now: Box;
  from: Box | null;
}

const copy = (b: Box): Box => ({ centre: b.centre.clone(), size: b.size.clone() });
export const boxOf = (hold: Hold, spot: Crate["spot"]): Box => {
  const { centre, size } = spotBox(spot, hold.dimensions);
  return { centre: new Vector3(...centre), size: new Vector3(...size) };
};
export const kindOf = (crate: Crate, colours: string[]) => [crate.positionId ?? colours[crate.goods], crate.size, crate.item?.id].join("|");

const inScene = (hold: Hold, at: Vector3) => at.clone().applyQuaternion(new Quaternion(...hold.rotation)).add(new Vector3(...hold.centre));
/** The same box, seen from another hold. */
function seenFrom(box: Box, was: Hold, is: Hold): Box {
  if (was === is) return copy(box);
  const back = new Quaternion(...is.rotation).invert();
  const centre = inScene(was, box.centre).sub(new Vector3(...is.centre)).applyQuaternion(back);
  const size = box.size.clone().applyQuaternion(back.multiply(new Quaternion(...was.rotation)));
  return { centre, size: size.set(Math.abs(size.x), Math.abs(size.y), Math.abs(size.z)) };
}

const place = (s: Stand) => [s.kind, s.hold, ...s.to.centre.toArray().map((n) => n.toFixed(2)), ...s.to.size.toArray().map((n) => n.toFixed(2))].join("|");

/** Every crate where it is to stand. `before`: those drawn so far, or null when they weren't. */
export function stand({ holds }: Packed, colours: string[], before: Stand[] | null): { stands: Stand[]; /** Some have a new way to go. */ fresh: boolean } {
  const stands = holds.flatMap((hold, i) => hold.crates.map((c): Stand => {
    const to = boxOf(hold, c.spot);
    return { kind: kindOf(c, colours), hold: i, to, now: copy(to), from: null };
  }));
  if (!before) return { stands, fresh: false };

  const add = (all: Map<string, Stand[]>, key: string, s: Stand) => all.set(key, [...(all.get(key) ?? []), s]);
  // Those that stay, or are on their way there already.
  const placed = new Map<string, Stand[]>();
  for (const s of before) add(placed, place(s), s);
  const rest: Stand[] = [];
  for (const s of stands) {
    const same = placed.get(place(s))?.pop();
    if (same) Object.assign(s, { now: same.now, from: same.from });
    else rest.push(s);
  }
  const free = new Map<string, Stand[]>();
  for (const s of [...placed.values()].flat()) add(free, s.kind, s);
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
    // One that wasn't there before grows in its place.
    s.now = was ? seenFrom(was.now, holds[was.hold], holds[s.hold]) : { centre: s.to.centre.clone(), size: new Vector3() };
  }
  const news = new Set(rest);
  if (rest.length) for (const s of stands) s.from = s.from || news.has(s) ? copy(s.now) : null;
  return { stands, fresh: rest.length > 0 };
}

/** Moves a crate along its way; `done` from 0 to 1. Up a little on the way, over the others. */
export function glide(s: Stand, done: number) {
  if (!s.from) return;
  if (done >= 1) {
    s.now = copy(s.to);
    s.from = null;
    return;
  }
  const t = done * done * (3 - 2 * done);
  s.now.centre.lerpVectors(s.from.centre, s.to.centre, t);
  s.now.centre.y += Math.sin(Math.PI * t) * Math.min(2, s.from.centre.distanceTo(s.to.centre) * 0.25);
  s.now.size.lerpVectors(s.from.size, s.to.size, t);
}
