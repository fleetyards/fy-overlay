<script setup lang="ts">
// Warning lights as in a cockpit: each keeps its place whether it is lit or
// not, so a look at the place is enough.
export interface Light {
  label: string;
  /** off: doesn't apply or has no power. on: lit, but nothing to worry about. */
  tone: "off" | "ok" | "on" | "warn" | "bad";
  flash?: boolean;
}
defineProps<{ lights: Light[] }>();
const WORDS = { off: "off", ok: "normal", on: "on", warn: "caution", bad: "warning" };
</script>

<template>
  <ul class="lights" aria-label="Warning lights">
    <li v-for="l in lights" :key="l.label" class="light" :class="[`light--${l.tone}`, { 'light--flash': l.flash }]" :aria-label="`${l.label}: ${WORDS[l.tone]}`">{{ l.label }}</li>
  </ul>
</template>

<style scoped>
.lights { display: grid; grid-template-columns: repeat(auto-fit, minmax(74px, 1fr)); gap: 6px; min-width: 0; margin: 0; padding: 0; list-style: none; }
.light {
  display: grid;
  place-items: center;
  min-width: 0;
  height: 32px;
  padding: 0 4px;
  overflow: hidden;
  font-size: 0.75rem;
  font-weight: 600;
  white-space: nowrap;
  color: var(--color-lifted);
  background: var(--color-gray-black);
  border: 1px solid var(--color-edge);
  border-radius: 5px;
}
.light--off { font-weight: 400; color: var(--color-text-dim); border-color: var(--color-edge-soft); }
.light--on { background: color-mix(in srgb, var(--color-primary) 30%, var(--color-gray-black)); border-color: var(--color-primary); }
.light--warn { color: var(--color-warning-text); background: color-mix(in srgb, var(--color-warning) 26%, var(--color-gray-black)); border-color: var(--color-warning); }
.light--bad { color: #fff; background: color-mix(in srgb, var(--color-danger) 85%, #000); border-color: var(--color-danger); }
.light--flash { animation: flash 0.9s steps(2, jump-none) infinite; }
@keyframes flash { to { opacity: 0.45; } }
@media (prefers-reduced-motion: reduce) { .light--flash { animation: none; } }
</style>
