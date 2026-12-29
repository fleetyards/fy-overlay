<script setup lang="ts">
// The vitals HUD window (src-tauri/src/vitals.rs): the player's own health,
// oxygen and condition, and the hull and shields of their ship. Click-through
// while locked; the HUD hotkey or tray → "Move vitals HUD" unlocks it. Unlocked,
// it can be dragged and pulled at its corners, or moved and sized from the
// keyboard without a cursor.
import { computed, onMounted, onUnmounted, ref, shallowRef, useTemplateRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { faBurst, faDroplet, faHeartPulse, faMinus, faPlus, faTemperatureHalf, faTowerBroadcast, faUtensils } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./components/FaIcon.vue";
import HudBeacon from "./components/HudBeacon.vue";
import HudGauge from "./components/HudGauge.vue";
import HudEvent from "./components/HudEvent.vue";
import HudGuide from "./components/HudGuide.vue";
import HudSquad from "./components/HudSquad.vue";
import { level, shieldLevel, shipLabel } from "./lib/ship";
import { elapsed as since, remaining, type Place, type SquadStatus } from "./lib/squad";
import "./hud.css";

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
  /** Only on this HUD, never sent to the squad. */
  jump: { destination: Place | null; started: string; arrives: string | null } | null;
  place: string | null;
}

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
};

const latest = shallowRef<Vitals | null>(null);
const locked = ref(true);
const v = computed(() => (!locked.value && !latest.value?.live ? EXAMPLE : latest.value));
const now = ref(Date.now());
const unlisten: UnlistenFn[] = [];
let timer = 0;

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
    "not-enabled": "Telemetry is off in the game",
    passphrase: "Telemetry passphrase missing or wrong",
    error: "Telemetry stream lost, reconnecting…",
    menu: "In the menu",
  } as Record<string, string>)[r ?? ""] ?? "Waiting for telemetry…";
});

// Only said when something is wrong.
const condition = computed(() => {
  const c = v.value?.condition;
  return c === "downed" ? { text: "Downed", level: "warn" } : c === "dead" ? { text: "Dead", level: "bad" } : null;
});
const elapsed = computed(() => since(v.value?.since, now.value));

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

// The hit light blinks while hits land: hold the warning 5 s after the last one.
const underFire = computed(() => {
  const at = v.value?.ship?.lastHit;
  return !!at && now.value - new Date(at).getTime() < 5000;
});

// The end-caps say at a glance whether the player or their ship is in trouble.
const trouble = computed(() => {
  const s = v.value;
  if (!s || waiting.value) return "";
  const levels = [level(health.value), level(oxygen.value), level(s.ship?.hull ?? null), shieldLevel(s.ship?.shields ?? null), condition.value?.level];
  if (underFire.value || levels.includes("bad")) return "bad";
  return airless.value || (s.radiation ?? 0) > 0 || levels.includes("warn") ? "warn" : "";
});

const squad = shallowRef<SquadStatus | null>(null);

// Size, 1 being the HUD's own; the window follows it.
const scale = ref(1);
const STEP = 0.05;
const resizeBy = async (by: number) => (scale.value = await invoke<number>("vitals_set_scale", { scale: scale.value + by }));
const resetSize = async () => (scale.value = await invoke<number>("vitals_set_scale", { scale: 1 }));

// Pulled at a corner, the HUD follows the cursor; the opposite corner stays put.
const CORNERS = [
  { name: "tl", left: true, top: true },
  { name: "tr", left: false, top: true },
  { name: "bl", left: true, top: false },
  { name: "br", left: false, top: false },
];
function pull(e: PointerEvent, { left, top }: (typeof CORNERS)[number]) {
  if (e.button !== 0) return;
  e.preventDefault();
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  // One step at a time: each takes the cursor from where it is by then.
  let steps: Promise<unknown> = invoke("vitals_pull_start", { left, top });
  let queued = false;
  const follow = (m: PointerEvent) => {
    // Locked by the hotkey meanwhile, the corner is gone and so is its release.
    if (!m.buttons) return stop();
    if (queued) return;
    queued = true;
    steps = steps.then(async () => {
      queued = false;
      scale.value = await invoke<number>("vitals_pull");
    });
  };
  const stop = () => {
    window.removeEventListener("pointermove", follow);
    window.removeEventListener("pointerup", stop);
    window.removeEventListener("pointercancel", stop);
    steps.then(() => invoke("vitals_pull_end"));
  };
  window.addEventListener("pointermove", follow);
  window.addEventListener("pointerup", stop);
  window.addEventListener("pointercancel", stop);
}

// Unlocked by the hotkey, the HUD has the keyboard but no cursor in game.
const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
function onKey(e: KeyboardEvent) {
  if (locked.value || e.ctrlKey || e.altKey || e.metaKey) return;
  const arrow = ARROWS[e.key];
  if (arrow) {
    const step = e.shiftKey ? 50 : 10;
    invoke("vitals_nudge", { dx: arrow[0] * step, dy: arrow[1] * step });
  } else if (e.key === "+" || e.key === "=" || e.code === "NumpadAdd") resizeBy(STEP);
  else if (e.key === "-" || e.code === "NumpadSubtract") resizeBy(-STEP);
  else if (e.key === "0" || e.code === "Numpad0") resetSize();
  else if (e.key === "Enter" || e.key === "Escape") invoke("vitals_lock");
  else return;
  e.preventDefault();
}
function onWheel(e: WheelEvent) {
  if (locked.value || !e.deltaY) return;
  e.preventDefault();
  resizeBy(e.deltaY < 0 ? STEP : -STEP);
}

// The window is as tall as this page's content. It grows upwards, or downwards
// in the upper half of the screen; what comes and goes is on the growing side.
const hud = useTemplateRef<HTMLElement>("hud");
const fromTop = ref(false);
const resize = new ResizeObserver(() => {
  if (hud.value) invoke("vitals_fit", { height: hud.value.offsetHeight });
});

function drag(e: MouseEvent) {
  if (!locked.value && e.button === 0 && !(e.target as HTMLElement).closest("button, .hud__corner")) getCurrentWindow().startDragging();
}

onMounted(async () => {
  document.documentElement.classList.add("hud");
  unlisten.push(await listen<Vitals>("vitals", (e) => (latest.value = e.payload)));
  unlisten.push(await listen<boolean>("vitals-locked", (e) => (locked.value = e.payload)));
  unlisten.push(await listen<SquadStatus>("squad-status", (e) => (squad.value = e.payload)));
  unlisten.push(await listen<boolean>("vitals-from-top", (e) => (fromTop.value = e.payload)));
  unlisten.push(await listen<number>("vitals-scale", (e) => (scale.value = e.payload)));
  window.addEventListener("keydown", onKey);
  window.addEventListener("wheel", onWheel, { passive: false });
  scale.value = await invoke<number>("vitals_scale");
  squad.value = await invoke<SquadStatus>("squad_status");
  latest.value = await invoke<Vitals>("vitals_snapshot");
  locked.value = await invoke<boolean>("vitals_locked");
  fromTop.value = await invoke<boolean>("vitals_from_top");
  if (hud.value) resize.observe(hud.value);
  timer = window.setInterval(() => (now.value = Date.now()), 1000);
});
onUnmounted(() => {
  unlisten.forEach((u) => u());
  window.removeEventListener("keydown", onKey);
  window.removeEventListener("wheel", onWheel);
  clearInterval(timer);
  resize.disconnect();
});
</script>

<template>
  <div ref="hud" class="hud" :class="{ 'hud--unlocked': !locked, 'hud--from-top': fromTop }" @mousedown="drag">
    <div v-if="!locked" class="hud__move">
      <div class="hud__bar">
        <span class="hud__size">
          <span class="caps">Size</span>
          <button class="hud__step" title="Smaller (−)" :disabled="scale <= 0.6" @click="resizeBy(-STEP)"><FaIcon :icon="faMinus" /></button>
          <button class="hud__pct" title="Own size (0)" @click="resetSize">{{ Math.round(scale * 100) }}%</button>
          <button class="hud__step" title="Bigger (+)" :disabled="scale >= 2" @click="resizeBy(STEP)"><FaIcon :icon="faPlus" /></button>
        </span>
        <button class="hud__done caps" @click="invoke('vitals_lock')">Done</button>
      </div>
      <p class="hud__keys">Drag it, or pull a corner to size it. Keys: arrows, + and −, Enter when done</p>
    </div>
    <template v-if="!locked">
      <div v-for="c in CORNERS" :key="c.name" class="hud__corner" :class="`hud__corner--${c.name}`" title="Pull to size" @pointerdown="pull($event, c)" />
    </template>

    <div class="plate" :class="trouble && `plate--${trouble}`">
      <HudEvent v-if="squad" :squad="squad" :now="now" />
      <HudSquad v-if="squad" :squad="squad" :now="now" />
      <HudBeacon v-if="!waiting" :now="now" />
      <HudGuide v-if="!waiting" :now="now" />

      <p v-if="waiting" class="own own--idle">{{ waiting }}</p>
      <div v-else-if="v" class="own">
        <!-- What comes and goes is above what stays, so nothing below it moves; from the top, the other way round. -->
        <p v-if="condition" class="condition" :class="`is-${condition.level}`" role="status">{{ condition.text }} <span>{{ elapsed }}</span></p>
        <p v-if="airless || (v.radiation ?? 0) > 0" class="alerts is-warn">
          <span v-if="airless">No breathable air</span>
          <span v-if="(v.radiation ?? 0) > 0">Radiation {{ v.radiation?.toFixed(2) }}</span>
        </p>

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

        <div class="pair">
          <HudGauge label="Health" side="left" :value="health" :level="level(health)" />
          <HudGauge label="Oxygen" side="right" :value="oxygen" :level="level(oxygen)" />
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
    </div>
  </div>
</template>

<style scoped>
.hud {
  /* Holds on to the edge the window grows away from, also before it has grown. */
  position: absolute;
  inset: auto 0 0;
  display: flex;
  flex-direction: column;
  padding: 1px;
  border: 1px dashed transparent;
  border-radius: 13px;
}
.hud--from-top { inset: 0 0 auto; flex-direction: column-reverse; }
.hud--unlocked { border-color: var(--hud-ink); background: rgb(18 20 23 / 0.5); cursor: move; }
/* No see-through windows on this desktop: square, and no black gap around the frame. */
.opaque .hud { border-radius: 0; background: rgb(18 20 23); }
.opaque .plate { border-radius: 0; }
.hud p { margin: 0; }

.hud__move { display: grid; gap: 4px; padding: 7px 18px; }
.hud__corner { position: absolute; z-index: 1; width: 18px; height: 18px; touch-action: none; }
.hud__corner::after { content: ""; position: absolute; inset: -1px; border: 0 solid var(--hud-ink); }
.hud__corner:hover::after { border-color: var(--hud-bar); }
.hud__corner--tl { top: 0; left: 0; cursor: nwse-resize; }
.hud__corner--tr { top: 0; right: 0; cursor: nesw-resize; }
.hud__corner--bl { bottom: 0; left: 0; cursor: nesw-resize; }
.hud__corner--br { right: 0; bottom: 0; cursor: nwse-resize; }
.hud__corner--tl::after { border-width: 3px 0 0 3px; border-top-left-radius: 13px; }
.hud__corner--tr::after { border-width: 3px 3px 0 0; border-top-right-radius: 13px; }
.hud__corner--bl::after { border-width: 0 0 3px 3px; border-bottom-left-radius: 13px; }
.hud__corner--br::after { border-width: 0 3px 3px 0; border-bottom-right-radius: 13px; }
.opaque .hud__corner::after { border-radius: 0; }
.hud__bar { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.hud__keys { font-size: 11px; line-height: 13px; color: var(--hud-dim); }
.hud__size { display: flex; align-items: center; gap: 2px; }
.hud__size .caps { margin-right: 8px; }
.hud__step,
.hud__pct { height: 26px; padding: 0 7px; font: inherit; font-size: 12px; color: var(--hud-ink); background: rgb(122 130 136 / 0.2); border: 0; border-radius: 6px; cursor: pointer; }
.hud__pct { min-width: 46px; font-variant-numeric: tabular-nums; }
.hud__step:hover:not(:disabled),
.hud__pct:hover { background: rgb(122 130 136 / 0.35); }
.hud__step:disabled { opacity: 0.4; cursor: default; }
.hud__step .fa-icon { font-size: 10px; }
.hud__done { padding: 6px 12px; color: #fff; background: #3071a9; border: 0; border-radius: 8px; cursor: pointer; }
.hud__done:hover { background: #245682; }
.hud__done:focus-visible,
.hud__step:focus-visible,
.hud__pct:focus-visible { outline: 2px solid var(--hud-ink); }

.plate {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 16px 14px 15px;
  background: rgb(18 20 23 / 0.84);
  border: 1px solid rgb(122 130 136 / 0.45);
  border-radius: 12px;
}
.hud--from-top .plate { flex-direction: column-reverse; }
.plate::before,
.plate::after {
  content: "";
  position: absolute;
  inset: -1px 12% auto;
  height: 3px;
  background: var(--hud-cap);
  border-radius: 0 0 3px 3px;
}
.plate::after { inset: auto 12% -1px; border-radius: 3px 3px 0 0; }
.plate--warn::before,
.plate--warn::after { background: var(--hud-warn); }
.plate--bad::before,
.plate--bad::after { background: var(--hud-bad); }

.own { display: flex; flex-direction: column; gap: 12px; }
.hud--from-top .own { flex-direction: column-reverse; }
.vessel { display: grid; gap: 12px; }
.own--idle { font-size: 13px; line-height: 17px; text-align: center; color: var(--hud-dim); }

.condition { font-family: var(--hud-display); font-size: 24px; text-align: center; white-space: nowrap; }
.condition.is-warn { animation: hud-breathe 1.4s ease-in-out infinite; }
.condition span { color: var(--hud-ink); }
.alerts { display: flex; justify-content: center; gap: 14px; font-size: 13px; line-height: 17px; white-space: nowrap; }

.jump { display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; }
.jump__line { display: flex; gap: 10px; align-items: baseline; justify-content: space-between; line-height: 17px; white-space: nowrap; }
.jump__name { min-width: 0; overflow: hidden; font-size: 14px; text-overflow: ellipsis; }
.jump__left { flex: none; font-family: var(--hud-display); font-size: 14px; }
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
