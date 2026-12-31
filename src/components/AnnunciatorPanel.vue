<script setup lang="ts">
// The annunciator panel as ships have it: two rows of five lamps with short
// labels. Each keeps its place, lit or not, so a glance at the place is enough.
import type { Lamp } from "../lib/annunciator";

defineProps<{ lamps: Lamp[] }>();
/** Lamps that blink do so together, however far apart they lit up. */
function inStep(e: AnimationEvent) {
  for (const a of (e.target as Element).getAnimations()) if (a.effect?.getTiming().iterations === Infinity) a.startTime = 0;
}
const WORDS = { off: "off", ok: "normal", on: "on", warn: "caution", bad: "warning" };
</script>

<template>
  <ul class="lamps" aria-label="Warning lights" @animationstart="inStep">
    <li v-for="l in lamps" :key="l.label" class="lamp" :class="[`lamp--${l.tone}`, { 'lamp--flash': l.flash }]" :title="l.title" :aria-label="`${l.title}: ${WORDS[l.tone]}`">{{ l.label }}</li>
  </ul>
</template>

<style scoped>
/* Laid out like the ones in the ship, in the colours of the look. */
.lamps { display: grid; flex: 1; grid-template-columns: repeat(5, minmax(0, 1fr)); grid-auto-rows: minmax(26px, 64px); align-content: center; gap: 8px; width: 100%; max-width: 440px; min-height: 0; margin: 0 auto; padding: 0; list-style: none; }
.lamp {
  display: grid;
  place-items: center;
  min-width: 0;
  overflow: hidden;
  font-size: clamp(0.6875rem, 4cqw, 1.0625rem);
  font-weight: 700;
  letter-spacing: 0.04em;
  white-space: nowrap;
  color: var(--color-primary-tint);
  background: color-mix(in srgb, var(--color-primary) 10%, var(--color-gray-black));
  border: 2px solid color-mix(in srgb, var(--color-primary) 50%, var(--color-gray-black));
  border-radius: 4px;
}
.lamp--off { color: var(--color-text-dim); background: var(--color-gray-black); border-color: var(--color-edge-soft); }
.lamp--on { color: var(--color-on-primary); background: var(--color-primary); border-color: var(--color-primary-tint); }
.lamp--warn { --face: var(--color-warning); --ink: #160b00; color: var(--ink); background: var(--face); border-color: var(--color-warning-text); box-shadow: 0 0 12px -2px var(--color-warning); }
.lamp--bad { --face: color-mix(in srgb, var(--color-danger) 88%, #000); --ink: #fff; color: var(--ink); background: var(--face); border-color: var(--color-danger-text); box-shadow: 0 0 12px -2px var(--color-danger); }
/* Lamps light up once and stay. Those that can't wait blink until it's over. */
.lamp--warn { --lit: var(--color-warning); }
.lamp--bad { --lit: var(--color-danger); }
.lamp--warn, .lamp--bad { animation: light-up 0.5s ease-out; }
.lamp--warn.lamp--flash, .lamp--bad.lamp--flash { animation: blink 0.9s ease-in-out infinite; }
@keyframes light-up {
  from { transform: scale(1.1); box-shadow: 0 0 26px 4px var(--lit); }
}
/* Lit for the longer part, and readable in the other. */
@keyframes blink {
  0%, 45%, 100% { transform: scale(1.03); color: var(--ink); background: var(--face); box-shadow: 0 0 20px 2px var(--lit); }
  65%, 85% { transform: none; color: var(--lit); background: color-mix(in srgb, var(--lit) 18%, var(--color-gray-black)); border-color: var(--lit); box-shadow: none; }
}
@media (prefers-reduced-motion: reduce) { .lamp { animation: none !important; } }
@container slot (max-height: 200px) { .lamps { gap: 6px; } }
</style>
