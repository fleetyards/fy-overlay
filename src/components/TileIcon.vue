<script lang="ts">
/** Drawn for the overlay, on a grid of 24. */
const ICONS = {
  Gear: "M12 3v10M8 13h8M8 13v3M16 13v3M5.5 18.5a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M13.5 18.5a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0",
  Doors: "M5 21V3h9v18M3 21h18M14 6h4v15M11 12v1",
  Lights: "M9 6a6 6 0 0 0 0 12h2V6zM15 8h6M15 12h6M15 16h6",
  VTOL: "M12 3v12M8 7l4-4 4 4M5 15h14M7 19h2M11 19h2M15 19h2",
  Coupled: "M10 14a4 4 0 0 1 0-6l2-2a4 4 0 0 1 6 6l-1 1M14 10a4 4 0 0 1 0 6l-2 2a4 4 0 0 1-6-6l1-1",
  "G-safe": "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6zM9 12l2 2 4-4",
  Cruise: "M4 17a9 9 0 1 1 16 0M12 13l4-5M10.5 13a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0",
  Limiter: "M4 6v12M20 6v12M7 12h10M14 9l3 3-3 3",
} as const;
export type TileName = keyof typeof ICONS;
</script>

<script setup lang="ts">
defineProps<{ name: TileName }>();
</script>

<template>
  <svg class="tile-icon" viewBox="0 0 24 24" aria-hidden="true"><path :d="ICONS[name]" /></svg>
</template>

<style scoped>
.tile-icon { flex: none; width: 24px; height: 24px; }
path { fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
</style>
