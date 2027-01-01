// A double-click zooms into the map. Its scene, the web app's own, knows only
// clicks: one flies to a thing, and one beside everything lets go of it.
import { onUnmounted, watch, type Ref } from "vue";

const QUICK_MS = 350;
const STILL_PX = 6;
/** A finger doesn't hit the same spot twice. */
const STILL_TOUCH_PX = 24;
/** What is left of the distance: about a third. */
const NEARER = 0.35;
/** Scene.vue's: how much a wheel moved by one pixel zooms. */
const ZOOM_PER_PIXEL = 0.0017;

interface Map {
  /** What is under the pointer. */
  under: () => string | null;
  focus: () => string | null;
  /** Around the middle of the view. */
  zoom: (factor: number) => void;
}

export function useDoubleClick(stage: Ref<HTMLElement | null>, { under, focus, zoom }: Map) {
  let first: { at: number; x: number; y: number; under: string | null; focus: string | null } | null = null;
  let second = false;
  let letGo = 0;
  const still = (e: PointerEvent) => (e.pointerType === "touch" ? STILL_TOUCH_PX : STILL_PX);
  const near = (e: PointerEvent) => !!first && performance.now() - first.at < QUICK_MS && Math.hypot(e.clientX - first.x, e.clientY - first.y) < still(e);

  function down(e: PointerEvent) {
    if (!e.isTrusted || e.button || !(e.target instanceof HTMLCanvasElement)) return;
    second = near(e);
    if (!second) first = { at: performance.now(), x: e.clientX, y: e.clientY, under: under(), focus: focus() };
  }

  function up(e: PointerEvent) {
    const canvas = e.target;
    if (!second || !first || !e.isTrusted || !(canvas instanceof HTMLCanvasElement)) return;
    second = false;
    if (Math.hypot(e.clientX - first.x, e.clientY - first.y) >= still(e)) return;
    // The view has moved since the first click: this one would pick something else. Ended far
    // away it is a drag to the scene, and the controls still hear that the button is up.
    e.stopImmediatePropagation();
    const { pointerId, pointerType, isPrimary, button, clientX, clientY } = e;
    canvas.dispatchEvent(new PointerEvent("pointerup", { pointerId, pointerType, isPrimary, button, bubbles: true, cancelable: true, clientX: clientX + 1e4, clientY }));
    clearTimeout(letGo);
    const was = first;
    first = null;
    // What the first click found anew is being flown to, which is zooming in.
    if (was.under && was.under !== was.focus) return;
    if (was.under) zoom(NEARER);
    else canvas.dispatchEvent(new WheelEvent("wheel", { deltaY: Math.log(NEARER) / ZOOM_PER_PIXEL, clientX, clientY, bubbles: true, cancelable: true }));
  }

  watch(
    stage,
    (now, before) => {
      before?.removeEventListener("pointerdown", down, true);
      before?.removeEventListener("pointerup", up, true);
      now?.addEventListener("pointerdown", down, true);
      now?.addEventListener("pointerup", up, true);
    },
    { flush: "post" },
  );
  onUnmounted(() => clearTimeout(letGo));

  return {
    /** Lets go of what was picked, unless the click was the first of two. */
    release(act: () => void) {
      clearTimeout(letGo);
      letGo = window.setTimeout(act, QUICK_MS);
    },
  };
}
