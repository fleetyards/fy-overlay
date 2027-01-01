// The markers, as src-tauri/src/markers.rs keeps them.
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  faBoxOpen,
  faGem,
  faHouse,
  faLocationDot,
  faMountain,
  faShuttleSpace,
  faTriangleExclamation,
  faUsers,
  type IconDefinition,
} from "@fortawesome/free-solid-svg-icons";

export const KINDS: Record<string, { title: string; icon: IconDefinition }> = {
  spot: { title: "Place", icon: faLocationDot },
  ship: { title: "Ship", icon: faShuttleSpace },
  cave: { title: "Cave", icon: faMountain },
  outpost: { title: "Outpost", icon: faHouse },
  wreck: { title: "Wreck or loot", icon: faBoxOpen },
  resource: { title: "Resources", icon: faGem },
  danger: { title: "Danger", icon: faTriangleExclamation },
  meeting: { title: "Meeting point", icon: faUsers },
};
/** What the player calls a new marker. Without a name it gets that of the place. */
export interface Details {
  name: string;
  note: string;
  kind: string;
}

export const kindOf = (kind: string) => KINDS[kind] ?? KINDS.spot;

/** "your squad, your friends, Fleet" for the player's own, "a friend, Fleet" for somebody else's. */
export const sharedWith = (m: Marker, own = true) => [m.squad && "your squad", m.friends && (own ? "your friends" : "a friend"), ...m.fleets.map((f) => f.name)].filter(Boolean).join(", ");

export interface Marker {
  id: string;
  name: string;
  note: string;
  kind: string;
  near: string | null;
  shared: boolean;
  /** The class of the player's ship this marker moves with. */
  ship: string | null;
  spot: { system: string; body: string | null; at: string; pos: [number, number, number] };
  /** Leads to somebody who sent a beacon; it can't be shared. */
  helper: boolean;
  /** Whom it is shared with; of somebody else's, only those the player is one of. */
  squad: boolean;
  friends: boolean;
  fleets: Fleet[];
}

export interface Fleet {
  id: string;
  name: string;
}

/** Everybody who shall see a marker. */
export interface Audience {
  squad: boolean;
  friends: boolean;
  fleetIds: string[];
}

/** A marker somebody else shares. */
export interface TheirMarker extends Marker {
  from: string;
}

/** Fleets can share hundreds, so those of the squad and of friends come first. */
const rank = (m: Marker) => (m.squad ? 0 : m.friends ? 1 : 2);
export const nearestFirst = (list: TheirMarker[]) => [...list].sort((a, b) => rank(a) - rank(b));
/** How many of them to list at first. */
export const FEW = 5;

// Mirrors Way in src-tauri/src/markers/geo.rs; distances in metres.
export type Way =
  | { step: "system"; system: string }
  | { step: "body"; body: string; distance: number }
  | { step: "ground"; distance: number; bearing: number | null; up: number }
  | { step: "space"; distance: number }
  | { step: "there"; distance: number };

export interface Guide {
  id: string;
  name: string;
  kind: string;
  near: string | null;
  way: Way | null;
  /** Followed from the ship's instruments since the player was located. */
  estimated: boolean;
}

// Mirrors Status in src-tauri/src/markers.rs.
export interface MarkerStatus {
  markers: Marker[];
  theirs: TheirMarker[];
  /** Those the player can share with. */
  fleets: Fleet[];
  friendCount: number;
  guiding: string | null;
  guide: Guide | null;
  fix: { at: string; near: string | null } | null;
  state: "idle" | "typing" | "waiting";
  problem: string | null;
  problemAt: string | null;
  heading: number | null;
  notice: { kind: string; title: string; text: string; at: string } | null;
  autoShip: boolean;
  types: boolean;
  sync: "local" | "no-scope" | "unavailable" | "synced" | "error";
  syncProblem: string | null;
}

const SYSTEMS: Record<string, string> = { stanton: "Stanton", pyro: "Pyro", nyx: "Nyx" };
export const systemName = (id: string) => SYSTEMS[id] ?? id;

export function distance(metres: number): string {
  if (metres < 1000) return `${Math.round(metres / 10) * 10} m`;
  const km = metres / 1000;
  if (km < 20) return `${km.toFixed(1)} km`;
  if (km < 1e5) return `${Math.round(km).toLocaleString("en")} km`;
  return km < 1e6 ? `${Math.round(km / 1000)} Mm` : `${(km / 1e6).toFixed(1)} Gm`;
}

export const degrees = (d: number) => `${String(Math.round(d) % 360).padStart(3, "0")}°`;

/** How far to turn, −180 to 180: to the right is positive. */
export const turn = (heading: number, bearing: number) => ((bearing - heading + 540) % 360) - 180;

/** What to do next, in words. */
export function step(way: Way | null, estimated = false): string {
  switch (way?.step) {
    case "system":
      return `Go to the ${systemName(way.system)} system`;
    case "body":
      return `Travel to ${way.body}`;
    case "ground":
      return estimated ? `About ${distance(way.distance)}` : distance(way.distance);
    case "space":
      return `${distance(way.distance)} away, in space`;
    case "there":
      return estimated ? "You should be close" : "You're there";
    default:
      return "Where are you?";
  }
}

/** Above or below, when it matters. */
export const climb = (up: number) => (Math.abs(up) < 200 ? "" : `${distance(Math.abs(up))} ${up > 0 ? "higher" : "lower"}`);

export function ago(at: string, now: number): string {
  const min = Math.floor(Math.max(0, now - new Date(at).getTime()) / 60_000);
  if (min < 1) return "just now";
  return min < 60 ? `${min} min ago` : `${Math.floor(min / 60)} h ago`;
}

export function useMarkers() {
  const status = ref<MarkerStatus | null>(null);
  const heading = ref<number | null>(null);
  const error = ref<string | null>(null);
  const markers = computed(() => status.value?.markers ?? []);
  const theirs = computed(() => status.value?.theirs ?? []);
  const unlisten: UnlistenFn[] = [];

  function take(s: MarkerStatus) {
    status.value = s;
    heading.value = s.heading;
  }
  async function run<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
    error.value = null;
    try {
      return await invoke<T>(cmd, args);
    } catch (e) {
      error.value = String(e);
    }
  }
  async function call(cmd: string, args?: Record<string, unknown>) {
    const s = await run<MarkerStatus>(cmd, args);
    if (s) take(s);
    return !!s;
  }

  onMounted(async () => {
    unlisten.push(await listen<MarkerStatus>("markers", (e) => take(e.payload)));
    unlisten.push(await listen<number | null>("markers-heading", (e) => (heading.value = e.payload)));
    unlisten.push(
      await listen<{ id: string; way: Way; estimated: boolean }>("markers-way", ({ payload: { id, way, estimated } }) => {
        const guide = status.value?.guide;
        if (status.value && guide?.id === id) status.value = { ...status.value, guide: { ...guide, way, estimated } };
      }),
    );
    await call("markers_list");
  });
  onUnmounted(() => unlisten.forEach((u) => u()));

  return {
    status,
    markers,
    theirs,
    heading,
    error,
    locate: () => run<boolean>("markers_locate"),
    stopWaiting: () => run("markers_stop_waiting"),
    edit: (m: Marker, change: Partial<Marker>) => {
      const { id, name, note, kind } = { ...m, ...change };
      return call("markers_edit", { id, name, note, kind });
    },
    rename: (id: string, name: string) => call("markers_rename", { id, name }),
    remove: (id: string) => call("markers_remove", { id }),
    guide: (id: string | null) => call("markers_guide", { id }),
    code: (id: string) => run<string>("markers_code", { id }),
    add: (code: string) => call("markers_import", { code }),
    share: (id: string, to: Audience) => call("markers_share", { id, to }),
    keep: (id: string) => call("markers_keep", { id }),
    autoShip: (on: boolean) => call("markers_auto_ship", { on }),
  };
}
