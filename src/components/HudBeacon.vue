<script setup lang="ts">
// Beacons in the vitals HUD: a new one for as long as the beacon key answers
// it, the player's own until it ends, and what happens to either.
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import FaIcon from "./FaIcon.vue";
import { kindOf, money, names, placeName, useBeacons } from "../lib/beacons";
import type { Hotkey, HotkeyChange } from "../lib/settings";

const props = defineProps<{ now: number }>();

// As ALERT_SECS in src-tauri/src/beacons.rs.
const ALERT_MS = 30_000;
const NOTICE_MS = 12_000;

const { status } = useBeacons();
const key = ref<string | null>(null);
let unlisten: UnlistenFn | null = null;
const fresh = (at: string, ms: number) => props.now - new Date(at).getTime() < ms;

const alert = computed(() => {
  const s = status.value;
  if (!s?.alert || !fresh(s.alert.at, ALERT_MS)) return null;
  return s.beacons.find((b) => b.id === s.alert!.id && !b.helping && !b.declined && b.helpers.length < b.helpersWanted) ?? null;
});
const own = computed(() => (status.value?.own && new Date(status.value.own.expiresAt).getTime() > props.now ? status.value.own : null));
const notice = computed(() => (status.value?.notice && fresh(status.value.notice.at, NOTICE_MS) ? status.value.notice.text : null));

onMounted(async () => {
  unlisten = await listen<HotkeyChange>("hotkey", (e) => e.payload.action === "beacon" && (key.value = e.payload.hotkey?.label ?? null));
  key.value = (await invoke<Hotkey | null>("get_hotkey", { action: "beacon" }))?.label ?? null;
});
onUnmounted(() => unlisten?.());
</script>

<template>
  <div v-if="alert || own || notice" class="beacon" role="status">
    <p v-if="alert" class="beacon__call">
      <FaIcon :icon="kindOf(alert.kind).icon" class="beacon__icon is-warn" />
      <span class="beacon__title">{{ alert.user.username }} {{ kindOf(alert.kind).needs }}</span>
      <span v-if="alert.reward" class="beacon__note beacon__reward">{{ money(alert.reward) }}</span>
      <span v-if="placeName(alert.place)" class="beacon__note">{{ placeName(alert.place) }}</span>
      <span v-if="alert.note" class="beacon__note beacon__words">{{ alert.note }}</span>
      <span class="beacon__note dim">{{ key ? `${key}: I'm on my way` : "Answer it on the beacons page" }}</span>
    </p>
    <p v-if="own" class="beacon__call">
      <FaIcon :icon="kindOf(own.kind).icon" class="beacon__icon" />
      <span class="beacon__title">Your beacon is out</span>
      <span class="beacon__note" :class="{ dim: !own.helpers.length }">{{ own.helpers.length ? `On the way: ${names(own.helpers)}` : "Nobody is on the way yet" }}</span>
    </p>
    <p v-if="notice" class="beacon__notice">{{ notice }}</p>
  </div>
</template>

<style scoped>
.beacon { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; }
.beacon p { margin: 0; line-height: 15px; }
.beacon__call { display: grid; grid-template-columns: 14px minmax(0, 1fr); gap: 4px 7px; align-items: center; }
.beacon__icon { color: var(--hud-bar); }
.beacon__icon.is-warn { color: var(--hud-warn); }
.beacon__title { font-size: 14px; line-height: 19px; }
.beacon__note { grid-column: 2; overflow: hidden; font-size: 12px; font-weight: 400; text-overflow: ellipsis; white-space: nowrap; }
.beacon__words { white-space: normal; overflow-wrap: anywhere; }
.beacon__reward { font-weight: 700; }
.dim { color: var(--hud-dim); }
.beacon__notice { font-size: 13px; }
</style>
