<script setup lang="ts">
// What stands at an exact spot on the map. On the web those are markers only;
// here also the player, their squad and beacons, which wear the same pin.
import { markerIcon } from "@/frontend/components/Starmap/hangar";
import FaIcon from "../../../../components/FaIcon.vue";
import type { LivePin } from "../../../live";

defineProps<{ marker: LivePin }>();
const emit = defineEmits<{ share: [] }>();
</script>

<template>
  <button type="button" class="pin" :class="[marker.live ? `pin--${marker.live.tone}` : { 'pin--theirs': marker.user }, { 'pin--marker': marker.live?.tone === 'theirs' }, { 'pin--faint': marker.live?.faint, 'pin--above': marker.live?.above }]" :data-pin="marker.id" data-test="starmap-marker-pin" @click="emit('share')">
    <FaIcon v-if="marker.live" :icon="marker.live.icon" />
    <i v-else class="fa-duotone" :class="markerIcon(marker.kind)" aria-hidden="true" />
    <span class="pin__name">{{ marker.name }}</span>
  </button>
</template>

<style scoped>
.pin { --pin: var(--color-gold); --up: 1; position: relative; display: flex; align-items: center; justify-content: center; box-sizing: border-box; width: 20px; height: 20px; padding: 0; font-size: 0.5625rem; color: var(--pin); background: var(--color-control); border: 1px solid var(--pin); border-radius: 50%; cursor: pointer; pointer-events: auto; }
/* Easier to hit than it is big. */
.pin::after { content: ""; position: absolute; inset: -8px; }
.pin--theirs { --pin: var(--color-primary); }
.pin--me { --pin: var(--color-success); width: 24px; height: 24px; font-size: 0.75rem; background: #10240f; }
.pin--squad { --pin: #92bce0; }
.pin--beacon { --pin: var(--color-warning); }
.pin--faint { border-style: dashed; }
/* At a place the pin stands over its marker, with a stalk down to it. */
.pin--above { transform: translateY(calc(-6px - 26px * var(--up))); }
.pin--above::before { content: ""; position: absolute; top: 100%; left: calc(50% - 0.5px); width: 1px; height: calc(26px * var(--up) - 16px); background: var(--pin); }
.pin__name { position: absolute; left: calc(100% + 5px); max-width: 160px; overflow: hidden; font-family: Orbitron, sans-serif; color: var(--color-lifted); text-overflow: ellipsis; text-shadow: 0 1px 3px #000; white-space: nowrap; }
.pin--hidden { display: none; }
/* How many more stand here. */
.pin[data-more]::after { content: attr(data-more); inset: auto 50% calc(100% - 4px) auto; padding: 0 4px; font-size: 0.5625rem; color: var(--color-lifted); background: var(--color-control); border-radius: 999px; }
</style>
