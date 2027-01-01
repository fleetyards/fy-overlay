// Pins that stand over places get in each other's way: those too close on the
// screen stand over one another, and of many markers only the first are shown.
import { useRafFn } from "@vueuse/core";
import type { Ref } from "vue";

const CLOSE_PX = 24;
/** So many markers of one stack are drawn. */
const CROWD = 3;

/** `order` has the ids of the pins, the most important first. */
export function usePinStack(stage: Ref<HTMLElement | null>, order: () => string[], fps: () => number) {
  useRafFn(
    () => {
      const found = [...(stage.value?.querySelectorAll<HTMLElement>(".pin--above") ?? [])];
      if (!found.length) return;
      const rank = new Map(order().map((id, i) => [id, i]));
      const at = (e: HTMLElement) => rank.get(e.dataset.pin ?? "") ?? Infinity;
      // All is measured before anything is moved. Where a pin stands is its parent's place.
      const pins = found
        .sort((a, b) => at(a) - at(b))
        .map((el) => {
          const box = el.parentElement!.getBoundingClientRect();
          return { el, x: box.x + box.width / 2, y: box.y + box.height / 2, marker: el.classList.contains("pin--marker") };
        });
      const stacks: { x: number; y: number; height: number; markers: number; last?: HTMLElement; hidden: number }[] = [];
      for (const { el, x, y, marker } of pins) {
        let stack = stacks.find((s) => Math.hypot(s.x - x, s.y - y) < CLOSE_PX);
        if (!stack) stacks.push((stack = { x, y, height: 0, markers: 0, hidden: 0 }));
        const show = !marker || stack.markers < CROWD;
        el.classList.toggle("pin--hidden", !show);
        delete el.dataset.more;
        if (!show) {
          stack.hidden++;
          continue;
        }
        el.style.setProperty("--up", String(++stack.height));
        if (marker) {
          stack.markers++;
          stack.last = el;
        }
      }
      for (const { last, hidden } of stacks) if (last && hidden) last.dataset.more = `+${hidden}`;
    },
    { fpsLimit: fps },
  );
}
