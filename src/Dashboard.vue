<script setup lang="ts">
// The dashboard (src-tauri/src/dashboard.rs): flight, ship, quantum travel,
// weapons, the player and where they are. A page of the main window, or a window
// of its own that can fill a second screen.
import { computed, defineAsyncComponent, nextTick, onMounted, onUnmounted, ref, shallowRef, useTemplateRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { faArrowUpRightFromSquare, faCompress, faExpand, faHandPeace, faPlus, faSliders, faThumbtack, faTriangleExclamation, faCrosshairs } from "@fortawesome/free-solid-svg-icons";
import DashBar from "./components/DashBar.vue";
import HealthRing from "./components/HealthRing.vue";
import FaIcon from "./components/FaIcon.vue";
import FleetContracts from "./components/FleetContracts.vue";
import GameContracts from "./components/GameContracts.vue";
import HeartTrace from "./components/HeartTrace.vue";
import PanelBoard, { type PanelState } from "./components/PanelBoard.vue";
import WarpField from "./components/WarpField.vue";
import logo from "./assets/logo.png";
import { FOOT_TILES, PANELS, PRESETS, TILES, VIEWS, isUntouched, presetBoard, readBoard, startBoard, type Board, type PanelId, type Preset } from "./lib/board";
import { useContracts } from "./lib/contracts";
import { edge as edgeShape } from "./lib/edge";
import { popOut, useLive } from "./lib/live";
import { SCENES, sampleFleets, sampleSnapshot, type Scene } from "./lib/sample";
import { DASHBOARD_SCREEN, loadScreens, type Screen } from "./lib/screens";
import { level, pulseLevel, shieldLevel, shipLabel, worse } from "./lib/ship";
import {
  connection,
  connectionHint,
  distance,
  enumLabel,
  fraction,
  share,
  weaponLabel,
  type BodyPart,
  type DashboardSnapshot,
} from "./lib/telemetry";
import { look } from "./lib/theme";

const props = defineProps<{ /** In the main window. */ page?: boolean }>();

// three.js is large, and only the holograms need it.
const ShipHolo = defineAsyncComponent(() => import("./components/ShipHolo.vue"));
const BodyHolo = defineAsyncComponent(() => import("./components/BodyHolo.vue"));

const snap = useLive<DashboardSnapshot>("dashboard", "dashboard", "dashboard_snapshot");
const onTop = ref(false);

const LAYOUT = "fy-overlay.dashboard";
const stored = () => {
  try {
    return localStorage.getItem(LAYOUT);
  } catch {
    return null;
  }
};
const board = ref<Board>(readBoard(stored()));
watch(
  board,
  (b) => {
    try {
      localStorage.setItem(LAYOUT, JSON.stringify(b));
    } catch {
      /* then it lasts until the window closes */
    }
  },
  { deep: true },
);
const editing = ref(false);
/** What the example data is of while customizing: the panels stand where they do in game. */
const scene = ref<Scene>("ship");
let before = "";
function edit() {
  before = JSON.stringify(board.value);
  scene.value = snap.value?.sections.actor && !snap.value.sections.vehicle?.state ? "foot" : "ship";
  now.value = Date.now();
  editing.value = true;
  void findScreens();
}
function cancelEdit() {
  board.value = readBoard(before);
  editing.value = false;
}
// The screen the dashboard fills, kept for the next time it opens; null: a window.
const screens = ref<Screen[]>([]);
const fullScreen = ref<string | null>(null);
const screenError = ref<string | null>(null);
const screenName = (s: Screen, i: number) => `${s.edge ? "Xeneon Edge" : `Screen ${i + 1}`} · ${s.width}×${s.height}${s.primary ? ", main" : ""}`;
const findScreens = async () => (screens.value = await loadScreens());
async function fill(screen: string | null) {
  screenError.value = null;
  try {
    fullScreen.value = await invoke<string | null>("dashboard_full_screen", { screen });
  } catch (e) {
    screenError.value = String(e);
    return;
  }
  keepScreen(fullScreen.value);
}
function keepScreen(screen: string | null) {
  try {
    if (screen) localStorage.setItem(DASHBOARD_SCREEN, screen);
    else localStorage.removeItem(DASHBOARD_SCREEN);
  } catch {
    /* then it lasts until the window closes */
  }
}
async function moveOut() {
  screenError.value = null;
  try {
    await popOut("dashboard");
  } catch (e) {
    screenError.value = String(e);
  }
}
// A connected Xeneon Edge is offered until the player answers or has a layout or screen of their own.
const OFFER = "fy-overlay.dashboard-edge-declined";
const offer = ref<Preset | null>(null);
async function offerEdge() {
  try {
    if ([LAYOUT, DASHBOARD_SCREEN, OFFER].some((key) => localStorage.getItem(key) !== null)) return;
  } catch {
    return; // The answer couldn't be kept either.
  }
  await findScreens();
  const shape = screens.value.find((s) => s.edge)?.edge;
  offer.value = PRESETS.find((p) => p.shape === shape)?.id ?? null;
}
function declineEdge() {
  offer.value = null;
  try {
    localStorage.setItem(OFFER, "1");
  } catch {
    /* then it asks again next time */
  }
  startOnEdge();
}
// Once they arrange it themselves, there is nothing left to offer.
watch([board, fullScreen], () => (offer.value = null), { deep: true });

/** On an Edge, a layout nobody arranged becomes the one for that screen. As long as there is an offer to answer, that comes first. */
function startOnEdge() {
  if (!edgeShape.value || editing.value || !isUntouched(board.value)) return;
  try {
    if (![LAYOUT, OFFER].some((key) => localStorage.getItem(key) !== null)) return;
  } catch {
    return;
  }
  board.value = startBoard(edgeShape.value);
}
watch(edgeShape, startOnEdge, { immediate: true });

/** The preset's layout; full screen on a screen of its shape if there is one. */
async function applyPreset(id: Preset) {
  const shape = PRESETS.find((p) => p.id === id)!.shape;
  await findScreens();
  const edge = screens.value.find((s) => s.edge === shape);
  board.value = presetBoard(id);
  if (props.page) {
    if (!edge) return;
    // The dashboard's own window reads both when it opens.
    keepScreen(edge.id);
    await nextTick();
    await moveOut();
  } else if (edge && fullScreen.value !== edge.id) await fill(edge.id);
}

/** How high the customize bar is: the panels are placed as if it weren't there. */
const bar = useTemplateRef<HTMLElement>("bar");
const barHeight = ref(0);
const barWatcher = new ResizeObserver(() => (barHeight.value = bar.value?.getBoundingClientRect().height ?? 0));
watch(bar, (el) => {
  barWatcher.disconnect();
  barHeight.value = el?.getBoundingClientRect().height ?? 0;
  if (el) barWatcher.observe(el);
}, { flush: "post" });

/** The ones of the other scene are offered there: here, they wouldn't show up. */
const hidden = computed(() => PANELS.filter((p) => (panels.value[p.id].shown || panels.value[p.id].missing) && board.value.cells.some((c) => c.id === p.id && c.hidden)));
function showPanel(id: PanelId) {
  board.value.cells = board.value.cells.map((c) => (c.id === id ? { ...c, hidden: false } : c));
}
function toggleTile(label: string) {
  const off = board.value.tilesOff;
  board.value.tilesOff = off.includes(label) ? off.filter((t) => t !== label) : [...off, label];
}
/** Whether the player wants to see this in the panel. */
const on = (id: PanelId, item: string) => !board.value.cells.find((c) => c.id === id)?.off.includes(item);

// The one panel that asks Fleetyards for something, so only while it is there.
const { contracts, problem: contractsProblem, now: contractsAt } = useContracts(computed(() => !board.value.cells.find((c) => c.id === "fleet-contracts")?.hidden));
const jobs = computed(() => (editing.value ? sampleFleets() : (contracts.value?.fleets ?? [])).filter((f) => (on("fleet-contracts", "Yours") && f.mine.length) || (on("fleet-contracts", "Open") && f.open.length)));

const ownShip = computed(() => snap.value?.sections.vehicle?.state?.class_name);
const ownOutfit = computed(() => JSON.stringify(snap.value?.outfit ?? []));
const sample = computed(() => (editing.value ? sampleSnapshot(scene.value, { ship: ownShip.value, outfit: JSON.parse(ownOutfit.value) }) : null));
/** The game's data, or the example while customizing. */
const shownData = computed(() => sample.value ?? snap.value);

const state = computed(() => (sample.value ? { label: "Example data", tone: "neutral" } : connection(snap.value?.status)));
const hint = computed(() => connectionHint(snap.value?.status));
const vehicle = computed(() => shownData.value?.sections.vehicle?.state);
const actor = computed(() => shownData.value?.sections.actor);
const weapons = computed(() => shownData.value?.sections.weapons);
const debug = computed(() => shownData.value?.sections.game?.debug);

interface KnownShip { slug: string; name: string; image: string | null }
const ship = shallowRef<KnownShip | null>(null);
watch(
  () => vehicle.value?.class_name,
  async (className) => {
    if (!className) return;
    ship.value = null;
    const found = await invoke<KnownShip | null>("holo_ship", { className }).catch(() => null);
    if (vehicle.value?.class_name === className) ship.value = found;
  },
);

const landed = computed(() => !!vehicle.value?.flight?.state?.is_landed);
const views = shallowRef<Record<string, string>>({});
const wantsViews = computed(() => VIEWS.some((v) => board.value.cells.some((c) => c.id === v.id && !c.hidden)));
watch([ship, landed, wantsViews], async ([now, onGear, wanted], [before]) => {
  if (now?.slug !== before?.slug) views.value = {};
  if (!now || !wanted) return;
  const found = await invoke<Record<string, string>>("holo_views", { slug: now.slug, landed: onGear }).catch(() => null);
  if (found && ship.value?.slug === now.slug && landed.value === onGear) views.value = found;
});
/** Out of a ship: no flight to show, so the player is the subject. */
const onFoot = computed(() => !!actor.value && !vehicle.value);
const STANCES: Record<string, string> = { ON_FOOT: "On foot", EVA: "EVA", SEATED: "Seated" };
const stance = computed(() => STANCES[actor.value?.state?.locomotion?.replace("ACTOR_LOCOMOTION_STATE_", "") ?? ""] ?? null);

const holoView = computed(() => board.value.cells.find((c) => c.id === "holo")?.view ?? null);
const spins = (id: PanelId) => board.value.cells.find((c) => c.id === id)?.spin ?? false;
const instruments = computed(() => vehicle.value?.flight?.instruments);

const waiting = computed(() => {
  if (actor.value || vehicle.value) return null;
  return snap.value?.status.state === "connected" ? "Waiting for you to enter the game." : "Your flight shows up here once you're in game.";
});

const place = computed(() => {
  const l = actor.value?.state?.location;
  const names = (l?.hierarchy ?? []).map((p) => p.display_name).filter(Boolean);
  return { name: names.at(-1) ?? "Unknown", path: names.slice(0, -1).join(" › "), steps: names.slice(0, -1), jurisdiction: l?.jurisdiction?.display_name, armistice: !!l?.armistice_zone };
});

const fixed = (v: number | undefined, digits = 0) => (typeof v === "number" ? v.toFixed(digits) : "–");

/** The player's own readings, where the flight's would be. `warn` when one needs a look. */
const footTiles = computed(() => {
  const v = actor.value?.vitals;
  const env = actor.value?.environment;
  const pulse = v?.heart_rate;
  const body = v?.body_temperature?.current;
  const outside = env?.external_temperature;
  const radiation = env?.ambient_radiation_rate;
  return [
    { label: "Pulse", value: pulse ? fixed(pulse) : "–", unit: "bpm", warn: !!pulseLevel(pulse ?? null) },
    { label: "Body", value: fixed(body, 1), unit: "°C", warn: body !== undefined && (body < 35 || body > 38.5) },
    { label: "Outside", value: fixed(outside), unit: "°C", warn: !!env && !env.breathable_atmosphere },
    { label: "Gravity", value: fixed(v?.gravity, 2), unit: "g", warn: false },
    { label: "Radiation", value: fixed(radiation, 2), unit: "", warn: (radiation ?? 0) > 0 },
    { label: "Stance", value: stance.value ?? "–", unit: "", warn: false },
  ].filter((t) => !board.value.tilesOff.includes(t.label));
});

const tiles = computed(() => {
  const i = instruments.value;
  if (!i) return onFoot.value ? footTiles.value : [];
  const altitude = distance(i.altitude) ?? { value: "–", unit: "" };
  return [
    { label: "Speed", value: fixed(i.speed), unit: "m/s" },
    { label: "Altitude", ...altitude },
    { label: "Vertical", value: fixed(i.vertical_speed_indicator), unit: "m/s" },
    { label: "Heading", value: `${fixed(i.heading)}°`, unit: "" },
    { label: "G-force", value: fixed(i.g_meter?.current, 1), unit: "g" },
    { label: "Mode", value: enumLabel(vehicle.value?.master_mode?.mode, "VEHICLE_MASTER_MODE") ?? "–", unit: "" },
  ].filter((t) => !board.value.tilesOff.includes(t.label));
});

/** A bar if the value is a share, else the number as the game sends it. */
function amount(label: string, v: number | undefined) {
  const value = fraction(v);
  return { label, value, text: value === null && typeof v === "number" ? v.toFixed(0) : null, level: shieldLevel(value) };
}
const fuel = computed(() => {
  const i = instruments.value;
  if (!i) return [];
  const bars = [amount("Hydrogen", i.hydrogen_fuel)];
  if (i.quantum_fuel !== undefined) bars.push(amount("Quantum fuel", i.quantum_fuel));
  if (i.boost) bars.push({ ...amount("Boost", i.boost.reserves), level: i.boost.critical ? "bad" : "" });
  return bars;
});
const fuelShown = computed(() => fuel.value.filter((b) => on("fuel", b.label)));

const LIGHTS: Record<string, string> = {
  pwr: "Power", wpn: "Weapons", thr: "Thrusters", shld: "Shields", cool: "Coolers",
  qdrv: "Quantum drive", radr: "Radar", prox: "Proximity", hit: "Hit", misl: "Missile",
};
const warnings = computed(() =>
  Object.entries(vehicle.value?.annunciators ?? {})
    .map(([key, value]) => ({ key, label: LIGHTS[key] ?? key, major: value.includes("_MAJOR_"), minor: value.includes("_MINOR_") }))
    .filter((l) => l.major || l.minor),
);
const systems = computed(() =>
  Object.entries(vehicle.value?.power ?? {}).map(([key, on]) => ({ key, on, label: key[0].toUpperCase() + key.slice(1).replace(/_/g, " ") })),
);
const condition = computed(() => {
  const f = vehicle.value?.flight?.state;
  return f ? (f.is_landed ? "Landed" : "In flight") : null;
});
const parts = computed(() => {
  const v = vehicle.value;
  return [
    { label: "Gear", value: enumLabel(v?.flight?.state?.gear, "VEHICLE_COMPONENT_DEPLOYMENT_STATE") },
    { label: "Doors", value: enumLabel(v?.doors?.open_state, "DOOR_OPEN_STATE") },
    { label: "Lights", value: v?.lights_enabled ? "On" : "Off" },
  ].filter((r) => r.value && on("ship", r.label));
});

const quantum = computed(() => {
  const q = vehicle.value?.quantum_travel;
  if (!q) return null;
  const left = q.eta_seconds === undefined ? null : Math.max(0, Math.round(q.eta_seconds));
  const d = distance(q.remaining_distance_m);
  return {
    state: enumLabel(q.state, "QUANTUM_TRAVEL_STATE") ?? "–",
    destination: q.destination?.display_name || null,
    eta: left === null ? "–" : `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`,
    distance: d ? `${d.value} ${d.unit}` : "–",
    spool: fraction(q.spool_ratio),
    calibration: fraction(q.calibration_ratio),
  };
});

/** The running jump: 0–1 of the way, by distance if the game sends it, else by time. */
const jump = computed(() => {
  const start = shownData.value?.jump;
  const q = vehicle.value?.quantum_travel;
  if (!start || !q || q.state !== "QUANTUM_TRAVEL_STATE_TRAVELING") return null;
  const left =
    start.distanceM > 0 && q.remaining_distance_m !== undefined
      ? q.remaining_distance_m / start.distanceM
      : start.etaSeconds > 0 && q.eta_seconds !== undefined
        ? q.eta_seconds / start.etaSeconds
        : null;
  return { done: left === null ? null : Math.min(1, Math.max(0, 1 - left)) };
});

// Health leads, as a ring. Oxygen comes next, as it runs out first; food and water are small.
const health = computed(() => {
  const v = actor.value?.vitals;
  if (!v || !on("you", "Health")) return null;
  const value = share(v.health);
  return { value, level: level(value) };
});
const vitals = computed(() => {
  const v = actor.value?.vitals;
  if (!v) return [];
  return [
    { label: "Oxygen", value: share(v.oxygen), small: false },
    { label: "Food", value: share(v.hunger), small: true },
    { label: "Water", value: share(v.thirst), small: true },
  ]
    .filter((b) => on("you", b.label))
    .map((b) => ({ ...b, level: level(b.value) }));
});
/** On foot, outside, in air that can't be breathed: the suit's oxygen is all there is. */
const noAir = computed(() => onFoot.value && on("you", "Oxygen") && !!actor.value?.environment && !actor.value.environment.breathable_atmosphere);
const contract = computed(() => actor.value?.state?.tracked_contract?.details);
const accepted = computed(() => (shownData.value?.missions ?? []).filter((m) => m.state === "active").length);
const contractsShown = computed(() => !!contract.value || (on("contract", "Other contracts") && accepted.value > 0) || (on("contract", "Finished") && (shownData.value?.missions ?? []).some((m) => m.state !== "active")));

/** A clock for the contract's time left, only while there is one. */
const now = ref(Date.now());
let clock: ReturnType<typeof setInterval> | undefined;
watch(
  () => !!contract.value?.ends_at_unix_ms || !!shownData.value?.injuries?.length,
  (ticking) => {
    clearInterval(clock);
    if (ticking) clock = setInterval(() => (now.value = Date.now()), 1000);
  },
  { immediate: true },
);
const timeLeft = computed(() => {
  const at = contract.value?.ends_at_unix_ms;
  if (!at) return null;
  const s = Math.max(0, Math.floor((at - now.value) / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h ? `${h} h ${m} min` : `${m}:${String(s % 60).padStart(2, "0")}`;
});

const PART_NAMES: Record<BodyPart, string> = {
  head: "Head", torso: "Torso", left_arm: "Left arm", right_arm: "Right arm", left_leg: "Left leg", right_leg: "Right leg",
};
/** Worst first; "3 min ago" from the clock below. */
const injuries = computed(() => {
  const order = { severe: 0, moderate: 1, minor: 2 };
  return [...(shownData.value?.injuries ?? [])]
    .sort((a, b) => order[a.severity] - order[b.severity])
    .map((i) => {
      const min = Math.max(0, Math.floor((now.value - new Date(i.at).getTime()) / 60_000));
      return {
        ...i,
        name: PART_NAMES[i.part],
        severityLabel: i.severity[0].toUpperCase() + i.severity.slice(1),
        ago: min < 1 ? "just now" : min < 60 ? `${min} min ago` : `${Math.floor(min / 60)} h ago`,
        bad: i.severity === "severe",
      };
    });
});
const dead = computed(() => {
  const h = actor.value?.vitals?.health;
  return !!h && h.max > 0 && h.current <= 0;
});
const intoxication = computed(() => actor.value?.vitals?.intoxication_level ?? 0);

const heart = computed(() => {
  const v = actor.value?.vitals;
  const health = share(v?.health);
  const bpm = v?.heart_rate || null;
  return v ? { bpm, health, level: worse(level(health), pulseLevel(bpm)) } : null;
});

const performance = computed(() => {
  const d = debug.value;
  if (!d) return [];
  return [
    { label: "FPS", value: d.fps.toFixed(0) },
    { label: "Frame time", value: `${d.frame_time_ms.toFixed(1)} ms` },
    d.server && { label: "Server FPS", value: d.server.fps.toFixed(0) },
    d.network && { label: "Ping", value: `${d.network.ping_ms.toFixed(0)} ms` },
    d.network && { label: "Packet loss", value: `${d.network.packet_loss_percent.toFixed(1)} %` },
    d.vram && { label: "Video memory", value: `${(d.vram.used_mb / 1024).toFixed(1)} of ${(d.vram.budget_mb / 1024).toFixed(1)} GB` },
  ].filter((r) => !!r);
});
const performanceShown = computed(() => performance.value.filter((r) => on("performance", r.label)));

const panels = computed<Record<PanelId, PanelState>>(() => ({
  ...(Object.fromEntries(VIEWS.map((v) => [v.id, { shown: !!vehicle.value && !!views.value[v.view], missing: editing.value && !!vehicle.value, meta: ship.value?.name }])) as Record<(typeof VIEWS)[number]["id"], PanelState>),
  holo: { shown: !!vehicle.value && !!ship.value, missing: editing.value && !!vehicle.value, meta: ship.value?.name },
  ship: { shown: !!vehicle.value, meta: condition.value },
  power: { shown: systems.value.length > 0 },
  weapons: { shown: !!(vehicle.value && (weapons.value?.weapons.length || weapons.value?.countermeasures.length)), meta: weapons.value?.preset_name },
  // The jump has the quantum travel's values in its own place.
  quantum: { shown: !!quantum.value && !jump.value, keep: !!jump.value, meta: quantum.value?.state },
  fuel: { shown: fuel.value.length > 0 },
  pulse: { shown: !!heart.value },
  body: { shown: onFoot.value, meta: dead.value ? "Dead" : injuries.value.length ? `${injuries.value.length} injured` : "Unhurt" },
  you: {
    shown: !!actor.value,
    // On foot the pulse has the top row and a panel of its own.
    meta: onFoot.value ? stance.value : actor.value?.vitals ? `${Math.round(actor.value.vitals.heart_rate)} bpm` : null,
  },
  location: { shown: !!actor.value },
  contract: { shown: contractsShown.value, meta: accepted.value > 1 ? `${accepted.value} accepted` : contract.value?.giver_name },
  "fleet-contracts": { shown: jobs.value.length > 0 || (!editing.value && !!contractsProblem.value), missing: editing.value, meta: jobs.value.length === 1 ? jobs.value[0].name : null },
  performance: { shown: performance.value.length > 0 },
}));

async function toggleTop() {
  onTop.value = !onTop.value;
  await getCurrentWindow().setAlwaysOnTop(onTop.value);
}

onMounted(async () => {
  if (props.page) return offerEdge();
  document.documentElement.classList.add("dashboard");
  // Back on the screen it filled last time, if that is still connected.
  let saved: string | null = null;
  try {
    saved = localStorage.getItem(DASHBOARD_SCREEN);
  } catch {
    /* none */
  }
  if (saved) {
    await findScreens();
    if (screens.value.some((s) => s.id === saved)) await fill(saved);
  } else await offerEdge();
});
onUnmounted(() => {
  clearInterval(clock);
  barWatcher.disconnect();
});
</script>

<template>
  <!-- The main window itself only takes the look's lettering. -->
  <div class="board" :class="{ 'board--jump': jump, 'board--fit': !board.free }" :style="{ '--bar': `${barHeight}px` }" :data-shape="page ? look.shape : undefined">
    <Transition name="fade">
      <div v-if="jump" class="board__stars"><WarpField /></div>
    </Transition>
    <header class="board__head">
      <img v-if="!page" :src="logo" alt="" />
      <h1>{{ vehicle ? shipLabel(vehicle.class_name) : actor ? (stance === "EVA" ? "EVA" : "On foot") : "Dashboard" }}</h1>
      <span v-if="actor" class="board__place" :title="place.path">{{ place.name }}</span>
      <span class="board__spacer" />
      <span class="status" :class="`status--${state.tone}`">{{ state.label }}</span>
      <button class="btn btn--xs" :class="{ active: editing }" :aria-pressed="editing" title="Customize the dashboard" @click="editing ? (editing = false) : edit()">
        <FaIcon :icon="faSliders" />
      </button>
      <button v-if="page" class="btn btn--xs" title="Open in a window of its own, for a second screen" aria-label="Open in a window of its own" @click="moveOut">
        <FaIcon :icon="faArrowUpRightFromSquare" />
      </button>
      <button v-if="!page" class="btn btn--xs" :class="{ active: !!fullScreen }" :aria-pressed="!!fullScreen" :title="fullScreen ? 'Leave full screen' : 'Full screen'" @click="fill(fullScreen ? null : 'current')">
        <FaIcon :icon="fullScreen ? faCompress : faExpand" />
      </button>
      <button v-if="!page" class="btn btn--xs" :class="{ active: onTop }" :aria-pressed="onTop" title="Always on top" @click="toggleTop">
        <FaIcon :icon="faThumbtack" />
      </button>
    </header>

    <component :is="page ? 'div' : 'main'" class="board__body" data-scroll>
      <section v-if="offer && !editing" class="offer" aria-label="Xeneon Edge">
        <p>Xeneon Edge found. Use it for the dashboard? It fills that screen, with the panels laid out for it.</p>
        <button class="btn btn--xs active" @click="applyPreset(offer)">Use it</button>
        <button class="btn btn--xs" @click="declineEdge">No thanks</button>
      </section>
      <p v-if="screenError && !editing" class="warn" role="alert">{{ screenError }}</p>

      <div v-if="hint && !editing" class="notice" role="status"><FaIcon :icon="faTriangleExclamation" class="notice__icon" /> {{ hint }}</div>
      <p v-else-if="waiting && !editing" class="board__empty">{{ waiting }}</p>

      <div v-if="tiles.length" class="hero" :style="{ '--tiles': tiles.length, '--tiles-narrow': Math.min(3, tiles.length) }">
        <div v-for="(t, i) in tiles" :key="t.label" class="tile" :class="{ 'tile--primary': i === 0, 'tile--warn': 'warn' in t && t.warn }">
          <div class="tile__label">{{ t.label }}</div>
          <div class="tile__value">{{ t.value }} <span v-if="t.unit" class="unit">{{ t.unit }}</span></div>
        </div>
      </div>

      <section v-if="jump && quantum" class="jump" aria-label="Quantum travel">
        <div class="jump__label">Quantum travel to</div>
        <div class="jump__name">{{ quantum.destination ?? "Unknown destination" }}</div>
        <div class="jump__eta">{{ quantum.eta }}</div>
        <div
          v-if="jump.done !== null"
          class="jump__track"
          role="progressbar"
          aria-label="Way covered"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-valuenow="Math.round(jump.done * 100)"
        >
          <div class="jump__fill" :style="{ width: `${jump.done * 100}%` }" />
        </div>
        <div class="jump__foot">
          <span>{{ jump.done === null ? "" : `${Math.floor(jump.done * 100)} %` }}</span><span>{{ quantum.distance }} to go</span>
        </div>
      </section>

      <PanelBoard v-model="board.cells" :panels="panels" :editing="editing" :fit="!board.free">
        <template #holo>
          <template v-if="ship && vehicle">
            <div class="stage">
              <ShipHolo
                v-bind="ship"
                :landed="landed"
                :view="holoView"
                :spin="spins('holo')"
                :hull="level(fraction(vehicle.health))"
                :shields="fraction(vehicle.shields?.level)"
                :hit="/_M(AJ|IN)OR_/.test(vehicle.annunciators?.hit ?? '')"
              />
            </div>
          </template>
        </template>
        <template #body>
          <div v-if="actor" class="stage stage--body"><BodyHolo :spin="spins('body')" :health="level(share(actor.vitals?.health))" :dead="dead" :injuries="shownData?.injuries ?? []" :outfit="shownData?.outfit ?? []" /></div>
        </template>
        <template v-for="v in VIEWS" :key="v.id" #[v.id]>
          <img class="picture" :src="views[v.view]" :alt="`${ship?.name}, ${v.title.toLowerCase()}`" draggable="false" />
        </template>
        <template #ship>
          <template v-if="vehicle">
            <DashBar v-if="on('ship', 'Hull')" label="Hull" :value="fraction(vehicle.health)" :level="level(fraction(vehicle.health))" />
            <DashBar v-if="vehicle.shields && on('ship', 'Shields')" label="Shields" :value="fraction(vehicle.shields.level)" :level="shieldLevel(fraction(vehicle.shields.level))" />
            <div v-if="(vehicle.shields?.faces.length ?? 0) > 1 && on('ship', 'Shield sides')" class="faces slot-more" title="Each side of the shields">
              <DashBar v-for="(f, i) in vehicle.shields!.faces" :key="i" :label="`${i + 1}`" :value="fraction(f)" :level="shieldLevel(fraction(f))" />
            </div>
            <div v-if="warnings.length && on('ship', 'Warnings')" class="chips">
              <span v-for="w in warnings" :key="w.key" class="chip" :class="w.major ? 'chip--bad' : 'chip--warn'">{{ w.label }}</span>
            </div>
            <div v-if="parts.length" class="list slot-cols slot-more">
              <div v-for="r in parts" :key="r.label" class="row"><span class="row__label">{{ r.label }}</span><span class="row__value">{{ r.value }}</span></div>
            </div>
          </template>
        </template>
        <template #power>
          <div class="chips">
            <span v-for="s in systems" :key="s.key" class="chip" :class="s.on ? 'chip--on' : 'chip--off'">{{ s.label }}{{ s.on ? "" : " off" }}</span>
          </div>
        </template>
        <template #weapons>
          <template v-if="weapons">
            <div class="list">
              <div v-for="(w, i) in on('weapons', 'Guns') ? weapons.weapons : []" :key="i" class="row">
                <span class="row__name">{{ weaponLabel(w.name) }}</span>
                <span class="row__value" :class="{ dim: !w.ready_to_fire }">{{ !w.is_powered ? "No power" : w.ready_to_fire ? "Ready" : "Not ready" }}</span>
              </div>
              <div v-for="c in on('weapons', 'Countermeasures') ? weapons.countermeasures : []" :key="c.type" class="row">
                <span class="row__name">{{ enumLabel(c.type, "COUNTERMEASURE_TYPE") ?? "Countermeasures" }}</span><span class="row__value">{{ c.amount }}</span>
              </div>
            </div>
          </template>
        </template>
        <template #quantum>
          <template v-if="quantum">
            <p class="lead">{{ quantum.destination ?? "No destination" }}</p>
            <template v-if="quantum.destination">
              <div v-if="on('quantum', 'Arrival in') || on('quantum', 'Distance')" class="list slot-few">
                <div v-if="on('quantum', 'Arrival in')" class="row"><span class="row__label">Arrival in</span><span class="row__value">{{ quantum.eta }}</span></div>
                <div v-if="on('quantum', 'Distance')" class="row"><span class="row__label">Distance</span><span class="row__value">{{ quantum.distance }}</span></div>
              </div>
              <div class="pair">
                <DashBar v-if="on('quantum', 'Spool')" label="Spool" :value="quantum.spool" />
                <DashBar v-if="on('quantum', 'Calibration')" label="Calibration" :value="quantum.calibration" />
              </div>
            </template>
          </template>
        </template>
        <template #pulse>
          <HeartTrace v-if="heart" v-bind="heart" />
        </template>
        <template #fuel>
          <DashBar v-for="b in fuelShown" :key="b.label" v-bind="b" />
        </template>
        <template #you>
          <template v-if="actor">
            <div v-if="health || vitals.length" class="vitals">
              <HealthRing v-if="health" v-bind="health" :dead="dead" />
              <div v-if="vitals.length" class="vitals__bars">
                <DashBar v-for="b in vitals" :key="b.label" v-bind="b" />
              </div>
            </div>
            <p v-if="noAir" class="sub warn">The air outside is not breathable.</p>
            <div v-if="on('you', 'Injuries')" class="injuries" :class="{ 'slot-large': !injuries.length }">
              <span class="row__label">Injuries</span>
              <p v-if="!injuries.length" class="sub">{{ dead ? "–" : "None noted since the game or the overlay started." }}</p>
              <div v-for="i in injuries" :key="i.part" class="injury" :class="i.bad ? 'injury--bad' : 'injury--warn'">
                <span class="injury__part">{{ i.name }}</span>
                <span class="injury__what">{{ i.severityLabel }} · tier {{ i.tier }}</span>
                <span class="injury__ago">{{ i.ago }}</span>
              </div>
            </div>
            <div v-if="on('you', 'Outside') || on('you', 'Intoxication') || on('you', 'Crime stat')" class="list slot-more">
              <!-- On foot the top row says it. -->
              <div v-if="actor.environment && !onFoot && on('you', 'Outside')" class="row">
                <span class="row__label">Outside</span>
                <span class="row__value">{{ actor.environment.external_temperature.toFixed(0) }} °C, {{ actor.environment.breathable_atmosphere ? "breathable" : "no air" }}</span>
              </div>
              <div v-if="intoxication > 0 && on('you', 'Intoxication')" class="row"><span class="row__label">Intoxication</span><span class="row__value warn">{{ intoxication }}</span></div>
              <div v-if="on('you', 'Crime stat')" class="row"><span class="row__label">Crime stat</span><span class="row__value">{{ actor.state?.crime_stat ?? 0 }}</span></div>
            </div>
          </template>
        </template>
        <template #location>
          <div>
            <p class="lead">{{ place.name }}</p>
            <ol v-if="place.steps.length && on('location', 'Path')" class="steps" aria-label="Where it is">
              <li v-for="(s, i) in place.steps" :key="i">{{ s }}</li>
            </ol>
          </div>
          <div v-if="on('location', 'Armistice zone')" class="chips">
            <span v-if="place.armistice" class="chip chip--on"><FaIcon :icon="faHandPeace" /> Armistice zone</span>
            <span v-else class="chip chip--warn"><FaIcon :icon="faCrosshairs" /> Weapons free</span>
          </div>
          <div v-if="place.jurisdiction && on('location', 'Jurisdiction')" class="list">
            <div class="row"><span class="row__label">Jurisdiction</span><span class="row__value">{{ place.jurisdiction }}</span></div>
          </div>
        </template>
        <template #contract>
          <GameContracts :missions="shownData?.missions ?? []" :tracked="contract" :time-left="timeLeft" :on="(item) => on('contract', item)" />
        </template>
        <template #fleet-contracts>
          <FleetContracts :fleets="jobs" :mine="on('fleet-contracts', 'Yours')" :open="on('fleet-contracts', 'Open')" :problem="editing ? null : contractsProblem" :now="editing ? now : contractsAt" />
        </template>
        <template #performance>
          <div class="list slot-few">
            <div v-for="r in performanceShown" :key="r.label" class="row"><span class="row__label">{{ r.label }}</span><span class="row__value">{{ r.value }}</span></div>
          </div>
        </template>
      </PanelBoard>
    </component>

    <!-- Under the panels, so it doesn't push them away from their place. -->
    <section v-if="editing" ref="bar" class="edit" aria-label="Customize the dashboard">
      <div class="edit__line">
        <span class="row__label">Example</span>
        <button v-for="s in SCENES" :key="s.id" class="chip" :class="scene === s.id ? 'chip--on' : 'chip--off'" :aria-pressed="scene === s.id" @click="scene = s.id">{{ s.title }}</button>
        <p class="edit__help">The panels stand as they do in game. Both share one layout: check the other after a change. Drag a panel to move it, pull its corner to size it. In a narrow window, only the height can change.</p>
        <button class="btn btn--xs" @click="board = startBoard(edgeShape)">Reset</button>
        <button class="btn btn--xs" @click="cancelEdit">Cancel</button>
        <button class="btn btn--xs active" @click="editing = false">Done</button>
      </div>
      <div class="edit__line">
        <span class="row__label">Top row</span>
        <button v-for="t in scene === 'ship' ? TILES : FOOT_TILES" :key="t" class="chip" :class="board.tilesOff.includes(t) ? 'chip--off' : 'chip--on'" :aria-pressed="!board.tilesOff.includes(t)" @click="toggleTile(t)">{{ t }}</button>
      </div>
      <div class="edit__line">
        <span class="row__label">Height</span>
        <button class="chip" :class="board.free ? 'chip--off' : 'chip--on'" :aria-pressed="!board.free" title="The panels share the height of the screen: a third, half or all of it, so nothing has to scroll" @click="board.free = !board.free">Fit to screen</button>
        <span class="row__label edit__next">Presets</span>
        <button v-for="p in PRESETS" :key="p.id" class="chip" @click="applyPreset(p.id)">{{ p.title }}</button>
        <span class="edit__help">Lays the panels out for the CORSAIR Xeneon Edge, and fills it if it's connected.</span>
      </div>
      <div v-if="!page && (screens.length > 1 || fullScreen)" class="edit__line">
        <span class="row__label">Screen</span>
        <button class="chip" :class="fullScreen ? 'chip--off' : 'chip--on'" :aria-pressed="!fullScreen" @click="fill(null)">Window</button>
        <button v-for="(s, i) in screens" :key="s.id" class="chip" :class="fullScreen === s.id ? 'chip--on' : 'chip--off'" :aria-pressed="fullScreen === s.id" @click="fill(s.id)">{{ screenName(s, i) }}</button>
      </div>
      <p v-if="screenError" class="edit__help warn" role="alert">{{ screenError }}</p>
      <div v-if="hidden.length" class="edit__line">
        <span class="row__label">Hidden</span>
        <button v-for="p in hidden" :key="p.id" class="chip" :title="`Show ${p.title}`" @click="showPanel(p.id)"><FaIcon :icon="faPlus" /> {{ p.title }}</button>
      </div>
    </section>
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
.board { position: relative; display: flex; flex-direction: column; height: 100%; color: var(--color-text); background: var(--color-background); }
.board p { margin: 0; }
.board__stars { position: absolute; top: 0; left: 0; right: 0; height: min(560px, 100%); }
.board__head,
.board__body { position: relative; }
.board__head { display: flex; align-items: center; gap: 12px; padding: 12px 21px; }
.fade-enter-active,
.fade-leave-active { transition: opacity 0.6s ease; }
.fade-enter-from,
.fade-leave-to { opacity: 0; }
.board__head img { width: 30px; height: 30px; }
.board__head h1 { flex: none; margin: 0; font-family: var(--display); font-size: 1.125rem; letter-spacing: 0.08em; white-space: nowrap; color: var(--color-strong); }
.board__place { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--color-text-dim); }
.board__spacer { flex: 1; }
.board__body { container-type: inline-size; display: block; flex: 1; min-height: 0; padding: 9px 13px 21px 21px; overflow-y: auto; scrollbar-gutter: stable; border-top: 0; }
.board--jump .tile { background: color-mix(in srgb, var(--color-gray-black) 70%, transparent); }
.board__empty { padding: 60px 0; text-align: center; color: var(--color-text-dim); }

.hero { grid-template-columns: repeat(var(--tiles), 1fr); margin-bottom: 21px; }
@container (max-width: 858px) { .hero { grid-template-columns: repeat(var(--tiles-narrow), 1fr); } }

.edit { position: relative; display: grid; flex: none; gap: 8px; max-height: 45%; padding: 12px 21px; overflow-y: auto; background: var(--color-surface); border-top: 1px solid color-mix(in srgb, var(--color-primary) 50%, transparent); }
.edit__line { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
.edit__line .row__label { min-width: 72px; }
.edit__line .edit__next { min-width: 0; margin-left: 16px; }
.edit__help { flex: 1; min-width: 220px; font-size: 0.8125rem; color: var(--color-text-dim); }
.edit__help.warn { margin: 0; color: var(--color-warning-text); }
button.chip { font: inherit; font-size: 0.75rem; cursor: pointer; }

/* Fit to the screen: the panels get what the rest leaves. */
.board--fit .board__body { display: flex; flex-direction: column; }
.board--fit .board__body > :not(.cells) { flex: none; }
.board--fit .jump { display: grid; grid-template-columns: minmax(0, auto) auto minmax(120px, 1fr); column-gap: 24px; align-items: center; padding: 12px 21px; text-align: left; }
.board--fit .jump__label { align-self: end; }
.board--fit .jump__name { grid-row: 2; margin: 0; }
.board--fit .jump__eta { grid-area: 1 / 2 / span 2; margin: 0; }
.board--fit .jump__track { grid-area: 1 / 3; align-self: end; }
.board--fit .jump__foot { grid-area: 2 / 3; margin-top: 6px; }

/* The one thing on the page with a glow, in the middle of the stars. */
.jump {
  margin-bottom: 21px;
  padding: 21px;
  text-align: center;
  background: radial-gradient(ellipse at 50% 40%, color-mix(in srgb, var(--color-primary) 26%, transparent), color-mix(in srgb, var(--color-surface) 45%, transparent) 70%);
  border: 1px solid color-mix(in srgb, var(--color-primary-tint) 55%, transparent);
  border-radius: 12px;
  box-shadow: 0 0 42px -6px color-mix(in srgb, var(--color-primary) 60%, transparent), inset 0 0 36px -12px color-mix(in srgb, var(--color-primary-tint) 50%, transparent);
}
.jump__label { font-family: var(--display); font-size: 11px; letter-spacing: 0.18em; text-transform: uppercase; color: var(--color-primary-tint); }
.jump__name { margin-top: 4px; overflow: hidden; font-size: 1.125rem; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; color: var(--color-strong); }
.jump__eta {
  margin: 10px 0 18px;
  font-family: var(--display);
  font-size: 44px;
  font-weight: 700;
  line-height: 1;
  font-variant-numeric: tabular-nums;
  color: var(--color-strong);
  text-shadow: 0 0 24px color-mix(in srgb, var(--color-primary) 90%, transparent);
}
.jump__track { height: 10px; background: color-mix(in srgb, var(--color-primary-tint) 18%, transparent); border-radius: 5px; }
.jump__fill {
  height: 100%;
  min-width: 10px;
  background: linear-gradient(90deg, color-mix(in srgb, var(--color-primary) 35%, transparent), var(--color-primary) 60%, var(--color-strong));
  border-radius: 5px;
  box-shadow: 0 0 16px color-mix(in srgb, var(--color-primary) 90%, transparent);
  transition: width 0.15s linear;
}
.jump__foot { display: flex; justify-content: space-between; margin-top: 10px; font-size: 0.8125rem; font-weight: 600; font-variant-numeric: tabular-nums; color: var(--color-primary-tint); }

/* As high as the picture, or as large as fits a height the player chose. */
.picture { flex: 1 1 auto; width: 100%; min-height: 0; padding: 14px; object-fit: contain; }
.stage { flex: 1 1 240px; min-height: 0; }
.stage--body { flex-basis: 320px; }

.tile--warn .tile__value { color: var(--color-warning-text); }
.injuries { display: grid; gap: 6px; }
.injury { display: grid; grid-template-columns: 1fr auto; gap: 0 10px; padding: 7px 10px; font-size: 0.8125rem; border-left: 3px solid var(--tone); border-radius: 4px; background: color-mix(in srgb, var(--tone) 14%, transparent); }
.injury--warn { --tone: var(--color-warning); }
.injury--bad { --tone: var(--color-danger); }
.injury__part { font-weight: 600; color: var(--color-lifted); }
.injury__ago { color: var(--color-text-dim); }
.injury__what { color: var(--tone); }
.row__value.warn { color: var(--color-warning-text); }
.vitals { display: flex; flex-wrap: wrap; align-items: center; gap: 14px 20px; }
.vitals__bars { display: flex; flex: 1 1 140px; flex-direction: column; gap: 12px; min-width: 0; }
.sub.warn { margin: 0; color: var(--color-warning-text); }
.steps { display: flex; flex-wrap: wrap; gap: 2px 0; margin: 4px 0 0; padding: 0; list-style: none; font-size: 0.8125rem; color: var(--color-text-dim); }
.steps li + li::before { content: "›"; margin: 0 7px; color: var(--color-edge); }
.pair { display: contents; }
.faces { display: grid; grid-template-columns: repeat(auto-fit, minmax(56px, 1fr)); gap: 10px 18px; }
.lead { font-size: 0.9375rem; font-weight: 600; color: var(--color-lifted); }

.list .row:first-child { padding-top: 0; }
.list .row:last-child { padding-bottom: 0; border-bottom: 0; }
.row__name { min-width: 0; overflow: hidden; font-size: 13.5px; text-overflow: ellipsis; white-space: nowrap; }
.row__value.dim { color: var(--color-text-dim); }

.chips { display: flex; flex-wrap: wrap; gap: 6px; }
.chip { padding: 3px 8px; font-size: 0.75rem; white-space: nowrap; color: var(--color-lifted); background: var(--color-gray-black); border: 1px solid var(--color-edge-soft); border-radius: 4px; }
.chip--on { background: color-mix(in srgb, var(--color-primary) 20%, transparent); border-color: color-mix(in srgb, var(--color-primary) 40%, transparent); }
.chip--off { color: var(--color-text-dim); }
.chip--warn { color: var(--color-warning-text); background: color-mix(in srgb, var(--color-warning) 20%, transparent); border-color: color-mix(in srgb, var(--color-warning) 40%, transparent); }
.chip--bad { color: var(--color-danger-text); background: color-mix(in srgb, var(--color-danger) 20%, transparent); border-color: color-mix(in srgb, var(--color-danger) 40%, transparent); }

/* base/Pill */
.status { flex: none; padding: 6px 10px; font-size: 0.9375rem; line-height: 1; white-space: nowrap; border: 1px solid; border-radius: 4px; }
.status--success { color: var(--color-success-text); background: color-mix(in srgb, var(--color-success) 20%, transparent); border-color: color-mix(in srgb, var(--color-success) 40%, transparent); }
.status--warning { color: var(--color-warning-text); background: color-mix(in srgb, var(--color-warning) 20%, transparent); border-color: color-mix(in srgb, var(--color-warning) 40%, transparent); }
.status--danger { color: var(--color-danger-text); background: color-mix(in srgb, var(--color-danger) 20%, transparent); border-color: color-mix(in srgb, var(--color-danger) 40%, transparent); }
.status--neutral { color: var(--color-text); background: color-mix(in srgb, var(--color-gray-light) 18%, transparent); border-color: color-mix(in srgb, var(--color-gray-light) 40%, transparent); }

/* base/Alert, warning */
.offer { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-bottom: 21px; padding: 10px 14px; background: var(--color-field); border: 1px solid var(--color-edge); border-radius: 8px; }
.offer p { flex: 1 1 260px; margin: 0; }
.notice {
  position: relative;
  display: flex;
  gap: 14px;
  align-items: center;
  margin-bottom: 21px;
  padding: 12px 16px;
  line-height: 1.45;
  background: color-mix(in srgb, var(--color-gray-light) 12%, color-mix(in srgb, var(--color-surface) 55%, transparent));
  border: 1px solid color-mix(in srgb, var(--color-warning) 45%, transparent);
  border-radius: 10px;
}
.notice::before,
.notice::after { content: ""; position: absolute; left: max(10px, 12%); right: max(10px, 12%); height: 3px; background: var(--color-warning); }
.notice::before { top: -1px; border-radius: 0 0 3px 3px; }
.notice::after { bottom: -1px; border-radius: 3px 3px 0 0; }
.notice__icon { flex: none; font-size: 1.6em; color: var(--color-warning); }
</style>
