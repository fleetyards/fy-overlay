<script setup lang="ts">
import { computed, useId } from "vue";
import type { Glyph } from "../lib/glyphs";

// One of Fleetyards' own icons, sized and aligned like FaIcon.
const props = defineProps<{ glyph: Glyph }>();

const id = useId();
const width = computed(() => props.glyph.width ?? 512);
const scoped = (markup = "") => markup.replaceAll("{id}", id);
</script>

<template>
  <!-- The glyphs are constants in lib/glyphs.ts, never input. -->
  <svg class="duotone-glyph" :viewBox="`0 0 ${width} 512`" :style="{ width: `${width / 512}em` }" aria-hidden="true" focusable="false">
    <defs v-html="scoped(glyph.defs)" />
    <g fill="currentColor" opacity="0.4" v-html="scoped(glyph.secondary)" />
    <g fill="currentColor" v-html="scoped(glyph.primary)" />
  </svg>
</template>

<style>
.duotone-glyph {
  flex: none;
  height: 1em;
  vertical-align: -0.125em;
  overflow: visible;
}
</style>
