// What an inventory is hauled in, as on fleetyards.net (GPLv3, fleetyards/fleetyards), so both draw a hold alike.
import type { Lot } from "../cargo";
import { CARGO_SIZES, containerDef, placeInGrid, SCU_UNIT, type CargoHold, type ContainerRequest, type GridItem } from "./containers";

export interface Goods {
  label: string;
  commodity?: string;
  /** In whole SCU, as nothing smaller has a place on a grid. */
  scu: number;
  item?: GridItem;
  count?: number;
  /** Set if they are one stock position only: only then can a crate of them be stood somewhere by hand. */
  positionId?: string;
}
/** A component or storage container that may stand on the grid as itself. */
export interface Thing { kind: "component" | "equipment"; slug: string }
export const thingKey = (t: Thing) => `${t.kind}/${t.slug}`;

export function thingOf({ item, volumeScu, netQuantity, category }: Lot): Thing | undefined {
  if (!item?.slug || !volumeScu || netQuantity < 1) return undefined;
  if (item.type === "Component") return { kind: "component", slug: item.slug };
  if (item.type === "Equipment" && category === "container" && CARGO_SIZES.includes(volumeScu / netQuantity)) return { kind: "equipment", slug: item.slug };
  return undefined;
}

/** Each commodity on its own, what stands on the grid as itself, and all other gear together. */
export function stow(stock: Lot[], itemOf: (thing: Thing) => GridItem | undefined): Goods[] {
  const groups = new Map<string, Goods & { ids: Set<string> }>();
  const group = (key: string, make: () => Goods) => {
    let g = groups.get(key);
    if (!g) groups.set(key, (g = { ...make(), ids: new Set() }));
    return g;
  };
  for (const lot of stock) {
    if (lot.volumeScu == null) continue;
    const thing = thingOf(lot);
    const item = thing && itemOf(thing);
    if (thing && item) {
      const g = group(`item:${thingKey(thing)}`, () => ({ label: item.name, item, count: 0, scu: 0 }));
      const count = Math.floor(lot.netQuantity);
      g.count! += count;
      g.scu += item.cells.x * item.cells.y * item.cells.z * count;
      g.ids.add(lot.id);
      continue;
    }
    const commodity = lot.item?.type === "Commodity" ? (lot.item.slug ?? undefined) : undefined;
    const bulk = !!commodity || lot.category === "commodity";
    const g = group(bulk ? (commodity ?? `name:${lot.name}`) : "gear:", () => ({ label: bulk ? lot.name : "Other gear", commodity, scu: 0 }));
    g.scu += lot.volumeScu;
    if (bulk) g.ids.add(lot.id);
  }
  return [...groups.values()]
    .map(({ ids, ...g }) => ({
      ...g,
      // Rounded first: three lots of 0.1 must not come to a hair over 0.3.
      scu: Math.ceil(Number(g.scu.toFixed(4))),
      ...(ids.size === 1 ? { positionId: [...ids][0] } : {}),
    }))
    .filter((g) => g.scu > 0)
    .sort((a, b) => b.scu - a.scu);
}

/** Told apart from one another; a longer list starts over. */
const COLOURS = ["#4fc3f7", "#ffb74d", "#81c784", "#f06292", "#fff176", "#9575cd", "#4db6ac", "#e57373", "#aed581", "#7986cb", "#a1887f"];
const GEAR = "#90a4ae";
/** The colour of what is carried, by its name: the same in the grid and in the list. */
export function coloursOf(stock: Lot[]): (name: string) => string {
  const scu = new Map<string, number>();
  for (const l of stock) if (l.volumeScu != null && (l.item?.type === "Commodity" || l.category === "commodity" || thingOf(l))) scu.set(l.name, (scu.get(l.name) ?? 0) + l.volumeScu);
  const names = [...scu].sort(([a, x], [b, y]) => y - x || a.localeCompare(b)).map(([name]) => name);
  const found = new Map(names.map((name, i) => [name, COLOURS[i % COLOURS.length]]));
  return (name) => found.get(name) ?? GEAR;
}

type SizesOf = (commodity?: string) => number[];

/** The fewest containers the goods come in, none larger than `largest`. */
const containersFor = (goods: Goods[], sizesOf: SizesOf, largest: number): ContainerRequest[] =>
  goods.flatMap(({ commodity, scu, item, count, positionId }, index): ContainerRequest[] => {
    if (item) return count ? [{ size: item.cells.x * item.cells.y * item.cells.z, quantity: count, item, goods: index, positionId }] : [];
    let remaining = scu;
    return [...sizesOf(commodity), ...CARGO_SIZES]
      .filter((size) => size <= largest)
      .flatMap((size) => {
        const quantity = Math.floor(remaining / size);
        remaining -= quantity * size;
        return quantity ? [{ size, quantity, goods: index, positionId }] : [];
      });
  });

const largestIn = (hold: CargoHold) => hold.maxContainerSize?.size || 32;

function stowedScu(requests: ContainerRequest[], holds: CargoHold[]) {
  const grids = [...holds]
    .sort((a, b) => a.capacity - b.capacity)
    .map((hold) => {
      const [x, y, z] = [hold.dimensions.x, hold.dimensions.y, hold.dimensions.z].map((m) => Math.floor(m / SCU_UNIT));
      return { hold, x, y, z, occupied: new Uint8Array(x * y * z) };
    });
  let stowed = 0;
  for (const request of [...requests].sort((a, b) => b.size - a.size)) {
    const def = containerDef(request);
    if (!def) continue;
    for (let nth = 0; nth < request.quantity; nth++) {
      // Holds only ever fill up.
      if (!grids.some(({ hold, x, y, z, occupied }) => def.size <= largestIn(hold) && placeInGrid(def, x, y, z, occupied))) break;
      stowed += def.size;
    }
  }
  return stowed;
}

/**
 * The largest containers that get all of it into the hold: the biggest crates would leave
 * corners empty and say that a load doesn't fit which the ship is carrying.
 */
export function crates(goods: Goods[], sizesOf: SizesOf, holds: CargoHold[]): ContainerRequest[] {
  const largest = Math.max(...holds.map(largestIn));
  const capacity = holds.reduce((sum, hold) => sum + hold.capacity, 0);
  const total = goods.reduce((sum, { scu }) => sum + scu, 0);
  let best = containersFor(goods, sizesOf, largest);
  if (total > capacity) return best;
  let most = stowedScu(best, holds);
  for (const size of CARGO_SIZES.filter((size) => size < largest)) {
    if (most === total) break;
    const requests = containersFor(goods, sizesOf, size);
    const stowed = stowedScu(requests, holds);
    if (stowed > most) {
      best = requests;
      most = stowed;
    }
  }
  return best;
}

/** More is not worth the graphics card's while. Cut down evenly, so that everything there is stays in the picture. */
const MOST = 1000;
export function drawable(requests: ContainerRequest[]): ContainerRequest[] {
  const share = MOST / requests.reduce((sum, { quantity }) => sum + quantity, 0);
  return share < 1 ? requests.map((r) => ({ ...r, quantity: Math.max(1, Math.floor(r.quantity * share)) })) : requests;
}
