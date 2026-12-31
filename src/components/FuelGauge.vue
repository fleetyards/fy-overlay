<script setup lang="ts">
// A tank as a column of ten blocks, as in a cockpit. In a low panel it is a bar.
import { computed } from "vue";
import DashBar from "./DashBar.vue";
import type { Level } from "../lib/ship";

const props = defineProps<{ label: string; value: number | null; text?: string | null; level?: Level }>();
/** The top block is only as full as the rest of the tank. */
const blocks = computed(() => Array.from({ length: 10 }, (_, i) => Math.min(1, Math.max(0, (props.value ?? 0) * 10 - (9 - i)))));
</script>

<template>
  <div class="tank" :class="level && `tank--${level}`">
    <span class="tank__value">{{ text ?? (value === null ? "–" : `${Math.round(value * 100)} %`) }}</span>
    <div v-if="value !== null" class="tank__blocks" aria-hidden="true">
      <span v-for="(b, i) in blocks" :key="i" class="tank__block"><i :style="{ height: `${b * 100}%` }" /></span>
    </div>
    <span class="tank__label">{{ label }}</span>
  </div>
  <DashBar class="tank-bar" v-bind="props" />
</template>

<style scoped>
.tank { --tone: var(--gauge); --ink: var(--color-lifted); display: flex; flex: 1 1 0; flex-direction: column; align-items: center; gap: 6px; min-width: 0; min-height: 120px; }
.tank--warn { --tone: var(--color-warning); --ink: var(--color-warning-text); }
.tank--bad { --tone: var(--color-danger); --ink: var(--color-danger-text); }
.tank__value { font-size: 1.125rem; font-weight: 700; line-height: 1.2; font-variant-numeric: tabular-nums; color: var(--ink); }
.tank__blocks { display: flex; flex: 1; flex-direction: column; gap: 3px; width: 44px; min-height: 0; max-height: 260px; }
.tank__block { display: flex; flex: 1; align-items: flex-end; min-height: 0; overflow: hidden; background: var(--color-edge-faint); border-radius: 2px; }
.tank__block i { width: 100%; background: var(--tone); }
.tank__label { max-width: 100%; overflow: hidden; font-size: 0.8125rem; text-overflow: ellipsis; white-space: nowrap; color: var(--color-text); }
.tank-bar { display: none; }
@container slot (max-height: 200px) {
  .tank { display: none; }
  .tank-bar { display: flex; }
}
</style>
