// A ship's holds with everything in them, as on fleetyards.net (GPLv3, fleetyards/fleetyards), so both draw a hold alike.
import { holdKeys, isRotated, landingSpot, liftable, orientation, pinPlacements, restsOnPinned, sameSpot, type HoldGridState, type PinnedPlacement, type Spot } from "./arrangement";
import { containerDef, occupy, placeInGrid, SCU_UNIT, type CargoHold, type ContainerRequest, type GridItem } from "./containers";
import { groupCargoHolds } from "./grouping";
import { holdPlacement } from "./placement";

type Triple = [number, number, number];
export interface Crate { size: number; goods: number; item?: GridItem; positionId?: string; spot: Spot }
export interface Hold {
  grid: HoldGridState;
  capacity: number;
  dimensions: CargoHold["dimensions"];
  /** Its centre and turn in the scene, in metres, y up. */
  centre: Triple;
  rotation: [number, number, number, number];
  crates: Crate[];
}
export interface Packed { holds: Hold[]; left: ContainerRequest[] }

/** Between two groups of holds, in cells. */
const GAP = 2;

/** Holds the hull export placed sit as in the ship; the others stand in a row. */
function layOut(holds: CargoHold[]): Pick<Hold, "centre" | "rotation">[] {
  const out: Pick<Hold, "centre" | "rotation">[] = new Array(holds.length);
  let offset = 0;
  for (const group of groupCargoHolds(holds)) {
    let row = 0;
    const boxes = group.holdIndices.map((index) => {
      const { x, y, z } = holds[index].dimensions;
      if (group.placed) return { index, ...holdPlacement(holds[index])! };
      const box = { index, centre: [row + x / 2, z / 2, 0] as Triple, extent: [x, z, y] as Triple, rotation: [0, 0, 0, 1] as Hold["rotation"] };
      row += x;
      return box;
    });
    const low = [0, 1, 2].map((a) => Math.min(...boxes.map((b) => b.centre[a] - b.extent[a] / 2)));
    const high = [0, 1, 2].map((a) => Math.max(...boxes.map((b) => b.centre[a] + b.extent[a] / 2)));
    for (const b of boxes) {
      out[b.index] = { centre: [b.centre[0] - low[0] + offset, b.centre[1] - low[1], b.centre[2] - (low[2] + high[2]) / 2], rotation: b.rotation };
    }
    offset += high[0] - low[0] + GAP * SCU_UNIT;
  }
  return out;
}

export function pack(cargoHolds: CargoHold[], requests: ContainerRequest[], placements: PinnedPlacement[]): Packed {
  const keys = holdKeys(cargoHolds);
  const places = layOut(cargoHolds);
  const holds = cargoHolds.map((hold, i): Hold => {
    const [gridX, gridY, gridZ] = [hold.dimensions.x, hold.dimensions.y, hold.dimensions.z].map((m) => Math.floor(m / SCU_UNIT));
    const grid = { key: keys[i], gridX, gridY, gridZ, maxSize: hold.maxContainerSize?.size || 32, occupied: new Uint8Array(gridX * gridY * gridZ) };
    return { grid, capacity: hold.capacity, dimensions: hold.dimensions, ...places[i], crates: [] };
  });
  const stand = (hold: Hold, { size, goods, item, positionId }: ContainerRequest, { x, y, z, cx, cy, cz }: Spot) =>
    hold.crates.push({ size, goods, item, positionId, spot: { x, y, z, cx, cy, cz } });

  const { pinned, remaining } = pinPlacements(placements, requests, holds.map((h) => h.grid));
  for (const { holdIndex, spot, request } of pinned) stand(holds[holdIndex], request, spot);

  // The largest first, into the smallest hold that takes it.
  const order = [...holds].sort((a, b) => a.capacity - b.capacity);
  const left: ContainerRequest[] = [];
  for (const request of [...remaining].sort((a, b) => b.size - a.size)) {
    const def = containerDef(request);
    let placed = 0;
    for (; def && placed < request.quantity; placed++) {
      let spot: Spot | undefined;
      const hold = order.find(({ grid: g }) => def.size <= g.maxSize && (spot = placeInGrid(def, g.gridX, g.gridY, g.gridZ, g.occupied)));
      if (!hold) break;
      stand(hold, request, spot!);
    }
    if (placed < request.quantity) left.push({ ...request, quantity: request.quantity - placed });
  }
  return { holds, left };
}

/** A spot's centre and size about the hold's centre; its height is the scene's y. */
export function spotBox({ x, y, z, cx, cy, cz }: Spot, d: CargoHold["dimensions"]): { centre: Triple; size: Triple } {
  return {
    centre: [(x + cx / 2) * SCU_UNIT - d.x / 2, (z + cz / 2) * SCU_UNIT - d.z / 2, (y + cy / 2) * SCU_UNIT - d.y / 2],
    size: [cx * SCU_UNIT, cz * SCU_UNIT, cy * SCU_UNIT],
  };
}

export interface Lifted { from: number; crate: Crate; rotated: boolean }
export interface Target { hold: number; spot: Spot; fits: boolean }

export const canLift = ({ grid }: Hold, crate: Crate) => !!crate.positionId && liftable(crate.spot, grid);
export const lift = (from: number, crate: Crate): Lifted => ({ from, crate, rotated: isRotated(containerDef(crate)!, crate.spot) });

/** Where a lifted crate lands with its middle over a cell of a hold. */
export function aim({ holds }: Packed, { from, crate, rotated }: Lifted, hold: number, cell: { x: number; y: number }): Target {
  const { grid, crates } = holds[hold];
  const own = (c: Crate) => hold === from && sameSpot(c.spot, crate.spot);
  // Its own cells are free while it is in the air.
  const occupied = grid.occupied.slice();
  if (hold === from) occupy(crate.spot, grid.gridX, grid.gridY, occupied, 0);
  const kept = new Uint8Array(grid.occupied.length);
  for (const c of crates) if (c.positionId && !own(c)) occupy(c.spot, grid.gridX, grid.gridY, kept);
  const def = containerDef(crate)!;
  const { spot, fits } = landingSpot(cell, orientation(def, rotated), { ...grid, occupied }, (s) => restsOnPinned(s, grid, kept));
  return { hold, spot, fits: fits && def.size <= grid.maxSize };
}

/** Every crate where it stands, the moved one where it was let go: what the player sees is what is kept. */
export function placementsOf({ holds }: Packed, moved?: Lifted, target?: Target): PinnedPlacement[] {
  return holds.flatMap((hold, index) =>
    hold.crates.flatMap((c): PinnedPlacement[] => {
      if (!c.positionId) return [];
      const away = moved && target && index === moved.from && sameSpot(c.spot, moved.crate.spot);
      const spot = away ? target.spot : c.spot;
      return [{ positionId: c.positionId, hold: holds[away ? target.hold : index].grid.key, x: spot.x, y: spot.y, z: spot.z, rotated: isRotated(containerDef(c)!, spot), size: c.size }];
    }),
  );
}
