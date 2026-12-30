import type { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";

/**
 * Two fingers zoom a hologram, from where it stands now to `closest` times the
 * distance. The mouse wheel still scrolls the page.
 */
export function pinchZoom(controls: OrbitControls, el: HTMLElement, closest = 0.3) {
  controls.maxDistance = controls.getDistance();
  controls.minDistance = controls.maxDistance * closest;
  controls.enableZoom = false;
  // Before the controls get to see the same events.
  const touch = (e: PointerEvent) => (controls.enableZoom = e.pointerType === "touch");
  const wheel = () => (controls.enableZoom = false);
  el.addEventListener("pointerdown", touch, { capture: true });
  el.addEventListener("wheel", wheel, { capture: true, passive: true });
  return () => {
    el.removeEventListener("pointerdown", touch, { capture: true });
    el.removeEventListener("wheel", wheel, { capture: true });
  };
}
