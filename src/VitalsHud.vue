<script setup lang="ts">
// The vitals HUD window (src-tauri/src/vitals.rs): the player's own health,
// oxygen and condition, and the hull and shields of their ship. Click-through
// while locked; tray → "Move vitals HUD" unlocks it for dragging.
import { computed, onMounted, onUnmounted, ref, shallowRef, useTemplateRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  faDroplet,
  faBurst,
  faHeartPulse,
  faLock,
  faLungs,
  faRadiation,
  faRocket,
  faTemperatureHalf,
  faTowerBroadcast,
  faUpDownLeftRight,
  faUtensils,
} from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./components/FaIcon.vue";
import HudSquad from "./components/HudSquad.vue";
import { shipLabel } from "./lib/ship";
import { elapsed as since, type SquadStatus } from "./lib/squad";

interface Gauge { current: number; max: number }
interface Vitals {
  live: boolean;
  reason: string | null;
  condition: "unknown" | "ok" | "downed" | "dead";
  since: string | null;
  health: Gauge | null;
  oxygen: Gauge | null;
  hunger: Gauge | null;
  thirst: Gauge | null;
  bodyTemperature: Gauge | null;
  heartRate: number | null;
  breathable: boolean | null;
  radiation: number | null;
  ship: { className: string; hull: number | null; shields: number | null; lastHit: string | null } | null;
}

const v = shallowRef<Vitals | null>(null);
const locked = ref(true);
const now = ref(Date.now());
const unlisten: UnlistenFn[] = [];
let timer = 0;

const pct = (g: Gauge | null) => (g && g.max > 0 ? Math.max(0, Math.min(1, g.current / g.max)) : null);
const level = (p: number) => (p > 0.6 ? "good" : p > 0.3 ? "warn" : "bad");

const health = computed(() => pct(v.value?.health ?? null));
const oxygen = computed(() => pct(v.value?.oxygen ?? null));
const hunger = computed(() => pct(v.value?.hunger ?? null));
const thirst = computed(() => pct(v.value?.thirst ?? null));
// Oxygen only matters without breathable air or once it drops.
const showOxygen = computed(() => oxygen.value !== null && (v.value?.breathable === false || oxygen.value < 0.99));
const temperature = computed(() => v.value?.bodyTemperature?.current ?? null);
const tempWarn = computed(() => temperature.value !== null && (temperature.value < 35 || temperature.value > 39));

const waiting = computed(() => {
  const r = v.value?.reason;
  if (v.value?.live) return null;
  return ({
    "no-game": "Star Citizen is not running",
    "not-enabled": "Telemetry is off in the game",
    passphrase: "Telemetry passphrase missing or wrong",
    error: "Telemetry stream lost, reconnecting…",
    menu: "In the menu",
  } as Record<string, string>)[r ?? ""] ?? "Waiting for telemetry…";
});

const conditionLabel = computed(() => ({ ok: "OK", downed: "Downed", dead: "Dead", unknown: "–" })[v.value?.condition ?? "unknown"]);
const elapsed = computed(() => since(v.value?.since, now.value));

const shipName = computed(() => shipLabel(v.value?.ship?.className ?? ""));

// The hit light blinks while hits land: hold the warning 5 s after the last one.
const underFire = computed(() => {
  const at = v.value?.ship?.lastHit;
  return !!at && now.value - new Date(at).getTime() < 5000;
});

// The squad's cards make the window taller. Rust grows it upwards, or
// downwards when there is no room above, and says which.
const squad = shallowRef<SquadStatus | null>(null);
const squadBox = useTemplateRef<HTMLElement>("squadBox");
const squadAbove = ref(true);
const resize = new ResizeObserver(async () => {
  squadAbove.value = await invoke<boolean>("vitals_extend", { height: squadBox.value?.offsetHeight ?? 0 });
});

function drag(e: MouseEvent) {
  if (!locked.value && e.button === 0 && !(e.target as HTMLElement).closest("button")) getCurrentWindow().startDragging();
}

onMounted(async () => {
  document.documentElement.classList.add("hud");
  unlisten.push(await listen<Vitals>("vitals", (e) => (v.value = e.payload)));
  unlisten.push(await listen<boolean>("vitals-locked", (e) => (locked.value = e.payload)));
  unlisten.push(await listen<SquadStatus>("squad-status", (e) => (squad.value = e.payload)));
  unlisten.push(await listen<boolean>("vitals-squad-above", (e) => (squadAbove.value = e.payload)));
  squad.value = await invoke<SquadStatus>("squad_status");
  if (squadBox.value) resize.observe(squadBox.value);
  v.value = await invoke<Vitals>("vitals_snapshot");
  locked.value = await invoke<boolean>("vitals_locked");
  timer = window.setInterval(() => (now.value = Date.now()), 1000);
});
onUnmounted(() => {
  unlisten.forEach((u) => u());
  clearInterval(timer);
  resize.disconnect();
});
</script>

<template>
  <div class="hud" :class="{ 'hud--unlocked': !locked, 'hud--squad-below': !squadAbove }" @mousedown="drag">
    <div v-if="!locked" class="hud__move">
      <span><FaIcon :icon="faUpDownLeftRight" /> Drag to move</span>
      <button class="btn btn--xs" @click="invoke('vitals_lock')"><FaIcon :icon="faLock" /> Lock</button>
    </div>

    <div ref="squadBox" class="hud__squad"><HudSquad v-if="squad" :squad="squad" :now="now" /></div>

    <div class="panel" :class="[`panel--${v?.live ? v?.condition ?? 'unknown' : 'idle'}`]">
      <div class="panel__head">
        <span class="dot" />
        <span class="panel__title">Vitals</span>
        <span v-if="squad?.sharing" class="sharing" :class="{ 'sharing--waiting': squad.link !== 'live' || !squad.playing }">
          <FaIcon :icon="faTowerBroadcast" />
        </span>
        <span class="spacer" />
        <template v-if="!waiting">
          <span v-if="elapsed" class="panel__time">{{ elapsed }}</span>
          <span class="pill">{{ conditionLabel }}</span>
        </template>
      </div>

      <p v-if="waiting" class="panel__idle">{{ waiting }}</p>
      <div v-else class="panel__body">
        <div class="stats">
          <span v-if="v && v.heartRate !== null" class="stat" :class="{ 'stat--warn': v.heartRate > 130 }" title="Heart rate">
            <FaIcon :icon="faHeartPulse" /> <span class="stat__pulse">{{ Math.round(v.heartRate) || "–" }}</span> <span class="unit">bpm</span>
          </span>
          <span v-if="temperature !== null" class="stat" :class="{ 'stat--warn': tempWarn }" title="Body temperature">
            <FaIcon :icon="faTemperatureHalf" /> {{ temperature.toFixed(1) }} <span class="unit">°C</span>
          </span>
          <span v-if="hunger !== null" class="stat stat--dim" :class="{ 'stat--warn': hunger <= 0.3 }" title="Food">
            <FaIcon :icon="faUtensils" /> {{ Math.round(hunger * 100) }}
          </span>
          <span v-if="thirst !== null" class="stat stat--dim" :class="{ 'stat--warn': thirst <= 0.3 }" title="Water">
            <FaIcon :icon="faDroplet" /> {{ Math.round(thirst * 100) }}
          </span>
        </div>

        <div v-if="health !== null" class="bar" :class="`bar--${level(health)}`">
          <span class="bar__label">Health</span>
          <span class="bar__track"><span class="bar__fill" :style="{ width: `${health * 100}%` }" /></span>
          <span class="bar__value">{{ Math.round(health * 100) }}</span>
        </div>
        <div v-if="showOxygen && oxygen !== null" class="bar" :class="`bar--${level(oxygen)}`">
          <span class="bar__label">O₂</span>
          <span class="bar__track"><span class="bar__fill" :style="{ width: `${oxygen * 100}%` }" /></span>
          <span class="bar__value">{{ Math.round(oxygen * 100) }}</span>
        </div>
        <p v-if="v?.breathable === false || (v?.radiation ?? 0) > 0" class="alert">
          <span v-if="v?.breathable === false"><FaIcon :icon="faLungs" /> No breathable air</span>
          <span v-if="(v?.radiation ?? 0) > 0"><FaIcon :icon="faRadiation" /> Radiation {{ v?.radiation?.toFixed(2) }}</span>
        </p>

        <template v-if="v?.ship">
          <div class="ship">
            <FaIcon :icon="faRocket" /><span class="ship__name">{{ shipName }}</span>
            <span v-if="underFire" class="fire" role="status"><FaIcon :icon="faBurst" /> Under fire</span>
          </div>
          <div v-if="v.ship.hull !== null" class="bar" :class="`bar--${level(v.ship.hull)}`">
            <span class="bar__label">Hull</span>
            <span class="bar__track"><span class="bar__fill" :style="{ width: `${v.ship.hull * 100}%` }" /></span>
            <span class="bar__value">{{ Math.round(v.ship.hull * 100) }}</span>
          </div>
          <div v-if="v.ship.shields !== null" class="bar bar--shield">
            <span class="bar__label">Shield</span>
            <span class="bar__track"><span class="bar__fill" :style="{ width: `${v.ship.shields * 100}%` }" /></span>
            <span class="bar__value">{{ Math.round(v.ship.shields * 100) }}</span>
          </div>
        </template>
      </div>
    </div>
  </div>
</template>

<style>
html.hud,
html.hud body,
html.hud #app {
  background: transparent;
  overflow: hidden;
  user-select: none;
}
</style>

<style scoped>
.hud {
  /* Anchored to the bottom: the window's default place is the screen's bottom left corner. */
  height: 100%;
  display: flex;
  flex-direction: column;
  justify-content: flex-end;
  padding: 6px;
  border: 1px dashed transparent;
  border-radius: 14px;
}
.hud--unlocked {
  border-color: color-mix(in srgb, var(--color-primary) 70%, transparent);
  background: rgb(66 139 202 / 0.1);
  cursor: move;
}
/* The padding is the gap to the panel; it is part of the measured height. */
.hud__squad:not(:empty):has(*) { padding-bottom: 6px; }
.hud--squad-below .hud__squad { order: 1; }
.hud--squad-below .hud__squad:has(*) { padding: 6px 0 0; }
/* Blue while the squad sees this player, gray while it would but can't. */
.sharing { font-size: 10px; line-height: 1; color: var(--color-primary); }
.sharing--waiting { color: var(--color-gray-light); }
.hud__move {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 6px;
  font-size: 12px;
  color: var(--color-primary-tint);
}
.hud__move .btn--xs {
  height: 24px;
  font-size: 12px;
}

/* Fleetyards slim panel with a metrics-card heading. --state colours the dot,
   the pill and the edge marks: colour means state only. */
.panel {
  --state: var(--color-success);
  position: relative;
  background: rgb(0 0 0 / 0.72);
  border: 1px solid var(--color-edge);
  border-radius: 12px;
  box-shadow: 0 6px 20px -14px rgb(0 0 0 / 0.9);
  color: var(--color-text);
  font-size: 12px;
  line-height: 1.3;
}
.panel::before,
.panel::after {
  content: "";
  position: absolute;
  left: max(10px, 12%);
  right: max(10px, 12%);
  height: 2px;
  background: var(--color-gray-light);
}
.panel::before { top: -1px; border-radius: 0 0 2px 2px; }
.panel::after { bottom: -1px; border-radius: 2px 2px 0 0; }
.panel--idle,
.panel--unknown { --state: var(--color-gray-light); }
.panel--downed { --state: var(--color-warning); border-color: rgb(250 104 0 / 0.7); animation: pulse 1.2s ease-in-out infinite; }
.panel--dead { --state: var(--color-danger); border-color: rgb(220 53 69 / 0.7); }
.panel--downed::before, .panel--downed::after,
.panel--dead::before, .panel--dead::after { background: var(--state); }
@keyframes pulse {
  50% { box-shadow: 0 0 0 2px rgb(250 104 0 / 0.5), 0 0 18px rgb(250 104 0 / 0.35); }
}
@media (prefers-reduced-motion: reduce) {
  .panel--downed { animation: none; box-shadow: 0 0 0 2px rgb(250 104 0 / 0.5); }
}

.panel__head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 10px 7px;
  border-bottom: 1px solid var(--color-edge-faint);
}
.dot {
  background: var(--state);
  box-shadow: 0 0 8px 1px color-mix(in srgb, var(--state) 60%, transparent);
}
.panel__title {
  font-family: var(--orbitron);
  font-size: 11px;
  letter-spacing: 0.2em;
  text-transform: uppercase;
  color: var(--color-lifted);
}
.spacer { flex: 1; }
.panel__time {
  font-family: var(--orbitron);
  font-size: 11px;
  font-weight: 600;
  color: var(--color-lifted);
  font-variant-numeric: tabular-nums;
}
.pill {
  min-width: 58px;
  padding: 1px 7px;
  font-family: var(--orbitron);
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.14em;
  text-align: center;
  text-transform: uppercase;
  color: var(--state);
  border: 1px solid color-mix(in srgb, var(--state) 55%, transparent);
  background: color-mix(in srgb, var(--state) 14%, transparent);
  border-radius: 5px;
}
.panel__idle {
  margin: 0;
  padding: 8px 10px 9px;
  color: var(--color-text-dim);
}
.panel__body {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 10px 10px;
}

.stats {
  display: flex;
  gap: 12px;
  font-variant-numeric: tabular-nums;
}
.stat {
  display: inline-flex;
  align-items: baseline;
  gap: 4px;
  font-weight: 600;
  color: var(--color-lifted);
  white-space: nowrap;
}
.stat .fa-icon { color: var(--color-gray-light); font-size: 11px; }
/* Room for three digits, so the readings after it keep their place. */
.stat__pulse { min-width: 3ch; text-align: right; }
.stat--dim { font-weight: 400; color: var(--color-text); }
.stat--warn, .stat--warn .fa-icon { color: var(--color-warning); font-weight: 700; }
.unit { font-size: 10px; font-weight: 400; color: var(--color-text-dim); }

/* Fleetyards progress bar, slim. */
.bar {
  display: grid;
  grid-template-columns: 50px 1fr 24px;
  align-items: center;
  gap: 8px;
  --fill: var(--color-success);
}
.bar--warn { --fill: var(--color-warning); }
.bar--bad { --fill: var(--color-danger); }
.bar--shield { --fill: var(--color-primary); }
.bar__label {
  font-family: var(--orbitron);
  font-size: 9.5px;
  letter-spacing: 0.16em;
  text-transform: uppercase;
  color: var(--color-text-dim);
}
.bar__track {
  height: 8px;
  background: var(--color-gray-darker);
  border-radius: 4px;
  box-shadow: inset 0 1px 2px rgb(0 0 0 / 0.4);
  overflow: hidden;
}
.bar__fill {
  display: block;
  height: 100%;
  background: var(--fill);
  border-radius: 4px;
  transition: width 0.25s linear;
}
.bar__value {
  text-align: right;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  color: var(--color-lifted);
}

.alert {
  display: flex;
  gap: 10px;
  margin: 0;
  padding: 3px 7px;
  font-weight: 600;
  color: var(--color-warning);
  background: rgb(250 104 0 / 0.1);
  border: 1px solid rgb(250 104 0 / 0.4);
  border-radius: 5px;
}
.ship {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 2px;
  padding-top: 7px;
  border-top: 1px solid var(--color-edge-faint);
  font-family: var(--orbitron);
  font-size: 10.5px;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--color-lifted);
  white-space: nowrap;
  min-width: 0;
}
.ship .fa-icon { color: var(--color-gray-light); }
.ship__name { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.fire {
  flex: none;
  /* Taller than the ship name: must not move the panel when it appears. */
  margin: -3px 0 -3px auto;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 1px 7px;
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.14em;
  color: #f0838e;
  border: 1px solid rgb(220 53 69 / 0.6);
  background: rgb(220 53 69 / 0.18);
  border-radius: 5px;
  animation: fire 0.8s ease-in-out infinite;
}
.ship .fire .fa-icon { color: var(--color-danger); }
@keyframes fire { 50% { background: rgb(220 53 69 / 0.35); } }
@media (prefers-reduced-motion: reduce) { .fire { animation: none; } }
</style>
