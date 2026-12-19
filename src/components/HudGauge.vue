<script setup lang="ts">
// One value of the vitals HUD: name, number and bar. Two of them mirror each
// other around the HUD's centreline, and their bars grow outwards from it.
import { computed } from "vue";
import type { Level } from "../lib/ship";

const props = defineProps<{ label: string; value: number | null; level: Level; side: "left" | "right" }>();
const percent = computed(() => (props.value === null ? null : Math.round(props.value * 100)));
</script>

<template>
  <div class="gauge" :class="[`gauge--${side}`, level && `is-${level}`]">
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
.gauge__value { font-family: var(--hud-display); font-size: 21px; }
.gauge__bar { display: flex; flex: 0 0 100%; height: 8px; background: var(--hud-off); }
.gauge--left .gauge__bar { justify-content: flex-end; }
.gauge__fill { background: var(--hud-bar); transition: width 0.25s linear; }
.is-warn .gauge__fill,
.is-bad .gauge__fill { background: currentColor; }
</style>
