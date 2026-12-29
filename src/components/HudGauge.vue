<script setup lang="ts">
// One value of the vitals HUD: name, number and bar. The main one is the biggest
// thing on the HUD, a minor one a slim line. Without a rank, two of them mirror
// each other around the HUD's centreline, and their bars grow outwards from it.
import { computed } from "vue";
import type { Level } from "../lib/ship";

const props = defineProps<{ label: string; value: number | null; level: Level; side?: "left" | "right"; rank?: "main" | "minor" }>();
const percent = computed(() => (props.value === null ? null : Math.round(props.value * 100)));
</script>

<template>
  <div class="gauge" :class="[side && `gauge--${side}`, rank && `gauge--${rank}`, level && `is-${level}`]">
    <span class="gauge__label caps">{{ label }}</span>
    <span class="gauge__value">{{ percent ?? "–" }}</span>
    <span class="gauge__bar"><span class="gauge__fill" :style="{ width: `${percent ?? 0}%` }" /></span>
  </div>
</template>

<style scoped>
.gauge {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  row-gap: 5px;
  min-width: 0;
}
.gauge--left { flex-direction: row-reverse; }
.gauge__label { color: var(--hud-dim); }
.is-warn .gauge__label,
.is-bad .gauge__label { color: inherit; }
.gauge__value { font-family: var(--display); font-size: 17px; }
.gauge__bar { display: flex; flex: 0 0 100%; height: 6px; overflow: hidden; background: var(--hud-off); border-radius: var(--hud-bar-r); mask: var(--bar-mask); }
.gauge--left .gauge__bar { justify-content: flex-end; }
.gauge__fill { background: var(--hud-bar); mask: var(--fill-mask); transition: width 0.25s linear; }
.is-warn .gauge__fill,
.is-bad .gauge__fill { background: currentColor; }

.gauge--main { row-gap: 7px; }
.gauge--main .gauge__label { font-size: 13px; color: inherit; }
.gauge--main .gauge__value { font-size: 36px; }
.gauge--main .gauge__bar { height: 14px; }

/* On one line: the bar between name and number. */
.gauge--minor { flex-wrap: nowrap; gap: 8px; align-items: center; }
.gauge--minor .gauge__label { flex: none; }
.gauge--minor .gauge__value { flex: none; order: 1; width: 30px; font-size: 12px; text-align: right; }
.gauge--minor .gauge__bar { flex: 1; height: 4px; }
</style>
