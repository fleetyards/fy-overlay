// The account, the game connection and the sync, as src-tauri/src/sync.rs sends them.
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

interface Candidate { id: string; name: string }
export interface SyncStatus {
  clientConfigured: boolean;
  linked: boolean;
  outdatedLogin: boolean;
  connecting: boolean;
  account: { username: string; rsiHandle: string | null; supporter: boolean } | null;
  settings: { enabled: boolean; wallet: boolean; contract: boolean; blueprints: boolean; enemies: boolean };
  telemetry: {
    state: string;
    detail: string | null;
    port: number | null;
    gameVersion: string | null;
    channel: string | null;
    ship: string | null;
    /** Its class name, such as "AEGS_Gladius". */
    shipClass: string | null;
    passphraseSource: "env" | "pasted" | "user.cfg" | "profile" | null;
  };
  player: string;
  queued: number;
  blocked: string | null;
  lastSync: { at: string; ok: boolean; message: string } | null;
  choices: { className: string; name: string; candidates: Candidate[] }[];
  suggestions: { className: string; name: string; model: { id: string; name: string; slug: string } }[];
  unmatched: string[];
  rejected: { name: string; startedAt: string }[];
  blueprintChoices: { name: string; options: { slug: string; name: string; owned: boolean }[] }[];
  blueprintSync: { at: string; ok: boolean; message: string } | null;
}

export function useSync() {
  const status = ref<SyncStatus | null>(null);
  const error = ref<string | null>(null);
  const busy = ref(false);
  let unlisten: UnlistenFn | null = null;

  async function call(cmd: string, args?: Record<string, unknown>) {
    busy.value = true;
    error.value = null;
    try {
      status.value = await invoke<SyncStatus>(cmd, args);
    } catch (e) {
      error.value = String(e);
    } finally {
      busy.value = false;
    }
  }

  const game = computed(() => {
    const t = status.value?.telemetry;
    if (!t) return { text: "", ok: false, problem: false };
    const build = [t.channel?.toUpperCase(), t.gameVersion].filter(Boolean).join(" ");
    const running = `Star Citizen is running${build ? ` (${build})` : ""}`;
    switch (t.state) {
      case "connected":
        return { ok: true, problem: false, text: `Reading telemetry${build ? ` · ${build}` : ""}${t.ship ? ` · flying ${t.ship}` : ""}` };
      case "starting":
        return { ok: false, problem: false, text: `${running} and still loading.` };
      case "not-enabled":
        return { ok: false, problem: true, text: `${running}, but telemetry is off.` };
      case "passphrase":
        return { ok: false, problem: true, text: `${running}, but ${t.detail ?? "the telemetry passphrase is missing"}.` };
      case "error":
        return { ok: false, problem: true, text: `Telemetry stopped: ${t.detail ?? "unknown error"}` };
      default:
        return { ok: false, problem: false, text: "Star Citizen is not running." };
    }
  });

  onMounted(async () => {
    unlisten = await listen<SyncStatus>("sync-status", (e) => (status.value = e.payload));
    status.value = await invoke<SyncStatus>("sync_status");
  });
  onUnmounted(() => unlisten?.());
  return { status, error, busy, call, game };
}
