// Beacons, as src-tauri/src/beacons.rs keeps them.
import { onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { faBoxesStacked, faBriefcaseMedical, faBullhorn, faGasPump, faGem, faHandFist, faTaxi, type IconDefinition } from "@fortawesome/free-solid-svg-icons";
import type { Place } from "./squad";

export const KINDS: Record<string, { title: string; needs: string; icon: IconDefinition }> = {
  medical: { title: "Medical help", needs: "needs medical help", icon: faBriefcaseMedical },
  combat: { title: "Backup in a fight", needs: "needs backup", icon: faHandFist },
  refuel: { title: "Fuel", needs: "needs fuel", icon: faGasPump },
  transport: { title: "A lift", needs: "needs a lift", icon: faTaxi },
  cargo: { title: "Hauling", needs: "needs a hauler", icon: faBoxesStacked },
  mining: { title: "Mining", needs: "needs a miner", icon: faGem },
  other: { title: "Something else", needs: "needs help", icon: faBullhorn },
};
export const kindOf = (kind: string) => KINDS[kind] ?? KINDS.other;

export interface User {
  id: string;
  username: string;
}

export interface Beacon {
  id: string;
  kind: string;
  note: string;
  reward: number | null;
  user: User;
  squad: boolean;
  friends: boolean;
  fleets: { id: string; name: string }[];
  place: Place | null;
  shard: string | null;
  helpersWanted: number;
  /** Everybody for the caller and the helpers, otherwise those the player knows. */
  helpers: User[];
  helperCount: number;
  helping: boolean;
  declined: boolean;
  createdAt: string;
  expiresAt: string;
}

// Mirrors Status in src-tauri/src/beacons.rs.
export interface BeaconStatus {
  access: "loading" | "unlinked" | "no-scope" | "unavailable" | "ready";
  live: boolean;
  problem: string | null;
  own: Beacon | null;
  beacons: Beacon[];
  fleets: { id: string; name: string }[];
  friendCount: number;
  muted: string[];
  alert: { id: string; at: string } | null;
  notice: { text: string; at: string } | null;
}

export interface BeaconHere {
  place: string | null;
  shard: string | null;
  fixAt: string | null;
}

export interface BeaconCall {
  kind: string;
  note: string;
  reward: number | null;
  helpersWanted: number;
  squad: boolean;
  friends: boolean;
  fleetIds: string[];
  place: boolean;
  exact: boolean;
}

export const money = (amount: number) => `${amount.toLocaleString("en")} aUEC`;

/** "Daymar · Crusader": the last two steps that have a name, without the system and its star. */
export function placeName(place: Place | null): string | null {
  const path = place?.hierarchy?.length ? place.hierarchy.slice(1).filter((p) => !p.id.endsWith("Star")) : [];
  const names = (path.length ? path : place ? [place] : []).map((p) => p.displayName).filter(Boolean);
  return [...new Set(names.slice(-2).reverse())].join(" · ") || null;
}

/** "Bex, Rho", "Bex and 1 more", "2 players". */
export function coming(b: Beacon): string {
  const names = b.helpers.map((u) => u.username).join(", ");
  const more = b.helperCount - b.helpers.length;
  if (more < 1) return names;
  return names ? `${names} and ${more} more` : `${more} ${more === 1 ? "player" : "players"}`;
}

export function useBeacons() {
  const status = ref<BeaconStatus | null>(null);
  const error = ref<string | null>(null);
  const busy = ref(false);
  let unlisten: UnlistenFn | null = null;

  /** Returns whether it worked. */
  async function call(cmd: string, args?: Record<string, unknown>): Promise<boolean> {
    error.value = null;
    busy.value = true;
    try {
      status.value = await invoke<BeaconStatus>(cmd, args);
      return true;
    } catch (e) {
      error.value = String(e);
      return false;
    } finally {
      busy.value = false;
    }
  }

  onMounted(async () => {
    unlisten = await listen<BeaconStatus>("beacons", (e) => (status.value = e.payload));
    status.value = await invoke<BeaconStatus>("beacons_status");
  });
  onUnmounted(() => unlisten?.());

  return {
    status,
    error,
    busy,
    refresh: async () => (status.value = await invoke<BeaconStatus>("beacons_refresh")),
    send: (beacon: BeaconCall) => call("beacons_send", { call: beacon }),
    close: (id: string, done: boolean) => call("beacons_close", { id, done }),
    respond: (id: string) => call("beacons_respond", { id }),
    withdraw: (id: string) => call("beacons_withdraw", { id }),
    decline: (id: string, user: string) => call("beacons_decline", { id, user }),
    mute: (kind: string, on: boolean) => call("beacons_mute", { kind, on }),
  };
}
