<script lang="ts">
/** Drawn for the overlay, on a grid of 24. */
const ICONS = {
  Gear: "M12 3v10M8 13h8M8 13v3M16 13v3M5.5 18.5a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M13.5 18.5a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0",
  Doors: "M5 21V3h9v18M3 21h18M14 6h4v15M11 12v1",
  "Door lock": "M6 11h12v10H6zM8.5 11V7.5a3.5 3.5 0 0 1 7 0V11M12 15v2",
  "Unlock ports": "M12 2l8 4.5v11L12 22l-8-4.5v-11zM9 12h6v4H9zM10 12v-2a2 2 0 0 1 3.8-.9",
  "Lock ports": "M12 2l8 4.5v11L12 22l-8-4.5v-11zM9 12h6v4H9zM10 12v-2a2 2 0 0 1 4 0v2",
  ATC: "M9 21l1-9h4l1 9M7 21h10M7 5h10l-2 7H9zM12 5V2M3 4a7 7 0 0 0 0 6M21 4a7 7 0 0 1 0 6",
  "Loading area": "M3 8V3h5M16 3h5v5M21 16v5h-5M8 21H3v-5M7.5 9.5L12 7l4.5 2.5v5L12 17l-4.5-2.5zM7.5 9.5L12 12l4.5-2.5M12 12v5",
  Lights: "M9 6a6 6 0 0 0 0 12h2V6zM15 8h6M15 12h6M15 16h6",
  "Night vision": "M2 12s4-6 10-6 10 6 10 6-4 6-10 6S2 12 2 12M9 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0",
  VTOL: "M12 3v12M8 7l4-4 4 4M5 15h14M7 19h2M11 19h2M15 19h2",
  Wings: "M12 3v18M12 9L3 15v3l9-3M12 9l9 6v3l-9-3",
  Mode: "M4 8h14M14 4l4 4-4 4M20 16H6M10 12l-4 4 4 4",
  Coupled: "M10 14a4 4 0 0 1 0-6l2-2a4 4 0 0 1 6 6l-1 1M14 10a4 4 0 0 1 0 6l-2 2a4 4 0 0 1-6-6l1-1",
  "G-safe": "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6zM9 12l2 2 4-4",
  Cruise: "M4 17a9 9 0 1 1 16 0M12 13l4-5M10.5 13a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0",
  Limiter: "M4 6v12M20 6v12M7 12h10M14 9l3 3-3 3",
  Gravity: "M12 3v11M8 10l4 4 4-4M4 18h16M7 21h10",
  Wind: "M3 9h11a3 3 0 1 0-3-3M3 13h15a3 3 0 1 1-3 3M3 17h7",
  Proximity: "M10 12a2 2 0 1 0 4 0 2 2 0 1 0-4 0M7 7a7 7 0 0 0 0 10M17 7a7 7 0 0 1 0 10M4 4a11 11 0 0 0 0 16M20 4a11 11 0 0 1 0 16",
  Stability: "M3 12h5M16 12h5M8 12a4 4 0 0 0 8 0M12 5v3M12 12v.5",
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
