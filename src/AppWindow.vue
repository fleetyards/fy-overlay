<script setup lang="ts">
// The main window (src-tauri/src/window.rs): a tab for each live
// page and one for the settings, which have a list of their own. The quick search over the game is App.vue.
import { computed, defineAsyncComponent, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { faArrowsRotate, faCircleDown, faCompress, faExpand, faGamepad, faGear, faHeartPulse, faMagnifyingGlass, faPalette, faTowerBroadcast } from "@fortawesome/free-solid-svg-icons";
import Dashboard from "./Dashboard.vue";
import TelemetryDashboard from "./TelemetryDashboard.vue";
import logo from "./assets/logo.png";
import AppearancePanel from "./components/AppearancePanel.vue";
import BeaconsPanel from "./components/BeaconsPanel.vue";
import DuotoneGlyph from "./components/DuotoneGlyph.vue";
import EnemiesPanel from "./components/EnemiesPanel.vue";
import FaIcon from "./components/FaIcon.vue";
import GamePanel from "./components/GamePanel.vue";
import HotkeyRow from "./components/HotkeyRow.vue";
import HudPanel from "./components/HudPanel.vue";
import MarkersPanel from "./components/MarkersPanel.vue";
import PoppedOut from "./components/PoppedOut.vue";
import ScreenRow from "./components/ScreenRow.vue";
import SettingRow from "./components/SettingRow.vue";
import ShipPanel from "./components/ShipPanel.vue";
import SquadPanel from "./components/SquadPanel.vue";
import SyncPanel from "./components/SyncPanel.vue";
import TargetPanel from "./components/TargetPanel.vue";
import UpdatePanel from "./components/UpdatePanel.vue";
import { useBeacons } from "./lib/beacons";
import { CONTROLLER_GLYPH, FLEET_GLYPH, PLACE_GLYPHS, RADAR_GLYPH, SCANNERS_GLYPH, SHIP_GLYPH, TARGET_GLYPH } from "./lib/glyphs";
import { popOut, type LivePage } from "./lib/live";
import { openUrl } from "./lib/open";
import { dashboardHasOtherScreen } from "./lib/screens";
import { LINUX, type AppSettings } from "./lib/settings";
import { useSync } from "./lib/sync";
import { useUpdate } from "./lib/update";

// Only once it is opened: it brings all of three.js.
const MapWindow = defineAsyncComponent(() => import("./MapWindow.vue"));

// `short` is what the tab says; the page and the tooltip have the full name.
const TABS = [
  { id: "dashboard", title: "Dashboard", short: "Dash", icon: RADAR_GLYPH },
  { id: "ship", title: "Ship", short: "Ship", icon: SHIP_GLYPH },
  { id: "map", title: "Map", short: "Map", icon: PLACE_GLYPHS.planet },
  { id: "squad", title: "Squad", short: "Squad", icon: FLEET_GLYPH },
  { id: "beacons", title: "Beacons", short: "Beacons", icon: SCANNERS_GLYPH },
  { id: "markers", title: "Markers", short: "Markers", icon: PLACE_GLYPHS.point_of_interest },
  { id: "enemies", title: "Kill on sight", short: "KOS", icon: PLACE_GLYPHS.nav_point },
  { id: "targets", title: "Target info", short: "Targets", icon: TARGET_GLYPH },
] as const;
const SETTINGS = [
  { id: "sync", title: "Fleetyards sync", icon: faArrowsRotate },
  { id: "game", title: "Game connection", icon: faGamepad },
  { id: "hud", title: "Vitals HUD", icon: faHeartPulse },
  { id: "search", title: "Quick search", icon: faMagnifyingGlass },
  { id: "appearance", title: "Appearance", icon: faPalette },
  { id: "general", title: "General", icon: faGear },
  { id: "updates", title: "Updates", icon: faCircleDown },
  { id: "telemetry", title: "Telemetry", icon: faTowerBroadcast },
] as const;
type Setting = (typeof SETTINGS)[number]["id"];
type Page = (typeof TABS)[number]["id"] | Setting;
const PAGES: readonly { id: Page; title: string }[] = [...TABS, ...SETTINGS];
const isSetting = (id: Page): id is Setting => SETTINGS.some((p) => p.id === id);
/** These fill the window, with a heading of their own. */
const LIVE: readonly Page[] = ["dashboard", "map", "telemetry"] satisfies LivePage[];
const known = (id: string): Page => PAGES.find((p) => p.id === id)?.id ?? "dashboard";

const page = ref<Page>(known(location.hash.slice(1)));
const settings = ref<AppSettings | null>(null);
const error = ref<string | null>(null);
const { status: sync, game } = useSync();
/** The class of the ship the player is in, or was in last: they may look at a target on foot. */
const flown = ref<string | null>(null);
watch(() => sync.value?.telemetry.shipClass, (now) => (flown.value = now || flown.value), { immediate: true });
const update = useUpdate();
const { status: beacons } = useBeacons();
const content = ref<HTMLElement | null>(null);
const unlisten: UnlistenFn[] = [];
watch(page, () => content.value?.scrollTo(0, 0));

const title = computed(() => PAGES.find((p) => p.id === page.value)!.title);
// The pages in a window of their own; null until that is known.
const popouts = ref<string[] | null>(null);
const live = computed(() => LIVE.includes(page.value));
const full = computed(() => live.value || page.value === "ship");
const popped = computed(() => (popouts.value?.includes(page.value) ? (page.value as LivePage) : null));

// The settings open where they were left.
const setting = ref<Setting>("sync");
const inSettings = computed(() => isSetting(page.value));
watch(page, (id) => isSetting(id) && (setting.value = id), { immediate: true });

// What a page wants from the player, shown as a dot on its tab or in the list.
const waiting = computed<Partial<Record<Page, string>>>(() => {
  const s = sync.value;
  return {
    sync: s && (s.outdatedLogin || s.blocked || s.choices.length || s.suggestions.length) ? "needs a look" : undefined,
    beacons: beacons.value?.beacons.some((b) => !b.helping && !b.declined && b.helperCount < b.helpersWanted) ? "somebody needs help" : undefined,
    game: game.value.problem ? "not connected" : undefined,
    updates: update.value?.state === "ready" ? "update ready" : undefined,
  };
});

const settingsWaiting = computed(() => SETTINGS.map((p) => waiting.value[p.id] && `${p.title}: ${waiting.value[p.id]}`).filter(Boolean).join(", "));

// The whole window, tabs included. The dashboard's own window has one that remembers its screen.
const fullScreen = ref(false);
async function toggleFullScreen() {
  const w = getCurrentWindow();
  await w.setFullscreen(!(await w.isFullscreen()));
  fullScreen.value = await w.isFullscreen();
}
function onKey(e: KeyboardEvent) {
  if (e.key !== "F11" || e.repeat) return;
  e.preventDefault();
  void toggleFullScreen();
}

async function setStartup(on: boolean) {
  error.value = null;
  try {
    settings.value = await invoke<AppSettings>("app_set_startup", { on });
  } catch (e) {
    error.value = String(e);
  }
}

onMounted(async () => {
  document.documentElement.classList.add("app-window");
  window.addEventListener("keydown", onKey);
  // The desktop can change it too.
  unlisten.push(await getCurrentWindow().onResized(async () => (fullScreen.value = await getCurrentWindow().isFullscreen())));
  unlisten.push(await listen<string>("open-page", (e) => (page.value = known(e.payload))));
  unlisten.push(await listen<AppSettings>("settings", (e) => (settings.value = e.payload)));
  unlisten.push(await listen<string[]>("popouts", (e) => (popouts.value = e.payload)));
  // The game starts and the player wants the dashboard. A window of its own would cover this one, which has it too.
  unlisten.push(await listen("dashboard-with-game", async () => {
    if (await dashboardHasOtherScreen()) await popOut("dashboard", false).catch((e) => console.error("[dashboard]", e));
    else page.value = "dashboard";
  }));
  popouts.value = await invoke<string[]>("popouts");
  settings.value = await invoke<AppSettings>("app_settings");
});
onUnmounted(() => {
  window.removeEventListener("keydown", onKey);
  unlisten.forEach((u) => u());
});
</script>

<template>
  <div class="app" :class="{ 'app--settings': inSettings }">
    <nav class="tabs" aria-label="Pages">
      <div class="tabs__brand"><img :src="logo" alt="Fleetyards Overlay" /></div>
      <button v-for="p in TABS" :key="p.id" class="tab" :class="{ on: page === p.id }" :aria-current="page === p.id ? 'page' : undefined" :title="p.title" @click="page = p.id">
        <DuotoneGlyph :glyph="p.icon" class="tab__icon" /> {{ p.short }}
        <span v-if="waiting[p.id]" class="dot" role="img" :aria-label="waiting[p.id]" :title="waiting[p.id]" />
      </button>
      <!-- A page puts its heading here if there is room: src/Dashboard.vue. -->
      <div id="tab-tools" class="tabs__tools" />
      <button class="tab tab--settings" :class="{ on: inSettings }" :aria-current="inSettings || undefined" @click="inSettings || (page = setting)">
        <DuotoneGlyph :glyph="CONTROLLER_GLYPH" class="tab__icon" /> Settings
        <span v-if="settingsWaiting" class="dot" role="img" :aria-label="settingsWaiting" :title="settingsWaiting" />
      </button>
      <button class="tab tab--full" :aria-pressed="fullScreen" aria-label="Full screen" :title="fullScreen ? 'Leave full screen (F11)' : 'Full screen (F11)'" @click="toggleFullScreen">
        <FaIcon :icon="fullScreen ? faCompress : faExpand" />
      </button>
    </nav>

    <nav v-if="inSettings" class="nav" aria-label="Settings">
      <button v-for="p in SETTINGS" :key="p.id" class="nav__item" :class="{ on: page === p.id }" :aria-current="page === p.id ? 'page' : undefined" @click="page = p.id">
        <FaIcon :icon="p.icon" class="nav__icon" /> {{ p.title }}
        <span v-if="waiting[p.id]" class="dot" role="img" :aria-label="waiting[p.id]" :title="waiting[p.id]" />
      </button>
      <div class="nav__foot">Version {{ settings?.version }}</div>
    </nav>

    <main ref="content" class="content" :class="{ 'content--full': full && !popped, 'content--wide': !live && !inSettings }">
      <h1 v-if="!full || popped">{{ title }}</h1>
      <PoppedOut v-if="popped" :page="popped" :title="title" />
      <template v-else-if="live">
        <template v-if="popouts">
          <Dashboard v-if="page === 'dashboard'" page />
          <MapWindow v-else-if="page === 'map'" page />
          <TelemetryDashboard v-else />
        </template>
      </template>
      <SyncPanel v-else-if="page === 'sync'" @open-game="page = 'game'" />
      <ShipPanel v-else-if="page === 'ship'" @open-sync="page = 'sync'" />
      <SquadPanel v-else-if="page === 'squad'" @open-sync="page = 'sync'" />
      <BeaconsPanel v-else-if="page === 'beacons'" @open-sync="page = 'sync'" />
      <MarkersPanel v-else-if="page === 'markers'" @open-sync="page = 'sync'" />
      <EnemiesPanel v-else-if="page === 'enemies'" @open-sync="page = 'sync'" />
      <TargetPanel v-else-if="page === 'targets'" :flown="flown" :aboard="!!sync?.telemetry.shipClass" />
      <AppearancePanel v-else-if="page === 'appearance'" :account="sync?.account ?? null" @open-sync="page = 'sync'" />
      <GamePanel v-else-if="page === 'game'" :settings="settings" @saved="settings = $event" />
      <template v-else-if="settings">
        <HudPanel v-if="page === 'hud'" :settings="settings" @saved="settings = $event" />
        <UpdatePanel v-else-if="page === 'updates' && update" :settings="settings" :update="update" />
        <section v-else-if="page === 'search'">
          <p class="intro">Look up an item or ship while you play, and compare two side by side. Works offline too.</p>
          <HotkeyRow />
          <SettingRow title="In game" hint="Star Citizen has to run in borderless windowed mode, so the search can open on top">
            <button class="btn btn--xs" @click="invoke('search_open')">Open the search</button>
          </SettingRow>
        </section>
        <section v-else-if="page === 'general'">
          <SettingRow :title="LINUX ? 'Start when you sign in' : 'Start with Windows'" hint="Waits in the tray until you need it" :on="settings.startup" @change="setStartup" />
          <ScreenRow />
          <p v-if="error" class="warn" role="alert">{{ error }}</p>
          <SettingRow title="Help and bug reports" hint="Open source under the GPLv3">
            <button class="btn btn--xs" @click="openUrl('https://github.com/fleetyards/fy-overlay/issues')">Report a bug</button>
            <button class="btn btn--xs btn--bare" @click="openUrl('https://github.com/fleetyards/fy-overlay')">Source code</button>
          </SettingRow>
          <SettingRow v-if="LINUX" title="Quit" hint="Closing this window leaves the overlay running, also on desktops without a tray">
            <button class="btn btn--xs" @click="invoke('app_quit')">Quit the overlay</button>
          </SettingRow>
          <p class="sub legal">
            An unofficial Star Citizen fan project, not affiliated with the Cloud Imperium group of companies. Star Citizen®, Squadron 42®, Roberts
            Space Industries® and Cloud Imperium® are registered trademarks of Cloud Imperium Rights LLC.
          </p>
        </section>
      </template>
    </main>
  </div>
</template>

<style>
html.app-window body { background: var(--color-background); }
</style>

<style scoped>
.app {
  display: grid;
  grid-template: auto minmax(0, 1fr) / minmax(0, 1fr);
  height: 100%;
  background: var(--color-page);
}
.app--settings { grid-template-columns: 206px minmax(0, 1fr); }

.tabs {
  display: flex;
  grid-column: 1 / -1;
  align-items: stretch;
  height: 46px;
  padding: 0 10px;
  background: var(--color-nav);
  border-bottom: 1px solid var(--color-edge-faint);
}
.tabs__brand { display: flex; align-items: center; padding: 0 12px 0 4px; }
.tabs__brand img { width: 28px; height: 28px; }
.tab {
  position: relative;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 13px;
  font: inherit;
  font-size: 0.875rem;
  white-space: nowrap;
  color: var(--color-text);
  background: none;
  border: 0;
  cursor: pointer;
}
.tab:hover { background: color-mix(in srgb, var(--color-gray-light) 12%, transparent); }
.tab.on { color: var(--color-strong); }
.tab::after { content: ""; position: absolute; left: 8px; right: 8px; bottom: -1px; height: 3px; background: var(--color-primary); border-radius: 3px 3px 0 0; transform: scaleX(0); transition: transform 180ms ease; }
.tab.on::after { transform: none; }
@media (prefers-reduced-motion: reduce) { .tab::after { transition: none; } }
.tab:focus-visible { outline: 2px solid var(--color-primary); outline-offset: -3px; }
.tabs__tools { display: flex; flex: 1 1 0; min-width: 0; }
.tab__icon { font-size: 18px; }
.tab.on .tab__icon { color: var(--color-primary-tint); }
@media (max-width: 900px) {
  .tab { padding: 0 10px; }
  .tab__icon { display: none; }
}

.nav {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: 14px 10px 12px;
  background: var(--color-nav);
  border-right: 1px solid var(--color-edge-faint);
  overflow-y: auto;
}
.nav__item {
  display: flex;
  flex: none;
  align-items: center;
  gap: 11px;
  height: 36px;
  padding: 0 10px;
  font: inherit;
  font-size: 0.875rem;
  text-align: left;
  color: var(--color-text);
  background: none;
  border: 0;
  border-radius: 7px;
  cursor: pointer;
}
.nav__item:hover { background: color-mix(in srgb, var(--color-gray-light) 12%, transparent); }
.nav__item.on { background: color-mix(in srgb, var(--color-primary) 22%, transparent); color: var(--color-strong); }
.nav__item:focus-visible { outline: 2px solid var(--color-primary); outline-offset: -2px; }
.nav__icon { width: 16px; color: var(--color-gray-light); }
.nav__item.on .nav__icon { color: var(--color-primary-tint); }
.nav__item .dot { margin-left: auto; }
.nav__foot { margin-top: auto; padding: 12px 10px 0; font-size: 0.75rem; color: var(--color-text-dim); }
.dot { flex: none; width: 8px; height: 8px; border-radius: 50%; background: var(--color-warning); }

.content { display: block; padding: 26px 32px 32px; overflow-y: auto; border: 0; }
.content--full { padding: 0; overflow: hidden; }
.content:not(.content--full) > :deep(*) { max-width: 760px; }
/* The pages with a list of their own put it beside the rest. */
@media (min-width: 1200px) {
  .content--wide:not(.content--full) > :deep(*) { max-width: none; }
}
h1 { margin: 0 0 16px; font-family: var(--display); font-size: 1.25rem; font-weight: 600; color: var(--color-lifted); }
.legal { margin-top: 20px; max-width: 70ch; }
</style>
