<script setup lang="ts">
// Live view of everything the game's telemetry stream sends (src-tauri/src/inspector.rs).
import { computed, onMounted, onUnmounted, ref, shallowRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import JsonTree from "./components/JsonTree.vue";

interface Entry { at: string; value: unknown }
interface Snapshot {
  status: { state: string; detail: string | null; port: number | null; gameVersion: string | null; channel: string | null; ship: string | null };
  frames: number;
  rate: number;
  lastFrameSections: string[];
  sections: Record<string, { value: unknown; count: number; at: string }>;
  events: Entry[];
  records: Entry[];
  actions: unknown;
  recording: string | null;
}

const snap = shallowRef<Snapshot | null>(null);
const now = ref(Date.now());
const onTop = ref(false);
const showActions = ref(false);
const collapsed = ref<Record<string, boolean>>({});
let unlisten: UnlistenFn | null = null;
let timer = 0;

// Most useful first; anything new the game adds is shown after these.
const ORDER = ["header", "game", "vehicle", "actor", "weapons", "turret", "force_feedback", "events"];
const sections = computed(() => {
  const s = snap.value?.sections ?? {};
  return Object.keys(s).sort((a, b) => (ORDER.indexOf(a) + 1 || 99) - (ORDER.indexOf(b) + 1 || 99)).map((k) => ({ key: k, ...s[k] }));
});

const statusText = computed(() => {
  const t = snap.value?.status;
  if (!t) return "…";
  const build = [t.channel?.toUpperCase(), t.gameVersion].filter(Boolean).join(" ");
  const parts: Record<string, string> = {
    connected: `Connected on port ${t.port}`,
    "not-enabled": "Game running, telemetry off: enter server.game.telemetry.enabled 1 in the console",
    error: `Stream stopped: ${t.detail ?? ""}`,
    "no-game": "Star Citizen is not running",
  };
  return [parts[t.state] ?? t.state, build].filter(Boolean).join(" · ");
});

function age(at: string) {
  const s = (now.value - new Date(at).getTime()) / 1000;
  return s < 1 ? "now" : s < 60 ? `${s.toFixed(0)} s ago` : `${(s / 60).toFixed(0)} min ago`;
}
const time = (at: string) => new Date(at).toLocaleTimeString();

async function toggleRecording() {
  await invoke("telemetry_set_recording", { on: !snap.value?.recording });
}
async function toggleTop() {
  onTop.value = !onTop.value;
  await getCurrentWindow().setAlwaysOnTop(onTop.value);
}

onMounted(async () => {
  document.documentElement.classList.add("dashboard");
  unlisten = await listen<Snapshot>("telemetry-snapshot", (e) => (snap.value = e.payload));
  snap.value = await invoke<Snapshot>("telemetry_snapshot");
  timer = window.setInterval(() => (now.value = Date.now()), 500);
});
onUnmounted(() => {
  unlisten?.();
  clearInterval(timer);
});
</script>

<template>
  <div class="dash">
    <header class="dash__bar">
      <span class="dash__dot" :class="`dash__dot--${snap?.status.state}`" />
      <span class="dash__status">{{ statusText }}</span>
      <span v-if="snap?.status.ship" class="dash__chip">{{ snap.status.ship }}</span>
      <span class="spacer" />
      <span class="dash__meta">{{ snap?.frames.toLocaleString() ?? 0 }} frames · {{ snap?.rate ?? 0 }}/s</span>
      <button class="btn btn--xs" :class="{ active: !!snap?.recording }" :title="snap?.recording ?? 'Write every frame to a JSON Lines file'" @click="toggleRecording">
        {{ snap?.recording ? "■ Stop recording" : "● Record" }}
      </button>
      <button class="btn btn--xs" title="Open the recordings folder" @click="invoke('telemetry_open_recordings')">Recordings</button>
      <button class="btn btn--xs" :class="{ active: onTop }" @click="toggleTop">Always on top</button>
    </header>
    <p v-if="snap?.recording" class="dash__note">
      Recording to {{ snap.recording }}. Recordings include your player name, location and balance: check before sharing.
    </p>
    <p v-if="snap?.lastFrameSections.length" class="dash__note">Last frame contained: {{ snap.lastFrameSections.join(", ") }}</p>

    <div class="dash__grid">
      <section v-for="s in sections" :key="s.key" class="card">
        <h3 class="card__title" @click="collapsed[s.key] = !collapsed[s.key]">
          {{ s.key }} <span class="card__meta">{{ s.count.toLocaleString() }} updates · {{ age(s.at) }}</span>
        </h3>
        <JsonTree v-if="!collapsed[s.key]" :value="s.value" />
      </section>

      <section class="card">
        <h3 class="card__title">event log <span class="card__meta">{{ snap?.events.length ?? 0 }}</span></h3>
        <p v-if="!snap?.events.length" class="card__empty">No events yet (spawn, death, seat changes).</p>
        <div v-for="(e, i) in [...(snap?.events ?? [])].reverse()" :key="i" class="log">
          <span class="log__at">{{ time(e.at) }}</span><JsonTree :value="e.value" />
        </div>
      </section>

      <section class="card">
        <h3 class="card__title">sync records <span class="card__meta">what the overlay would send</span></h3>
        <p v-if="!snap?.records.length" class="card__empty">Nothing yet. A flight is recorded when you leave the seat (after 2 min) or the stream ends.</p>
        <div v-for="(e, i) in [...(snap?.records ?? [])].reverse()" :key="i" class="log">
          <span class="log__at">{{ time(e.at) }}</span><JsonTree :value="e.value" />
        </div>
      </section>

      <section class="card">
        <h3 class="card__title" @click="showActions = !showActions">triggerable actions <span class="card__meta">{{ showActions ? "hide" : "show" }} · read only</span></h3>
        <JsonTree v-if="showActions" :value="snap?.actions" />
      </section>
    </div>
  </div>
</template>

<style>
html.dashboard,
html.dashboard body,
html.dashboard #app {
  background: var(--color-gray-black);
  overflow: hidden;
}
</style>

<style scoped>
.dash {
  height: 100%;
  display: flex;
  flex-direction: column;
  color: var(--color-text);
}
.dash__bar {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--color-edge-soft);
  background: var(--color-gray-darker);
}
.dash__dot {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--color-gray);
}
.dash__dot--connected {
  background: var(--color-success);
}
.dash__dot--not-enabled,
.dash__dot--error {
  background: var(--color-warning);
}
.dash__status {
  color: var(--color-lifted);
}
.dash__chip {
  padding: 1px 8px;
  border-radius: 10px;
  background: var(--color-gray-dark);
}
.dash__meta,
.card__meta {
  color: var(--color-text-dim);
  font-size: 12px;
  font-weight: normal;
}
.dash__note {
  margin: 0;
  padding: 6px 14px;
  font-size: 12px;
  color: var(--color-text-dim);
  border-bottom: 1px solid var(--color-edge-faint);
}
.dash__grid {
  flex: 1;
  overflow-y: auto;
  padding: 12px;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(440px, 1fr));
  gap: 12px;
  align-content: start;
}
.card {
  background: var(--color-surface);
  border: 1px solid var(--color-edge-faint);
  border-radius: var(--radius-control);
  padding: 10px 12px;
  min-width: 0;
  max-height: 70vh;
  overflow: auto;
}
.card__title {
  margin: 0 0 8px;
  font-family: var(--orbitron);
  font-size: 13px;
  color: var(--color-lifted);
  cursor: pointer;
  display: flex;
  justify-content: space-between;
  gap: 8px;
}
.card__empty {
  margin: 0;
  font-size: 12px;
  color: var(--color-text-dim);
}
.log {
  display: grid;
  grid-template-columns: 70px 1fr;
  gap: 8px;
  padding: 4px 0;
  border-top: 1px solid var(--color-edge-faint);
}
.log__at {
  font: 12px ui-monospace, Consolas, monospace;
  color: var(--color-text-dim);
}
</style>
