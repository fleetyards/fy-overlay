<script setup lang="ts">
// The player's own beacon in the vitals HUD, until it ends. Those of others, and
// what happens to either, are notifications: ToastHud.vue.
import { computed } from "vue";
import FaIcon from "./FaIcon.vue";
import { coming, kindOf, useBeacons } from "../lib/beacons";

const props = defineProps<{ now: number }>();

const { status } = useBeacons();
const own = computed(() => (status.value?.own && new Date(status.value.own.expiresAt).getTime() > props.now ? status.value.own : null));
</script>

<template>
  <p v-if="own" class="beacon" role="status">
    <FaIcon :icon="kindOf(own.kind).icon" class="beacon__icon" />
    <span class="beacon__title">Your beacon is out</span>
    <span class="beacon__note" :class="{ dim: !own.helpers.length }">{{ own.helpers.length ? `On the way: ${coming(own)}` : "Nobody is on the way yet" }}</span>
  </p>
</template>

<style scoped>
.beacon { display: grid; grid-template-columns: 14px minmax(0, 1fr); gap: 4px 7px; align-items: center; margin: 0; line-height: 15px; }
.beacon__icon { color: var(--hud-bar); }
.beacon__title { font-size: 14px; line-height: 19px; }
.beacon__note { grid-column: 2; overflow: hidden; font-size: 12px; font-weight: 400; text-overflow: ellipsis; white-space: nowrap; }
.dim { color: var(--hud-dim); }
</style>
