<script lang="ts">
export interface Reading {
  label: string;
  value: number | null;
  text: string;
  unit: string;
  min: number;
  max: number;
  /** The range that is fine, if there is one. */
  good?: [number, number];
  /** Yes or no: a light instead of a scale. */
  lamp?: boolean;
  warn?: boolean;
}
</script>

<script setup lang="ts">
// What is around the player, in a strip of small gauges that needs no frame.
defineProps<{ readings: Reading[] }>();
const at = (r: Reading, v: number) => Math.min(100, Math.max(0, ((v - r.min) / (r.max - r.min)) * 100));
</script>

<template>
  <div class="strip">
    <div v-for="r in readings" :key="r.label" class="gauge" :class="{ 'gauge--warn': r.warn }">
      <span class="gauge__label">{{ r.label }}</span>
      <span class="gauge__value">{{ r.text }}<small v-if="r.unit">{{ r.unit }}</small></span>
      <span class="gauge__track" :class="{ 'gauge__track--lamp': r.lamp && r.value !== null }" aria-hidden="true">
        <template v-if="!r.lamp">
          <i v-if="r.good" class="gauge__good" :style="{ left: `${at(r, r.good[0])}%`, right: `${100 - at(r, r.good[1])}%` }" />
          <i v-if="r.value !== null" class="gauge__at" :style="{ left: `${at(r, r.value)}%` }" />
        </template>
      </span>
    </div>
  </div>
</template>

<style scoped>
.strip { display: grid; flex: 1; grid-auto-columns: minmax(0, 1fr); grid-auto-flow: column; align-content: center; gap: 14px; min-height: 64px; padding-inline: 2px; }
.gauge { --tone: var(--gauge); --ink: var(--color-strong); display: grid; gap: 4px; min-width: 0; }
.gauge--warn { --tone: var(--color-warning); --ink: var(--color-warning-text); }
.gauge__label { overflow: hidden; font-size: 12px; line-height: 1.3; text-overflow: ellipsis; white-space: nowrap; color: var(--color-text-dim); }
.gauge__value { font-size: 1.1875rem; font-weight: 700; line-height: 1.15; font-variant-numeric: tabular-nums; white-space: nowrap; color: var(--ink); }
.gauge__value small { margin-left: 2px; font-size: 11px; font-weight: 400; color: var(--color-text-dim); }
.gauge__track { position: relative; height: 4px; margin-top: 3px; background: var(--color-edge-faint); border-radius: 2px; }
.gauge__track--lamp { background: var(--tone); }
.gauge__good { position: absolute; inset-block: 0; background: color-mix(in srgb, var(--gauge) 55%, transparent); }
.gauge__at { position: absolute; top: -3px; width: 4px; height: 10px; margin-left: -2px; background: var(--ink); border-radius: 2px; }
</style>
