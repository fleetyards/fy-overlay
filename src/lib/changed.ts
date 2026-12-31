// What has just changed on screen, so it can light up: see src/motion.css.
import { shallowRef, watch } from "vue";

/**
 * Follows values by their key. Gives back a mark for each key: 0 or 1 in turn each time its value
 * changes, so the light runs again, and nothing before it first has. Those that newly show, or
 * go empty, don't light up.
 */
export function useChanged(read: () => Iterable<readonly [string, unknown]>) {
  const times = shallowRef(new Map<string, number>());
  let before = new Map(read());
  watch(
    () => new Map(read()),
    (now) => {
      const changed = [...now].filter(([key, value]) => value && before.has(key) && before.get(key) !== value);
      before = now;
      if (changed.length) times.value = new Map([...times.value, ...changed.map(([key]) => [key, (times.value.get(key) ?? 0) + 1] as const)]);
    },
  );
  return (key: string) => {
    const n = times.value.get(key);
    return n === undefined ? undefined : n % 2;
  };
}
