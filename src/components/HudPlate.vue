<script setup lang="ts">
// What the HUD's content stands on: the plate with its end-caps.
import type { Level } from "../lib/ship";

defineProps<{
  /** Colours the end-caps. */
  level?: Level;
  /** The squad list, whose padding always adds up to the same (SquadHud.vue). */
  list?: boolean;
}>();
</script>

<template>
  <div class="plate" :class="[level && `plate--${level}`, { 'plate--list': list }]"><slot /></div>
</template>

<style scoped>
.plate {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 16px 14px 15px;
  background: var(--pattern), var(--hud-plate);
  border: 1px solid var(--hud-edge);
  border-radius: var(--r);
  corner-shape: var(--corner);
  box-shadow: var(--glow);
}
/* No see-through windows on this desktop: no gap around the corners. */
.opaque[data-shape="standard"] .plate { border-radius: 0; }
.plate::before,
.plate::after {
  content: "";
  position: absolute;
  inset: -1px var(--cap-in) auto;
  height: var(--cap-h);
  color: var(--hud-cap);
  background: var(--cap-paint);
  border-radius: 0 0 var(--cap-r) var(--cap-r);
}
.plate::after { inset: auto var(--cap-in) -1px; border-radius: var(--cap-r) var(--cap-r) 0 0; }
.plate--warn::before,
.plate--warn::after { color: var(--hud-warn); }
.plate--bad::before,
.plate--bad::after { color: var(--hud-bad); }
</style>
