// What the HUD's windows (src-tauri/src/vitals.rs) have in common: locked,
// clicks go to the game; unlocked, each can be dragged and pulled at its corners,
// or moved and sized from the keyboard, as there is no cursor in game.
import { onMounted, onUnmounted, ref, type Ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

// Mirrors vitals::Size; width and height in CSS pixels before the scale.
export interface HudSize { scale: number; width: number; height: number }

export const STEP = 0.05;
/** Ctrl and an arrow key give the squad list this much more or less room. */
const ROOM = 20;
const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

/** `root` is as tall as the window should be. The notifications can only be moved: they are sized with the vitals. */
export function useHudWindow(root: Readonly<Ref<HTMLElement | null | undefined>>, part: "vitals" | "squad" | "toasts") {
  const squad = part === "squad";
  const sized = part !== "toasts";
  const locked = ref(true);
  const fromTop = ref(false);
  const focused = ref(false);
  const size = ref<HudSize>({ scale: 1, width: 280, height: 230 });
  const now = ref(Date.now());
  const unlisten: UnlistenFn[] = [];
  let timer = 0;

  const setScale = async (scale: number) => (size.value = await invoke<HudSize>("vitals_set_scale", { squad, scale }));
  const resizeBy = (by: number) => setScale(size.value.scale + by);
  const lock = () => invoke("vitals_lock");
  /** The notifications back to the top centre. */
  const reset = () => invoke("toasts_reset");

  /** Pulled at a corner, the window follows the cursor; the opposite corner stays put. */
  function pull(e: PointerEvent, left: boolean, top: boolean) {
    if (e.button !== 0) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    // One step at a time: each takes the cursor from where it is by then.
    let steps: Promise<unknown> = invoke("vitals_pull_start", { left, top });
    let queued = false;
    const follow = (m: PointerEvent) => {
      // Locked by the hotkey meanwhile, the corner is gone and so is its release.
      if (!m.buttons) return stop();
      if (queued) return;
      queued = true;
      steps = steps.then(async () => {
        queued = false;
        size.value = await invoke<HudSize>("vitals_pull");
      });
    };
    const stop = () => {
      window.removeEventListener("pointermove", follow);
      window.removeEventListener("pointerup", stop);
      window.removeEventListener("pointercancel", stop);
      steps.then(() => invoke("vitals_pull_end"));
    };
    window.addEventListener("pointermove", follow);
    window.addEventListener("pointerup", stop);
    window.addEventListener("pointercancel", stop);
  }

  function drag(e: MouseEvent) {
    if (!locked.value && e.button === 0 && !(e.target as HTMLElement).closest("button, .hud__corner")) getCurrentWindow().startDragging();
  }

  function onKey(e: KeyboardEvent) {
    if (locked.value || e.altKey || e.metaKey) return;
    const arrow = ARROWS[e.key];
    if (e.ctrlKey) {
      if (!squad || !arrow) return;
      // Up is taller, whichever way the list grows.
      invoke("vitals_widen", { dx: arrow[0] * ROOM, dy: -arrow[1] * ROOM });
    } else if (arrow) {
      const step = e.shiftKey ? 50 : 10;
      invoke("vitals_nudge", { dx: arrow[0] * step, dy: arrow[1] * step });
    } else if (e.key === "Tab") invoke("vitals_other");
    else if (e.key === "Enter" || e.key === "Escape") lock();
    else if (e.key === "0" || e.code === "Numpad0") sized ? setScale(1) : reset();
    else if (!sized) return;
    else if (e.key === "+" || e.key === "=" || e.code === "NumpadAdd") resizeBy(STEP);
    else if (e.key === "-" || e.code === "NumpadSubtract") resizeBy(-STEP);
    else return;
    e.preventDefault();
  }
  function onWheel(e: WheelEvent) {
    if (!sized || locked.value || !e.deltaY) return;
    e.preventDefault();
    resizeBy(e.deltaY < 0 ? STEP : -STEP);
  }
  const onFocus = () => (focused.value = document.hasFocus());

  // The window is as tall as this page's content. It grows upwards, or downwards
  // in the upper half of the screen; what comes and goes is on the growing side.
  const resize = new ResizeObserver(() => {
    if (root.value) invoke("vitals_fit", { height: root.value.offsetHeight });
  });

  onMounted(async () => {
    document.documentElement.classList.add("hud");
    // Only what is meant for this window: a plain listen() also hears the other one's.
    const own = getCurrentWindow();
    unlisten.push(
      await own.listen<boolean>("vitals-locked", async (e) => {
        locked.value = e.payload;
        // It may have been moved to where there is more or less room.
        size.value = await invoke<HudSize>("vitals_size");
      }),
    );
    unlisten.push(await own.listen<boolean>("vitals-from-top", (e) => (fromTop.value = e.payload)));
    unlisten.push(await own.listen<HudSize>("vitals-size", (e) => (size.value = e.payload)));
    window.addEventListener("keydown", onKey);
    window.addEventListener("wheel", onWheel, { passive: false });
    window.addEventListener("focus", onFocus);
    window.addEventListener("blur", onFocus);
    onFocus();
    size.value = await invoke<HudSize>("vitals_size");
    locked.value = await invoke<boolean>("vitals_locked");
    fromTop.value = await invoke<boolean>("vitals_from_top");
    if (root.value) resize.observe(root.value);
    timer = window.setInterval(() => (now.value = Date.now()), 1000);
  });
  onUnmounted(() => {
    unlisten.forEach((u) => u());
    window.removeEventListener("keydown", onKey);
    window.removeEventListener("wheel", onWheel);
    window.removeEventListener("focus", onFocus);
    window.removeEventListener("blur", onFocus);
    clearInterval(timer);
    resize.disconnect();
  });

  return { locked, fromTop, focused, size, now, setScale, resizeBy, lock, reset, pull, drag };
}
