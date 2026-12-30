<script setup lang="ts">
import { computed, ref, watch } from "vue";
import DuotoneGlyph from "./DuotoneGlyph.vue";
import { describe, type Item } from "../lib/data";
import { ARMOR_GLYPH, COMPUTERS_GLYPH, SHIP_GLYPH } from "../lib/glyphs";

// One result row, as fleetyards.net's search popover shows it
// (frontend/components/Home/Search/ResultLabel): the angled render as a
// cut-out, else a small kind icon, then the name with the match marked.
const props = defineProps<{ item: Item; query?: string }>();

const failed = ref(false);
watch(() => props.item, () => (failed.value = false));

const image = computed(() => (failed.value ? undefined : props.item.thumb ?? props.item.image));
const glyph = computed(() =>
  props.item.kind === "model" ? SHIP_GLYPH : props.item.kind === "component" ? COMPUTERS_GLYPH : ARMOR_GLYPH,
);

const nameParts = computed(() => {
  const name = props.item.name;
  const q = props.query?.trim();
  const at = q ? name.toLowerCase().indexOf(q.toLowerCase()) : -1;
  if (!q || at < 0) return [{ text: name, match: false }];
  return [
    { text: name.slice(0, at), match: false },
    { text: name.slice(at, at + q.length), match: true },
    { text: name.slice(at + q.length), match: false },
  ].filter((p) => p.text);
});

const detail = computed(() => {
  const mfr = props.item.manufacturer?.name;
  const d = describe(props.item);
  return mfr ? `${d} · ${mfr}` : d;
});
</script>

<template>
  <span class="result-label">
    <span v-if="image" class="result-label__thumb" aria-hidden="true">
      <img :src="image" alt="" loading="lazy" referrerpolicy="no-referrer" @error="failed = true" />
    </span>
    <span v-else class="result-label__icon" aria-hidden="true"><DuotoneGlyph :glyph="glyph" /></span>
    <span class="result-label__text">
      <span class="result-label__name">
        <template v-for="(part, i) in nameParts" :key="i">
          <mark v-if="part.match" class="result-label__match">{{ part.text }}</mark>
          <template v-else>{{ part.text }}</template>
        </template>
      </span>
      <span class="result-label__detail">{{ detail }}</span>
    </span>
  </span>
</template>
