<script setup lang="ts">
// A labelled meter, like the web app's cargo and defense cards draw them.
import type { Level } from "../lib/ship";

/** `value` is 0–1; `text` stands in for the percentage. A small bar is for a figure that matters less. */
defineProps<{ label: string; value: number | null; text?: string | null; level?: Level; small?: boolean }>();
</script>

<template>
  <div class="bar" :class="[level && `bar--${level}`, { 'bar--small': small }]">
    <div class="bar__head">
      <span class="row__label">{{ label }}</span>
      <span class="row__value">{{ text ?? (value === null ? "–" : `${Math.round(value * 100)} %`) }}</span>
    </div>
    <div v-if="value !== null" class="bar__track"><div class="bar__fill" :style="{ width: `${value * 100}%` }" /></div>
  </div>
</template>

<style scoped>
.bar { --tone: var(--gauge); display: flex; flex-direction: column; gap: 5px; min-width: 0; }
.bar--warn { --tone: var(--color-warning); }
.bar--bad { --tone: var(--color-danger); }
.bar__head { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; }
.bar__track { height: 6px; overflow: hidden; background: var(--color-edge-faint); border-radius: var(--bar-r); mask: var(--bar-mask); }
.bar--small { gap: 4px; }
.bar--small .row__label { font-size: 10px; }
.bar--small .row__value { font-size: 12px; }
.bar--small .bar__track { height: 3px; border-radius: 2px; }
.bar__fill {
  height: 100%;
  background: linear-gradient(90deg, color-mix(in srgb, var(--tone) 55%, transparent), var(--tone));
  border-radius: var(--bar-r);
  mask: var(--fill-mask);
  transition: width 0.15s linear;
}
</style>
