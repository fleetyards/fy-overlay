<script setup lang="ts">
// A reading on a scale: where it stands, and the range that is fine if there is one.
import { computed } from "vue";

const props = defineProps<{ label: string; value: number | null; text: string; unit: string; min: number; max: number; good?: [number, number]; warn?: boolean }>();
const at = (v: number) => Math.min(100, Math.max(0, ((v - props.min) / (props.max - props.min)) * 100));
const band = computed(() => props.good && { left: `${at(props.good[0])}%`, right: `${100 - at(props.good[1])}%` });
</script>

<template>
  <div class="scale" :class="{ 'scale--warn': warn }">
    <div class="scale__head">
      <span class="row__label">{{ label }}</span>
      <span class="scale__value">{{ text }}<small v-if="unit">{{ unit }}</small></span>
    </div>
    <div class="scale__track">
      <div v-if="band" class="scale__good" :style="band" />
      <div v-if="value !== null" class="scale__at" :style="{ left: `${at(value)}%` }" />
    </div>
    <div class="scale__ends slot-more"><span>{{ min }}</span><span>{{ max }}</span></div>
  </div>
</template>

<style scoped>
.scale { display: grid; gap: 5px; min-width: 0; }
.scale__head { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; }
.scale__value { font-size: 1.125rem; font-weight: 700; line-height: 1.2; font-variant-numeric: tabular-nums; white-space: nowrap; color: var(--color-lifted); }
.scale__value small { margin-left: 4px; font-size: 12px; font-weight: 400; color: var(--color-text-dim); }
.scale--warn .scale__value { color: var(--color-warning-text); }
.scale__track { position: relative; height: 8px; background: var(--color-edge-faint); border-radius: var(--bar-r); }
.scale__good { position: absolute; inset-block: 0; background: color-mix(in srgb, var(--gauge) 55%, transparent); }
.scale__at { position: absolute; top: -4px; width: 4px; height: 16px; margin-left: -2px; background: var(--color-strong); border-radius: 2px; }
.scale--warn .scale__at { background: var(--color-warning); }
.scale__ends { display: flex; justify-content: space-between; font-size: 11px; font-variant-numeric: tabular-nums; color: var(--color-text-dim); }
</style>
