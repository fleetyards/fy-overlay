<script setup lang="ts">
// The way to a marker in the vitals HUD: the next step, and in a ship which way
// to turn. The game doesn't tell where the player is all the time, so it also
// says how old the position is, or that it is estimated from the flight since,
// and how to get a new one. And what there is to know about the ship's marker
// when the player leaves the pilot seat, or that somebody in the squad shared one.
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { faArrowUp, faLocationDot } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { ago, climb, degrees, kindOf, step, turn, useMarkers } from "../lib/markers";
import type { Hotkey, HotkeyChange } from "../lib/settings";

const props = defineProps<{ now: number }>();

const { status, heading } = useMarkers();
const key = ref<string | null>(null);
let unlisten: UnlistenFn | null = null;

// A problem is only news for a moment.
const PROBLEM_MS = 10_000;

const guide = computed(() => status.value?.guide ?? null);
const ground = computed(() => (guide.value?.way?.step === "ground" ? guide.value.way : null));
const bearing = computed(() => ground.value?.bearing ?? null);
const turning = computed(() => (bearing.value !== null && heading.value !== null ? turn(heading.value, bearing.value) : null));

// Chosen where the player was last located, which they may have left since.
const there = computed(() => guide.value?.way?.step === "there" && !guide.value.estimated && !!status.value?.fix);
const old = computed(() => there.value && props.now - new Date(status.value!.fix!.at).getTime() >= 60_000);

const NOTICE_MS = 12_000;
const notice = computed(() => {
  const n = status.value?.notice;
  return n && props.now - new Date(n.at).getTime() < NOTICE_MS ? n : null;
});

const line = computed(() => {
  const s = status.value;
  if (!s) return null;
  if (s.state === "typing") return { text: "Asking the game where you are…" };
  if (s.state === "waiting") return { text: "Type /showlocation into the chat" };
  // The notice may say it already.
  if (s.problem && !notice.value?.text.startsWith(s.problem) && s.problemAt && props.now - new Date(s.problemAt).getTime() < PROBLEM_MS) return { text: s.problem, warn: true };
  if (!guide.value) return null;
  if (there.value) return old.value ? { text: key.value ? `${key.value} shows the way from where you are now` : "Set the marker key to find the way" } : null;
  const again = key.value ? `${key.value} to ${guide.value.estimated ? "correct" : "update"}` : "";
  return { text: [guide.value.estimated ? "Estimated" : s.fix && ago(s.fix.at, props.now), again].filter(Boolean).join(" · ") || "Set the marker key to find the way" };
});

// Without a target, a new marker is confirmed for a moment.
const saved = computed(() => {
  const s = status.value;
  const m = s?.markers[0];
  if (!s?.fix || guide.value || m?.ship || !m || m.spot.at !== s.fix.at) return null;
  return props.now - new Date(s.fix.at).getTime() < 8000 ? m.name : null;
});

onMounted(async () => {
  unlisten = await listen<HotkeyChange>("hotkey", (e) => e.payload.action === "mark" && (key.value = e.payload.hotkey?.label ?? null));
  key.value = (await invoke<Hotkey | null>("get_hotkey", { action: "mark" }))?.label ?? null;
});
onUnmounted(() => unlisten?.());
</script>

<template>
  <div v-if="guide || saved || line || notice" class="guide" role="status">
    <template v-if="guide">
      <FaIcon :icon="kindOf(guide.kind).icon" class="guide__icon" />
      <span class="guide__name">{{ guide.name }}</span>
      <span class="guide__step">
        <span class="guide__what">{{ old ? `You were there ${ago(status!.fix!.at, now)}` : step(guide.way, guide.estimated) }}</span>
        <span v-if="bearing !== null" class="guide__course">
          <FaIcon v-if="turning !== null" :icon="faArrowUp" class="guide__arrow" :style="{ transform: `rotate(${turning}deg)` }" />
          {{ degrees(bearing) }}
        </span>
      </span>
      <span v-if="ground && climb(ground.up)" class="guide__note">{{ climb(ground.up) }}</span>
    </template>
    <template v-else-if="saved">
      <FaIcon :icon="faLocationDot" class="guide__icon" />
      <span class="guide__name">Marked: {{ saved }}</span>
    </template>
    <span v-if="line" class="guide__note" :class="{ 'is-warn': line.warn }">{{ line.text }}</span>
    <template v-if="notice">
      <FaIcon :icon="kindOf(notice.kind).icon" class="guide__icon" />
      <span class="guide__name">{{ notice.title }}</span>
      <span v-if="notice.text" class="guide__note">{{ notice.text }}</span>
    </template>
  </div>
</template>

<style scoped>
.guide { display: grid; grid-template-columns: 14px minmax(0, 1fr); gap: 5px 7px; align-items: center; line-height: 15px; }
.guide__icon { color: var(--hud-bar); }
.guide__name { overflow: hidden; font-size: 14px; line-height: 19px; text-overflow: ellipsis; white-space: nowrap; }
.guide__step { grid-column: 1 / 3; display: flex; align-items: center; justify-content: space-between; gap: 10px; font-family: var(--display); font-size: 15px; line-height: 20px; }
.guide__what { min-width: 0; }
.guide__course { flex: none; display: flex; align-items: center; gap: 7px; }
.guide__arrow { color: var(--hud-bar); }
.guide__note { grid-column: 1 / 3; font-size: 12px; font-weight: 400; }
.guide__note:not(.is-warn) { color: var(--hud-dim); }
</style>
