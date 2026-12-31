// What to draw on a ship's hull for a loadout: which part sits where, and in which colour.
// The rules are those of fleetyards.net (GPLv3, fleetyards/fleetyards: utils/loadoutPreview.ts).
import { KINDS, kindsOf, type Place } from "./fitting";

interface Port {
  name: string;
  parent: string | null;
  helper: string | null;
  position: [number, number, number];
  rotation: [number, number, number, number];
  types: { type: string }[];
  /** The part the ship comes with. */
  defaultItem: string | null;
  geometry: string | null;
  /** Left out of the hull. */
  stripped: boolean;
  /** Drawn with the part it belongs to. */
  inParentHolo: boolean;
}
interface ModuleHull { scKey: string; holoHullUrl: string; ports: Port[] }
/** As `holo_loadout` in src-tauri/src/holo.rs gets it. */
export interface Preview {
  holoHull?: { url: string } | null;
  ports: Port[];
  items: { scKey: string; holoUrl: string }[];
  moduleHulls?: ModuleHull[];
}

export interface Mount {
  position: Port["position"];
  rotation: Port["rotation"];
  url?: string;
  /** Of the slot, if it is one of the loadout's. */
  path?: string;
  colour?: string;
  /** Part of the ship itself, as a module is. */
  hull: boolean;
  mounts: Mount[];
}

interface Node { port: Port; children: Node[] }
// The game mixes `Hardpoint_cooler_left` and `hardpoint_power_plant`.
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** A port hangs off the last one before it with its parent's name: every rack has its own `missile_01_attach`. */
function treeOf(ports: Port[]): Node[] {
  const roots: Node[] = [];
  const seen: Node[] = [];
  for (const port of ports) {
    const node: Node = { port, children: [] };
    if (port.parent) {
      const parent = seen.filter((n) => same(n.port.name, port.parent!)).at(-1);
      // Without it there is no telling where this one is.
      if (!parent) continue;
      parent.children.push(node);
    } else roots.push(node);
    seen.push(node);
  }
  return roots;
}

/** In neither the hull nor the hologram of another part. */
const drawn = (p: Port) => (p.stripped || !p.geometry || !p.defaultItem) && !p.inParentHolo && !!p.helper;

export function mountsOf(preview: Preview, tree: Place[]): Mount[] {
  const known = new Map(preview.items.map((i) => [i.scKey.toLowerCase(), i.holoUrl]));
  const hulls = new Map((preview.moduleHulls ?? []).map((h) => [h.scKey.toLowerCase(), h]));
  const kinds = kindsOf(tree);
  const byKey = <T>(all: Map<string, T>, key?: string | null) => (key ? all.get(key.toLowerCase()) : undefined);
  /** The fitted module's, or the one the ship comes with: an empty bay is its base module, not a hole. */
  const hullOf = (port: Port, place: Place | undefined, swapped: boolean) => byKey(hulls, place?.part ? place.part.scKey : swapped ? null : port.defaultItem);

  // `swapped`: these are the ports of the stock part, and another sits there now.
  const build = (nodes: Node[], places?: Place[], swapped = false, above?: string): Mount[] =>
    nodes.flatMap(({ port, children }): Mount[] => {
      const place = places?.find((p) => same(p.slot.name, port.name));
      const shown = drawn(port);
      const hull = shown ? hullOf(port, place, swapped) : undefined;
      if (place && !place.part && !place.slot.docked && !hull) return [];

      let url = hull?.holoHullUrl;
      if (!hull && shown) {
        if (place) url = place.part?.holoUrl ?? byKey(known, place.part?.scKey);
        else if (!swapped) url = byKey(known, port.defaultItem);
      }
      const colour = (place && KINDS[kinds.get(place.path) ?? ""]?.holo) ?? above;
      // A docked vehicle is on a port of its own that the loadout's slots skip.
      const vehicle = port.types.some((t) => t.type === "NOITEM_Vehicle");
      const mounts = hull
        ? build(treeOf(hull.ports), place?.below)
        : vehicle
          ? build(children, places, swapped, colour)
          : build(children, place?.below, !!place && place.part?.id !== place.slot.stock?.id, colour);
      if (!url && !mounts.length) return [];
      return [{ position: port.position, rotation: port.rotation, url, path: place?.path, colour, hull: !!hull, mounts }];
    });
  return build(treeOf(preview.ports), tree);
}
