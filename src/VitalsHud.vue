<script setup lang="ts">
// The vitals HUD window (src-tauri/src/vitals.rs): the player's own health,
// oxygen and condition, and the hull and shields of their ship. Health comes
// first: it is the one big value, oxygen and the ship are below it in size.
// The squad has a window of its own, SquadHud.vue, and so do the notifications,
// ToastHud.vue.
import { computed, onMounted, onUnmounted, shallowRef, useTemplateRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { faBurst, faDroplet, faHeartPulse, faTemperatureHalf, faTowerBroadcast, faUtensils } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./components/FaIcon.vue";
import HudBeacon from "./components/HudBeacon.vue";
import HudGauge from "./components/HudGauge.vue";
import HudGuide from "./components/HudGuide.vue";
import HudFrame from "./components/HudFrame.vue";
import { useHudWindow } from "./lib/hudWindow";
import { isUnderFire, level, shieldLevel, shipLabel } from "./lib/ship";
import { remaining, type SquadStatus } from "./lib/squad";
import type { Vitals, VitalsGauge as Gauge } from "./lib/vitals";
import "./hud.css";

// Shown while the HUD is moved without the game, so its size can be seen.
const EXAMPLE: Vitals = {
  live: true,
  reason: null,
  condition: "ok",
  since: null,
  health: { current: 100, max: 100 },
  oxygen: { current: 100, max: 100 },
  hunger: { current: 80, max: 100 },
  thirst: { current: 75, max: 100 },
  bodyTemperature: { current: 36.8, max: 60 },
  heartRate: 72,
  breathable: true,
  radiation: 0,
  ship: { className: "ANVL_Carrack", hull: 1, shields: 1, lastHit: null },
  jump: null,
  place: null,
  helmet: null,
  leftSeat: null,
};

const frame = useTemplateRef<{ root: HTMLElement | null }>("frame");
const hud = useHudWindow(computed(() => frame.value?.root), "vitals");
const { locked, now } = hud;

const latest = shallowRef<Vitals | null>(null);
const v = computed(() => (!locked.value && !latest.value?.live ? EXAMPLE : latest.value));
const unlisten: UnlistenFn[] = [];

const pct = (g: Gauge | null) => (g && g.max > 0 ? Math.max(0, Math.min(1, g.current / g.max)) : null);
const health = computed(() => pct(v.value?.health ?? null));
const oxygen = computed(() => pct(v.value?.oxygen ?? null));
const hunger = computed(() => pct(v.value?.hunger ?? null));
const thirst = computed(() => pct(v.value?.thirst ?? null));
const airless = computed(() => v.value?.breathable === false);
const temperature = computed(() => v.value?.bodyTemperature?.current ?? null);
const tempWarn = computed(() => temperature.value !== null && (temperature.value < 35 || temperature.value > 39));

const waiting = computed(() => {
  const r = v.value?.reason;
  if (v.value?.live) return null;
  return ({
    "no-game": "Star Citizen is not running",
    starting: "Star Citizen is loading",
    "not-enabled": "Telemetry is off in the game",
    passphrase: "Telemetry passphrase missing or wrong",
    error: "Telemetry stream lost, reconnecting…",
    menu: "In the menu",
  } as Record<string, string>)[r ?? ""] ?? "Waiting for telemetry…";
});

const shipName = computed(() => shipLabel(v.value?.ship?.className ?? ""));

const jump = computed(() => {
  const j = v.value?.jump;
  if (!j) return null;
  const arrives = j.arrives ? new Date(j.arrives).getTime() : null;
  const name = j.destination?.displayName ?? "Quantum travel";
  const left = remaining(arrives, now.value);
  if (arrives === null) return { name, left, done: null };
  const started = new Date(j.started).getTime();
  return {
    name,
    left,
    done: arrives > started ? Math.min(1, Math.max(0, (now.value - started) / (arrives - started))) : 1,
  };
});

const underFire = computed(() => isUnderFire(v.value?.ship?.lastHit, now.value));

// The end-caps say at a glance whether the player or their ship is in trouble.
const trouble = computed(() => {
  const s = v.value;
  if (!s || waiting.value) return "";
  const levels = [level(health.value), level(oxygen.value), level(s.ship?.hull ?? null), shieldLevel(s.ship?.shields ?? null)];
  if (s.condition === "dead" || underFire.value || levels.includes("bad")) return "bad";
  return s.condition === "downed" || airless.value || (s.radiation ?? 0) > 0 || levels.includes("warn") ? "warn" : "";
});

const squad = shallowRef<SquadStatus | null>(null);

onMounted(async () => {
  unlisten.push(await listen<Vitals>("vitals", (e) => (latest.value = e.payload)));
  unlisten.push(await listen<SquadStatus>("squad-status", (e) => (squad.value = e.payload)));
  squad.value = await invoke<SquadStatus>("squad_status");
  latest.value = await invoke<Vitals>("vitals_snapshot");
});
onUnmounted(() => unlisten.forEach((u) => u()));
</script>

<template>
  <HudFrame ref="frame" :hud="hud" title="Vitals" hint="Drag it, or pull a corner to size it. Keys: arrows, + and −, Tab for the next window, Enter when done" :level="trouble">
    <HudBeacon v-if="!waiting" :now="now" />
    <HudGuide v-if="!waiting" :now="now" />

    <p v-if="waiting" class="own own--idle">{{ waiting }}</p>
    <div v-else-if="v" class="own">
      <!-- What comes and goes is above what stays, so nothing below it moves; from the top, the other way round. -->
      <div v-if="jump" class="jump" title="Quantum travel">
        <div class="jump__line"><span class="jump__name">{{ jump.name }}</span><span class="jump__left">{{ jump.left }}</span></div>
        <div v-if="jump.done !== null" class="jump__track"><div class="jump__fill" :style="{ width: `${jump.done * 100}%` }" /></div>
      </div>
      <p v-if="v.place" class="place">{{ v.place }}</p>

      <div v-if="v.ship" class="vessel">
        <div class="ship">
          <span class="ship__name">{{ shipName }}</span>
          <span v-if="underFire" class="ship__fire is-bad" role="status"><FaIcon :icon="faBurst" /> Under fire</span>
        </div>
        <div class="pair">
          <HudGauge label="Hull" side="left" :value="v.ship.hull" :level="level(v.ship.hull)" />
          <HudGauge label="Shield" side="right" :value="v.ship.shields" :level="shieldLevel(v.ship.shields)" />
        </div>
      </div>

      <div class="body">
        <HudGauge label="Health" rank="main" :value="health" :level="level(health)" />
        <HudGauge label="Oxygen" rank="minor" :value="oxygen" :level="level(oxygen)" />
      </div>

      <div class="readings">
        <span :class="{ 'is-warn': (v.heartRate ?? 0) > 130 }" title="Heart rate"><FaIcon :icon="faHeartPulse" /> {{ Math.round(v.heartRate ?? 0) || "–" }}</span>
        <span :class="{ 'is-warn': tempWarn }" title="Body temperature"><FaIcon :icon="faTemperatureHalf" /> {{ temperature?.toFixed(1) ?? "–" }}°</span>
        <span :class="{ 'is-warn': hunger !== null && hunger <= 0.3 }" title="Food"><FaIcon :icon="faUtensils" /> {{ hunger === null ? "–" : Math.round(hunger * 100) }}</span>
        <span :class="{ 'is-warn': thirst !== null && thirst <= 0.3 }" title="Water"><FaIcon :icon="faDroplet" /> {{ thirst === null ? "–" : Math.round(thirst * 100) }}</span>
        <span class="readings__share" :class="{ on: squad?.sharing, waiting: squad?.link !== 'live' || !squad?.playing }" title="Your squad sees this">
          <FaIcon :icon="faTowerBroadcast" />
        </span>
      </div>
    </div>
  </HudFrame>
</template>

<style scoped>
.own { display: flex; flex-direction: column; gap: 14px; }
.hud--from-top .own { flex-direction: column-reverse; }
.own p { margin: 0; }
.vessel { display: grid; gap: 9px; }
.body { display: grid; gap: 8px; }
p.own { margin: 0; }
.own--idle { font-size: 13px; line-height: 17px; text-align: center; color: var(--hud-dim); }

.jump { display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; }
.jump__line { display: flex; gap: 10px; align-items: baseline; justify-content: space-between; line-height: 17px; white-space: nowrap; }
.jump__name { min-width: 0; overflow: hidden; font-size: 14px; text-overflow: ellipsis; }
.jump__left { flex: none; font-family: var(--display); font-size: 14px; }
.jump__track { height: 3px; overflow: hidden; background: var(--hud-off); border-radius: 2px; }
.jump__fill { height: 100%; background: var(--hud-bar); border-radius: 2px; transition: width 1s linear; }
@media (prefers-reduced-motion: reduce) { .jump__fill { transition: none; } }
.place { overflow: hidden; line-height: 17px; text-align: center; text-overflow: ellipsis; white-space: nowrap; color: var(--hud-dim); }

/* The name stays in the middle when "Under fire" comes up beside it, as long as both fit. */
.ship { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, auto) minmax(max-content, 1fr); align-items: center; line-height: 17px; white-space: nowrap; }
.ship__name { grid-column: 2; overflow: hidden; font-size: 14px; text-overflow: ellipsis; }
.ship__fire { grid-column: 3; padding-left: 8px; font-size: 12px; font-weight: 700; text-align: right; animation: hud-blink 0.8s ease-in-out infinite; }

.pair { position: relative; display: grid; grid-template-columns: 1fr 1fr; gap: 13px; }
.pair::before {
  content: "";
  position: absolute;
  inset: 0 auto 0 calc(50% - 1.5px);
  width: 3px;
  background: var(--hud-cap);
  border-radius: 2px;
}

/* Equal columns: a reading keeps its place whatever the others show. */
.readings { display: grid; grid-template-columns: 1fr 1.25fr 1fr 1fr 15px; line-height: 13px; white-space: nowrap; }
.readings .fa-icon { font-size: 11px; color: var(--hud-dim); }
.readings .is-warn .fa-icon { color: inherit; }
.readings__share { visibility: hidden; }
.readings__share.on { visibility: visible; }
.readings__share.on .fa-icon { color: var(--hud-bar); }
.readings__share.waiting { opacity: 0.45; }
</style>
