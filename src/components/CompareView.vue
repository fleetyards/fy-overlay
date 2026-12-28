<script setup lang="ts">
import { computed, ref } from "vue";
import { compareGroup, describe, type Item } from "../lib/data";
import { pairedHeadlines } from "../lib/headlines";
import { flatten, format, verdict, type Value } from "../lib/stats";

const props = defineProps<{ a: Item; b: Item }>();
const showAll = ref(false);
const onlyDiff = ref(true);

const heads = computed(() => pairedHeadlines(props.a, props.b));
const sameType = computed(() => compareGroup(props.a) === compareGroup(props.b));

const rows = computed(() => {
  const ra = new Map(flatten(props.a).map((r) => [r.path, r]));
  const rb = new Map(flatten(props.b).map((r) => [r.path, r]));
  const paths = [...new Set([...ra.keys(), ...rb.keys()])];
  return paths
    .map((p) => ({ path: p, label: (ra.get(p) ?? rb.get(p))!.label, a: ra.get(p)?.value, b: rb.get(p)?.value }))
    .filter((r) => !onlyDiff.value || r.a !== r.b);
});

// Compare/Table marks the better value gold ("best") and the other grey ("worst").
function cell(path: string, self: Value | undefined, other: Value | undefined) {
  const v = verdict(path, self, other);
  return v === "better" ? "best" : v === "worse" ? "worst" : "";
}

function delta(a: Value | undefined, b: Value | undefined): string {
  if (typeof a !== "number" || typeof b !== "number" || a === b || a === 0) return "";
  const pct = ((b - a) / Math.abs(a)) * 100;
  return `${pct > 0 ? "+" : ""}${pct.toFixed(Math.abs(pct) < 10 ? 1 : 0)}%`;
}

function deltaClass(path: string, a: Value | undefined, b: Value | undefined) {
  const v = verdict(path, b, a);
  return v === "better" ? "delta--better" : v === "worse" ? "delta--worse" : "";
}
</script>

<template>
  <article>
    <p v-if="!sameType" class="compare-note">Different item types: only the stats they share line up.</p>
    <div class="compare-table">
      <table>
        <thead>
          <tr>
            <th class="rail"></th>
            <th v-for="it in [a, b]" :key="it.kind + it.slug">
              <img v-if="it.image" :src="it.image" alt="" referrerpolicy="no-referrer" />
              <div class="compare-table__name">{{ it.name }}</div>
              <div class="compare-table__mfr">{{ describe(it) }}<span v-if="it.manufacturer?.name"> · {{ it.manufacturer.name }}</span></div>
            </th>
            <th class="delta label">B vs A</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="h in heads" :key="h.key">
            <th class="rail">{{ h.label }}</th>
            <td :class="cell(h.key, h.a, h.b)">
              <span class="cmp-value">{{ h.aText ?? format(h.a) }}<span v-if="h.unit && h.a !== undefined && !h.aText" class="unit">{{ h.unit }}</span></span>
            </td>
            <td :class="cell(h.key, h.b, h.a)">
              <span class="cmp-value">{{ h.bText ?? format(h.b) }}<span v-if="h.unit && h.b !== undefined && !h.bText" class="unit">{{ h.unit }}</span></span>
            </td>
            <td class="delta" :class="deltaClass(h.key, h.a, h.b)">{{ delta(h.a, h.b) }}</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="compare-band">
      <span class="dot" />All stats
      <span class="compare-band__rule" />
      <label v-if="showAll" class="check"><input v-model="onlyDiff" type="checkbox" /> only differences</label>
      <button class="toggle" @click="showAll = !showAll">{{ showAll ? "Hide" : "Show" }}</button>
    </div>
    <div v-if="showAll" class="compare-table">
      <table>
        <tbody>
          <tr v-for="r in rows" :key="r.path">
            <th class="rail">{{ r.label }}</th>
            <td :class="cell(r.path, r.a, r.b)"><span class="cmp-value">{{ format(r.a) }}</span></td>
            <td :class="cell(r.path, r.b, r.a)"><span class="cmp-value">{{ format(r.b) }}</span></td>
            <td class="delta" :class="deltaClass(r.path, r.a, r.b)">{{ delta(r.a, r.b) }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </article>
</template>
