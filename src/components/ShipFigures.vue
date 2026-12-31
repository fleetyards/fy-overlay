<script setup lang="ts">
// What the parts of a loadout add up to, and how far that is from another one. In tiles or as a list.
import { useChanged } from "../lib/changed";
import type { Total } from "../lib/figures";

const props = defineProps<{ totals: Total[]; list?: boolean; /** Those that change light up. */ tell?: boolean }>();
const changed = useChanged(() => (props.tell ? props.totals.map((t) => [t.key, t.text] as const) : []));
</script>

<template>
  <dl :class="list ? 'list' : 'tiles'">
    <div v-for="t in totals" :key="t.key">
      <dt>{{ t.label }}</dt>
      <dd><span class="num" :class="{ 'num--gold': t.change }" :data-lit="changed(t.key)">{{ t.text.split(" ")[0] }}<small v-if="t.text.includes(' ')">{{ t.text.split(" ").slice(1).join(" ") }}</small></span><span v-if="t.change" :class="t.change.better ? 'better' : 'worse'">{{ t.change.text }}</span></dd>
    </div>
  </dl>
</template>

<style scoped>
dl { margin: 0; }
dt { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--color-text-dim); }
dd { display: flex; align-items: baseline; gap: 8px; margin: 0; }
.tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(134px, 1fr)); overflow: hidden; background: var(--color-gray-black); border: 1px solid var(--color-edge-soft); border-radius: 8px; }
.tiles > div { display: grid; gap: 2px; min-width: 0; padding: 8px 10px 8px 12px; box-shadow: 1px 1px 0 var(--color-edge-soft); }
.tiles dt { font-size: 0.6875rem; letter-spacing: 0.06em; text-transform: uppercase; }
.tiles dd { flex-wrap: wrap; gap: 0 6px; }
.tiles .num { font-size: 1.0625rem; }
small { margin-left: 4px; font-size: 0.6875rem; font-weight: 500; }
@media (max-width: 900px) { .tiles { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
.list { display: flex; flex-direction: column; }
.list > div { display: flex; flex: 1 1 32px; align-items: center; justify-content: space-between; gap: 8px; min-height: 30px; max-height: 64px; border-top: 1px solid var(--color-edge-faint); }
.list dt { font-size: 0.8125rem; }
.list .num { font-size: 0.875rem; }
html.edge .list dt { font-size: 0.9375rem; }
html.edge .list .num { font-size: 1.125rem; }
</style>
