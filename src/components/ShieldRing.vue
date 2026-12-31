<script setup lang="ts">
// The shields as a ring around the hologram, one arc for each part of them the
// game sends. It doesn't say which side a part is on, so neither does this.
import { computed } from "vue";
import { shieldLevel } from "../lib/ship";
import { fraction } from "../lib/telemetry";

const props = defineProps<{ faces: number[]; off?: boolean }>();

const R = 92;
const GAP_DEG = 12;
const at = (deg: number, r = R) => {
  const a = ((deg - 90) * Math.PI) / 180;
  return `${(100 + r * Math.cos(a)).toFixed(2)} ${(100 + r * Math.sin(a)).toFixed(2)}`;
};
// A whole circle has no start and end apart from each other.
const arc = (from: number, to: number) => (to - from < 0.5 ? "" : `M${at(from)}A${R} ${R} 0 ${to - from > 180 ? 1 : 0} 1 ${at(Math.min(to, from + 359.9))}`);

const arcs = computed(() => {
  const n = props.faces.length;
  const span = 360 / n - (n > 1 ? GAP_DEG : 0);
  return props.faces.map((f, i) => {
    const value = props.off ? 0 : (fraction(f) ?? 0);
    const from = (i * 360) / n - (n > 1 ? span / 2 : 0);
    const [x, y] = at((i * 360) / n, R - 13).split(" ");
    return { track: arc(from, from + span), fill: arc(from, from + span * value), level: props.off ? "" : shieldLevel(value), x, y, percent: Math.round(value * 100) };
  });
});
</script>

<template>
  <svg class="shield-ring" viewBox="0 0 200 200" role="img" :aria-label="off ? 'Shields: off' : `Shields: ${arcs.map((a) => `${a.percent} %`).join(', ')}`">
    <g v-for="(a, i) in arcs" :key="i" :class="a.level && `shield-ring--${a.level}`">
      <path class="track" :d="a.track" />
      <path v-if="a.fill" class="fill" :d="a.fill" />
      <text v-if="arcs.length > 1 && !off" :x="a.x" :y="a.y">{{ a.percent }}</text>
    </g>
  </svg>
</template>

<style scoped>
.shield-ring { --tone: var(--gauge); --ink: var(--color-lifted); position: absolute; inset: 8px; width: calc(100% - 16px); height: calc(100% - 16px); pointer-events: none; }
.shield-ring--warn { --tone: var(--color-warning); --ink: var(--color-warning-text); }
.shield-ring--bad { --tone: var(--color-danger); --ink: var(--color-danger-text); }
path { fill: none; stroke-width: 5; }
.track { stroke: var(--color-edge-soft); }
.fill { stroke: var(--tone); }
/* The empty part too, or one that is gone would have no colour. */
.shield-ring--warn .track, .shield-ring--bad .track { stroke: color-mix(in srgb, var(--tone) 45%, transparent); }
.shield-ring--warn, .shield-ring--bad { filter: drop-shadow(0 0 3px var(--tone)); }
text { font-size: 9px; font-weight: 700; font-variant-numeric: tabular-nums; text-anchor: middle; dominant-baseline: central; fill: var(--ink); }
@container slot (max-height: 330px) { text { display: none; } }
</style>
