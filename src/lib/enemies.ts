// The kill-on-sight list, as src-tauri/src/enemies.rs keeps it.
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Enemy {
  name: string;
  note: string;
  addedAt: string;
}

// Mirrors Status in src-tauri/src/enemies.rs.
export interface EnemyStatus {
  enemies: Enemy[];
  state: "local" | "off" | "no-scope" | "unavailable" | "synced" | "error";
  problem: string | null;
  waiting: number;
}

export const isPlayerName = (text: string) => /^[A-Za-z0-9_-]{3,60}$/.test(text.trim());
export const sameName = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

export function useEnemies() {
  const status = ref<EnemyStatus | null>(null);
  const enemies = computed(() => status.value?.enemies ?? []);
  const error = ref<string | null>(null);
  let unlisten: UnlistenFn | null = null;

  async function call(cmd: string, args?: Record<string, unknown>) {
    error.value = null;
    try {
      status.value = await invoke<EnemyStatus>(cmd, args);
      return true;
    } catch (e) {
      error.value = String(e);
      return false;
    }
  }

  onMounted(async () => {
    unlisten = await listen<EnemyStatus>("enemies", (e) => (status.value = e.payload));
    await call("enemies_list");
  });
  onUnmounted(() => unlisten?.());

  return {
    status,
    enemies,
    error,
    add: (name: string, note = "") => call("enemies_add", { name, note }),
    setNote: (name: string, note: string) => call("enemies_set_note", { name, note }),
    remove: (name: string) => call("enemies_remove", { name }),
  };
}
