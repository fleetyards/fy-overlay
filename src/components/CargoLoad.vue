<script setup lang="ts">
// How full the ship is, in the colours its crates have in the grid.
import { computed } from "vue";
import type { Lot } from "../lib/cargo";
import { coloursOf } from "../lib/grid/load";

const props = defineProps<{ stock: Lot[]; used: number; room: number }>();

const scu = (n: number) => n.toLocaleString("en", { maximumFractionDigits: 2 });
const parts = computed(() => {
  const colour = coloursOf(props.stock);
  const all = new Map<string, number>();
  for (const l of props.stock) if (l.volumeScu) all.set(colour(l.name), (all.get(colour(l.name)) ?? 0) + l.volumeScu);
  const full = Math.max(props.room, [...all.values()].reduce((a, b) => a + b, 0)) || 1;
  return [...all].sort(([, a], [, b]) => b - a).map(([colour, n]) => ({ colour, width: `${(n / full) * 100}%` }));
});
</script>

<template>
  <div class="load">
    <div class="load__head"><h2 class="label">Loaded</h2><span class="sub"><span class="num num--gold">{{ scu(used) }}</span> of {{ scu(room) }} SCU</span></div>
    <div class="load__bar" role="img" :aria-label="`${scu(used)} of ${scu(room)} SCU loaded`"><span v-for="(p, i) in parts" :key="i" :style="{ width: p.width, background: p.colour }" /></div>
    <p class="sub"><slot /></p>
  </div>
</template>

<style scoped>
.load { display: grid; flex: none; gap: 8px; }
.load__head { display: flex; align-items: baseline; justify-content: space-between; }
h2, p { margin: 0; }
.num { font-size: 1.0625rem; }
.load__bar { display: flex; gap: 2px; height: 14px; overflow: hidden; background: var(--color-well); border: 1px solid var(--color-edge-faint); border-radius: 4px; }
.load__bar span { flex: none; min-width: 2px; transition: width 250ms ease; }
@media (prefers-reduced-motion: reduce) { .load__bar span { transition: none; } }
p { font-size: 0.75rem; }
html.edge p, html.edge .load__head { font-size: 0.875rem; }
</style>
