// The ships of the player's hangar and what they carry, as src-tauri/src/hangar.rs loads them.
import { computed, onUnmounted, ref, shallowRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useSync } from "./sync";

export interface HangarShip {
  id: string;
  name: string | null;
  serial: string | null;
  model: string;
  slug: string;
  image: string | null;
  /** The picture of it in its surroundings. */
  art: string | null;
  /** In SCU: the cargo grid, and the storage for personal things. */
  cargo: number;
  storage: number;
  moduleIds: string[];
  flightReady: boolean;
}
interface Ships { access: "unlinked" | "no-scope" | "ready"; ships: HangarShip[] }

export const shipTitle = (s: HangarShip) => s.name ?? s.model;
export const shipDetails = (s: HangarShip) => [s.name ? s.model : null, s.serial].filter(Boolean).join(" · ");
export const carries = (s: HangarShip) => s.cargo > 0 || s.storage > 0;

/** The hangar, the ship chosen from it, and the one the player is in. */
export function useHangar() {
  const { status: sync } = useSync();
  const found = shallowRef<Ships | null>(null);
  const problem = ref<string | null>(null);
  const loading = ref(false);
  const chosen = ref<string | null>(null);
  const flown = ref<string | null>(null);
  let asked = 0;

  const ships = computed(() => found.value?.ships ?? []);
  const ship = computed(() => ships.value.find((s) => s.id === (chosen.value ?? flown.value)) ?? null);

  async function load() {
    const mine = ++asked;
    loading.value = true;
    problem.value = null;
    try {
      const ships = await invoke<Ships>("hangar_ships");
      if (mine === asked) found.value = ships;
    } catch (e) {
      if (mine === asked) problem.value = String(e);
    } finally {
      if (mine === asked) loading.value = false;
    }
  }

  // The game only names the model. Several of one need the pick from the dashboard.
  async function findFlown() {
    const className = sync.value?.telemetry.shipClass ?? null;
    if (!className || !ships.value.length) {
      flown.value = null;
      return;
    }
    const [picked, known] = await Promise.all([
      invoke<string | null>("hangar_picked", { className }).catch(() => null),
      invoke<{ slug: string } | null>("holo_ship", { className }).catch(() => null),
    ]);
    if (sync.value?.telemetry.shipClass !== className) return;
    const alike = ships.value.filter((s) => s.slug === known?.slug);
    flown.value = (alike.find((s) => s.id === picked) ?? (alike.length === 1 ? alike[0] : null))?.id ?? null;
  }
  watch([() => sync.value?.telemetry.shipClass, ships], findFlown, { immediate: true });

  // What one account has is not for the next.
  watch(
    () => sync.value && `${sync.value.linked}:${sync.value.outdatedLogin}:${sync.value.account?.username}`,
    (login) => {
      if (!login) return;
      found.value = null;
      chosen.value = null;
      load();
    },
    { immediate: true },
  );
  onUnmounted(() => asked++);

  return { access: computed(() => found.value?.access ?? null), ships, ship, flown, chosen, problem, loading, load };
}
