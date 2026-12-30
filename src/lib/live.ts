// The live pages (src-tauri/src/popout.rs): in the main window, or for the
// dashboard and the map in a window of their own.
import { onMounted, onUnmounted, shallowRef, type ShallowRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type LivePage = "dashboard" | "map" | "telemetry";

/** Listens while the component is there, also if it goes before the listening began. */
export function useEvent<T>(event: string, take: (payload: T) => void) {
  let gone = false;
  let unlisten: UnlistenFn | null = null;
  onMounted(async () => {
    const stop = await listen<T>(event, (e) => take(e.payload));
    if (gone) stop();
    else unlisten = stop;
  });
  onUnmounted(() => {
    gone = true;
    unlisten?.();
  });
}

/** A page's data. It is only sent while a window shows the page: from the first `snapshot` until the page goes. */
export function useLive<T>(page: LivePage, event: string, snapshot: string): ShallowRef<T | null> {
  const value = shallowRef<T | null>(null);
  useEvent<T>(event, (v) => (value.value = v));
  onMounted(async () => (value.value = await invoke<T>(snapshot)));
  onUnmounted(() => invoke("page_left", { page }));
  return value;
}

export const popOut = (page: LivePage, focused = true) => invoke("popout_open", { page, focused });
export const popIn = (page: LivePage) => invoke("popout_close", { page });
