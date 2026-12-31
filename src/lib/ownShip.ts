// Which of the player's hangar ships they fly, as src-tauri/src/ships.rs finds it.
import { computed, onUnmounted, ref, watch, type Ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useSync } from "./sync";

export interface OwnShip { id: string; name: string | null; serial: string | null }
const RETRY = 60_000;
interface OwnShips { ships: OwnShip[]; current: string | null }

/** `ship`: null unless the player flies it: the game doesn't say whose a ship is. */
export function useOwnShip(ship: Ref<{ className: string; slug: string } | null>) {
  const found = ref<OwnShips | null>(null);
  const asking = ref(false);
  const problem = ref<string | null>(null);
  const { status: sync } = useSync();
  let asked = 0;
  let timer = 0;

  const key = () => (ship.value && sync.value?.linked ? `${ship.value.className} ${ship.value.slug} ${sync.value.account?.username}` : null);
  watch(key, load, { immediate: true });
  onUnmounted(() => {
    asked++;
    clearTimeout(timer);
  });

  async function load() {
    const mine = ++asked;
    clearTimeout(timer);
    found.value = null;
    asking.value = false;
    problem.value = null;
    if (!ship.value || !key()) return;
    // Without the names the model is shown, so a failure is no news.
    const answer = await invoke<OwnShips>("own_ships", { ...ship.value }).catch(() => null);
    if (mine !== asked) return;
    if (!answer) {
      timer = window.setTimeout(load, RETRY);
      return;
    }
    found.value = answer;
    asking.value = several.value && !answer.current;
  }

  /** Worth a question: there is a name or serial to show. */
  const several = computed(() => (found.value?.ships.length ?? 0) > 1 && found.value!.ships.some((s) => s.name || s.serial));
  const own = computed(() => found.value?.ships.find((s) => s.id === found.value?.current) ?? null);

  async function pick(id: string) {
    const at = ship.value;
    if (!at || !found.value) return;
    asking.value = false;
    found.value = { ...found.value, current: id };
    try {
      await invoke("sync_choose_vehicle", { className: at.className, vehicleId: id });
    } catch (e) {
      problem.value = `The choice isn't saved: ${e}`;
    }
  }
  return { own, ships: computed(() => found.value?.ships ?? []), several, asking, problem, pick };
}

/** Told apart by what they have. */
export function labelOf(s: OwnShip, i: number): string {
  return [s.name, s.serial].filter(Boolean).join(" · ") || `Unnamed (${i + 1})`;
}
