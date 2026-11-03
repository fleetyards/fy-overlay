<script setup lang="ts">
import { computed } from "vue";
import type { IconDefinition } from "@fortawesome/fontawesome-common-types";

// Font Awesome Free icons as inline SVG. fleetyards.net uses Font Awesome Pro,
// whose files can't ship in this (to be open-sourced) repo.
const props = defineProps<{ icon: IconDefinition }>();

const view = computed(() => `0 0 ${props.icon.icon[0]} ${props.icon.icon[1]}`);
const path = computed(() => {
  const p = props.icon.icon[4];
  return Array.isArray(p) ? p.join(" ") : p;
});
</script>

<template>
  <svg class="fa-icon" :viewBox="view" aria-hidden="true" focusable="false">
    <path fill="currentColor" :d="path" />
  </svg>
</template>

<style>
.fa-icon {
  width: 1em;
  height: 1em;
  vertical-align: -0.125em;
  overflow: visible;
}
</style>
