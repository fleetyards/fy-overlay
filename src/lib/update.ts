// Mirrors update::Status in src-tauri/src/update.rs.
import { onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface UpdateStatus {
  state: "off" | "idle" | "checking" | "downloading" | "ready" | "installing";
  version: string | null;
  error: string | null;
  checked: string | null;
}

export function useUpdate() {
  const update = ref<UpdateStatus | null>(null);
  let unlisten: UnlistenFn | null = null;
  onMounted(async () => {
    unlisten = await listen<UpdateStatus>("update-status", (e) => (update.value = e.payload));
    update.value = await invoke<UpdateStatus>("update_status");
  });
  onUnmounted(() => unlisten?.());
  return update;
}
