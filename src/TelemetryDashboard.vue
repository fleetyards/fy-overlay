<script setup lang="ts">
// Live view of everything the game's telemetry stream sends (src-tauri/src/inspector.rs).
// Laid out like a Fleetyards page: masthead, metric tiles, panels with metric headings.
import { computed, onMounted, onUnmounted, ref, shallowRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  faChevronDown,
  faChevronRight,
  faCircle,
  faCircleInfo,
  faFolderOpen,
  faStop,
  faThumbtack,
  faTriangleExclamation,
} from "@fortawesome/free-solid-svg-icons";
import JsonTree from "./components/JsonTree.vue";
import FaIcon from "./components/FaIcon.vue";
import logo from "./assets/logo.png";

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
const open = ref<Record<string, boolean>>({ actions: false });
let unlisten: UnlistenFn | null = null;
let timer = 0;

// Most useful first; anything new the game adds is shown after these.
const ORDER = ["header", "game", "vehicle", "actor", "weapons", "turret", "force_feedback", "events"];
const sections = computed(() => {
  const s = snap.value?.sections ?? {};
  return Object.keys(s)
    .sort((a, b) => (ORDER.indexOf(a) + 1 || 99) - (ORDER.indexOf(b) + 1 || 99))
    .map((k) => ({ key: k, title: k.replace(/_/g, " "), ...s[k] }));
});
const isOpen = (key: string) => open.value[key] ?? true;
const toggle = (key: string) => (open.value = { ...open.value, [key]: !isOpen(key) });

// Status colours mean state only (Fleetyards pills).
const STATE: Record<string, { label: string; tone: string }> = {
  connected: { label: "Connected", tone: "success" },
  "not-enabled": { label: "Telemetry off", tone: "warning" },
  passphrase: { label: "Passphrase needed", tone: "warning" },
  error: { label: "Stream stopped", tone: "danger" },
  "no-game": { label: "Game not running", tone: "neutral" },
};
const state = computed(() => {
  const t = snap.value?.status.state ?? "";
  return STATE[t] ?? { label: t || "Starting", tone: "neutral" };
});
const hint = computed(() => {
  const t = snap.value?.status;
  if (!t) return null;
  if (t.state === "not-enabled") return "Open the in-game console and enter server.game.telemetry.enabled 1.";
  if (t.state === "passphrase") return `The game wants its telemetry passphrase (Options → Game Telemetry). ${t.detail ?? ""}`;
  if (t.state === "error") return t.detail;
  return null;
});
const build = computed(() => {
  const t = snap.value?.status;
  // 5.0.205.24958 → 5.0.205; the full number is in the tooltip.
  const short = t?.gameVersion?.split(".").slice(0, 3).join(".");
  return [t?.channel?.toUpperCase(), short].filter(Boolean).join(" ") || "–";
});

function age(at: string) {
  const s = (now.value - new Date(at).getTime()) / 1000;
  return s < 1 ? "now" : s < 60 ? `${s.toFixed(0)} s ago` : `${(s / 60).toFixed(0)} min ago`;
}
const time = (at: string) => new Date(at).toLocaleTimeString();
const events = computed(() => [...(snap.value?.events ?? [])].reverse());
const records = computed(() => [...(snap.value?.records ?? [])].reverse());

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
    <header class="masthead-bar">
      <img :src="logo" alt="" class="masthead-bar__logo" />
      <h1 class="masthead-bar__title">Telemetry</h1>
      <span class="pill" :class="`pill--${state.tone}`">{{ state.label }}</span>
      <span class="spacer" />
      <button class="btn btn--sm" :class="{ 'btn--danger': !!snap?.recording }" :title="snap?.recording ?? 'Write every frame to a JSON Lines file'" @click="toggleRecording">
        <FaIcon :icon="snap?.recording ? faStop : faCircle" :class="{ rec: !snap?.recording }" />
        {{ snap?.recording ? "Stop recording" : "Record" }}
      </button>
      <button class="btn btn--sm" title="Open the recordings folder" @click="invoke('telemetry_open_recordings')">
        <FaIcon :icon="faFolderOpen" /> Recordings
      </button>
      <button class="btn btn--sm btn--icon" :class="{ active: onTop }" :title="onTop ? 'Always on top: on' : 'Always on top: off'" @click="toggleTop">
        <FaIcon :icon="faThumbtack" />
      </button>
    </header>

    <div class="dash__body">
      <div class="hero">
        <div class="tile tile--primary">
          <div class="tile__label">Stream</div>
          <div class="tile__value">{{ state.label }}</div>
        </div>
        <div class="tile">
          <div class="tile__label">Build</div>
          <div class="tile__value" :title="snap?.status.gameVersion ?? ''">{{ build }}</div>
        </div>
        <div class="tile">
          <div class="tile__label">Port</div>
          <div class="tile__value">{{ snap?.status.port ?? "–" }}</div>
        </div>
        <div class="tile">
          <div class="tile__label">Frames</div>
          <div class="tile__value">{{ snap?.frames.toLocaleString() ?? 0 }}</div>
        </div>
        <div class="tile">
          <div class="tile__label">Rate</div>
          <div class="tile__value">{{ snap?.rate ?? 0 }} <span class="unit">/ s</span></div>
        </div>
        <div class="tile">
          <div class="tile__label">Ship</div>
          <div class="tile__value tile__value--text" :title="snap?.status.ship ?? ''">{{ snap?.status.ship ?? "On foot" }}</div>
        </div>
      </div>

      <div v-if="hint" class="alert alert--warning" role="status">
        <FaIcon :icon="faTriangleExclamation" class="alert__icon" />
        <div>{{ hint }}</div>
      </div>
      <div v-if="snap?.recording" class="alert alert--danger" role="status">
        <FaIcon :icon="faCircle" class="alert__icon rec" />
        <div>
          Recording to <b>{{ snap.recording }}</b>. Recordings include your player name, location and balance: check them before
          sharing.
        </div>
      </div>
      <p v-if="snap?.lastFrameSections.length" class="dash__last">
        Last frame: <span v-for="s in snap.lastFrameSections" :key="s" class="tag">{{ s.replace(/_/g, " ") }}</span>
      </p>

      <div class="grid">
        <section v-for="s in sections" :key="s.key" class="panel">
          <button class="panel__head" :aria-expanded="isOpen(s.key)" @click="toggle(s.key)">
            <span class="dot" />
            <span class="panel__title">{{ s.title }}</span>
            <span class="panel__meta">{{ s.count.toLocaleString() }} updates · {{ age(s.at) }}</span>
            <FaIcon :icon="isOpen(s.key) ? faChevronDown : faChevronRight" class="panel__chevron" />
          </button>
          <div v-if="isOpen(s.key)" class="panel__body"><JsonTree :value="s.value" /></div>
        </section>

        <section class="panel">
          <div class="panel__head panel__head--static">
            <span class="dot" />
            <span class="panel__title">Event log</span>
            <span class="panel__meta">{{ events.length }}</span>
          </div>
          <div class="panel__body">
            <p v-if="!events.length" class="panel__empty">
              <FaIcon :icon="faCircleInfo" /> No events yet: spawns, deaths and seat changes show up here.
            </p>
            <div v-for="(e, i) in events" :key="i" class="log">
              <span class="log__at">{{ time(e.at) }}</span><JsonTree :value="e.value" />
            </div>
          </div>
        </section>

        <section class="panel">
          <div class="panel__head panel__head--static">
            <span class="dot" />
            <span class="panel__title">Sync records</span>
            <span class="panel__meta">what the overlay would send</span>
          </div>
          <div class="panel__body">
            <p v-if="!records.length" class="panel__empty">
              <FaIcon :icon="faCircleInfo" /> Nothing yet. A flight is recorded when you leave the seat after 2 min, or when the stream ends.
            </p>
            <div v-for="(e, i) in records" :key="i" class="log">
              <span class="log__at">{{ time(e.at) }}</span><JsonTree :value="e.value" />
            </div>
          </div>
        </section>

        <section class="panel">
          <button class="panel__head" :aria-expanded="isOpen('actions')" @click="toggle('actions')">
            <span class="dot" />
            <span class="panel__title">Triggerable actions</span>
            <span class="panel__meta">read only</span>
            <FaIcon :icon="isOpen('actions') ? faChevronDown : faChevronRight" class="panel__chevron" />
          </button>
          <div v-if="isOpen('actions')" class="panel__body"><JsonTree :value="snap?.actions" /></div>
        </section>
      </div>
    </div>
  </div>
</template>

<style>
html.dashboard,
html.dashboard body,
html.dashboard #app {
  background: var(--color-background);
  overflow: hidden;
}
</style>

<style scoped>
.dash {
  height: 100%;
  display: flex;
  flex-direction: column;
  color: var(--color-text);
  background:
    radial-gradient(1200px 500px at 80% -10%, rgb(66 139 202 / 0.08), transparent 70%),
    var(--color-background);
}

/* Masthead: logo, Orbitron title, status pill, actions. */
.masthead-bar {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 18px;
  border-bottom: 1px solid var(--color-edge-soft);
  background: rgb(0 0 0 / 0.6);
}
.masthead-bar__logo {
  width: 30px;
  height: 30px;
}
.masthead-bar__title {
  margin: 0;
  font-family: var(--orbitron);
  font-size: 1.125rem;
  font-weight: 700;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: #fff;
}
.btn--sm {
  height: 33px;
  min-width: 33px;
  padding: 0 11px;
  font-size: 13px;
}
.btn--icon {
  padding: 0;
}
.btn--danger {
  --btn-cap: var(--color-danger);
  border-color: color-mix(in srgb, var(--color-danger) 60%, transparent);
  color: var(--color-lifted);
}
.rec {
  color: var(--color-danger);
  font-size: 0.75em;
}

/* Fleetyards base pill. */
.pill {
  display: inline-flex;
  align-items: center;
  padding: 2px 10px;
  font-family: var(--orbitron);
  font-size: 10.5px;
  font-weight: 600;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  white-space: nowrap;
  border: 1px solid;
  border-radius: 6px;
}
.pill--success { color: #8fd18f; border-color: rgb(92 184 92 / 0.5); background: rgb(92 184 92 / 0.14); }
.pill--warning { color: #ffa25c; border-color: rgb(250 104 0 / 0.5); background: rgb(250 104 0 / 0.14); }
.pill--danger { color: #f0838e; border-color: rgb(220 53 69 / 0.5); background: rgb(220 53 69 / 0.14); }
.pill--neutral { color: var(--color-text); border-color: var(--color-edge); background: var(--color-control); }

.dash__body {
  flex: 1;
  overflow-y: auto;
  padding: 18px;
}
.hero {
  grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
  margin-bottom: 14px;
}
.tile__value--text {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* Fleetyards base alert. */
.alert {
  display: flex;
  gap: 10px;
  align-items: flex-start;
  margin-bottom: 12px;
  padding: 10px 14px;
  font-size: 0.8125rem;
  border: 1px solid;
  border-radius: var(--radius-control);
}
.alert b { color: var(--color-lifted); font-weight: 600; overflow-wrap: anywhere; }
.alert__icon { flex: none; margin-top: 3px; }
.alert--warning { border-color: rgb(250 104 0 / 0.45); background: rgb(250 104 0 / 0.1); }
.alert--warning .alert__icon { color: var(--color-warning); }
.alert--danger { border-color: rgb(220 53 69 / 0.45); background: rgb(220 53 69 / 0.1); }

.dash__last {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin: 0 0 14px;
  font-size: 0.75rem;
  color: var(--color-text-dim);
}
.tag {
  padding: 1px 7px;
  font-size: 0.6875rem;
  color: var(--color-text);
  background: var(--color-control);
  border: 1px solid var(--color-edge-soft);
  border-radius: 4px;
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(420px, 1fr));
  gap: 16px;
  align-items: start;
}

/* Fleetyards panel with a metrics-card heading. */
.panel {
  position: relative;
  min-width: 0;
  background: var(--color-surface);
  border: 2px solid var(--color-edge);
  border-radius: var(--radius-surface);
  box-shadow: var(--shadow-surface);
}
.panel::before,
.panel::after {
  content: "";
  position: absolute;
  left: max(10px, 12%);
  right: max(10px, 12%);
  height: 4px;
  background: var(--color-gray-light);
}
.panel::before { top: -2px; border-radius: 0 0 3px 3px; }
.panel::after { bottom: -2px; border-radius: 3px 3px 0 0; }
.panel__head {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 14px 16px;
  font: inherit;
  color: inherit;
  text-align: left;
  background: none;
  border: 0;
  border-radius: var(--radius-surface) var(--radius-surface) 0 0;
  cursor: pointer;
}
.panel__head--static { cursor: default; }
button.panel__head:hover .panel__title { color: #fff; }
button.panel__head:focus-visible { outline: 2px solid var(--color-primary); outline-offset: -2px; }
.panel__title {
  font-family: var(--orbitron);
  font-size: 13px;
  letter-spacing: 0.2em;
  text-transform: uppercase;
  color: var(--color-lifted);
  white-space: nowrap;
}
.panel__meta {
  margin-left: auto;
  font-size: 12px;
  color: var(--color-text-dim);
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.panel__chevron {
  flex: none;
  font-size: 11px;
  color: var(--color-gray-light);
}
.panel__body {
  max-height: 60vh;
  overflow: auto;
  padding: 4px 16px 16px;
  border-top: 1px solid var(--color-edge-faint);
}
.panel__empty {
  display: flex;
  gap: 8px;
  align-items: baseline;
  margin: 10px 0 0;
  font-size: 0.8125rem;
  color: var(--color-text-dim);
}

.log {
  display: grid;
  grid-template-columns: 76px 1fr;
  gap: 10px;
  padding: 7px 0;
  border-bottom: 1px solid var(--color-edge-faint);
}
.log:last-child { border-bottom: 0; }
.log__at {
  font-family: var(--orbitron);
  font-size: 11px;
  letter-spacing: 0.06em;
  color: var(--color-text-dim);
  font-variant-numeric: tabular-nums;
}
</style>
