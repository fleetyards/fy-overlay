<script setup lang="ts">
// The main window (src-tauri/src/window.rs): one page per feature, sync and
// squads first. The quick search over the game is App.vue.
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { faArrowsRotate, faBullhorn, faCircleDown, faCrosshairs, faGamepad, faGear, faHeartPulse, faLocationDot, faMagnifyingGlass, faPalette, faUserGroup } from "@fortawesome/free-solid-svg-icons";
import logo from "./assets/logo.png";
import AppearancePanel from "./components/AppearancePanel.vue";
import BeaconsPanel from "./components/BeaconsPanel.vue";
import EnemiesPanel from "./components/EnemiesPanel.vue";
import FaIcon from "./components/FaIcon.vue";
import GamePanel from "./components/GamePanel.vue";
import HotkeyRow from "./components/HotkeyRow.vue";
import HudPanel from "./components/HudPanel.vue";
import MarkersPanel from "./components/MarkersPanel.vue";
import SettingRow from "./components/SettingRow.vue";
import SquadPanel from "./components/SquadPanel.vue";
import SyncPanel from "./components/SyncPanel.vue";
import UpdatePanel from "./components/UpdatePanel.vue";
import { useBeacons } from "./lib/beacons";
import { openUrl } from "./lib/open";
import { LINUX, type AppSettings } from "./lib/settings";
import { useSync } from "./lib/sync";
import { useUpdate } from "./lib/update";

const PAGES = [
  { id: "sync", title: "Fleetyards sync", icon: faArrowsRotate },
  { id: "squad", title: "Squad", icon: faUserGroup },
  { id: "beacons", title: "Beacons", icon: faBullhorn },
  { id: "markers", title: "Markers", icon: faLocationDot },
  { id: "enemies", title: "Kill on sight", icon: faCrosshairs },
  { id: "hud", title: "Vitals HUD", icon: faHeartPulse },
  { id: "game", title: "Game connection", icon: faGamepad },
  { id: "search", title: "Quick search", icon: faMagnifyingGlass },
  { id: "appearance", title: "Appearance", icon: faPalette },
  { id: "general", title: "General", icon: faGear },
  { id: "updates", title: "Updates", icon: faCircleDown },
] as const;
type Page = (typeof PAGES)[number]["id"];
const known = (id: string): Page => PAGES.find((p) => p.id === id)?.id ?? "sync";

const page = ref<Page>(known(location.hash.slice(1)));
const settings = ref<AppSettings | null>(null);
const error = ref<string | null>(null);
const { status: sync, game } = useSync();
const update = useUpdate();
const { status: beacons } = useBeacons();
const content = ref<HTMLElement | null>(null);
const unlisten: UnlistenFn[] = [];
watch(page, () => content.value?.scrollTo(0, 0));

// What a page wants from the player, shown as a dot in the navigation.
const waiting = computed<Partial<Record<Page, string>>>(() => {
  const s = sync.value;
  return {
    sync: s && (s.outdatedLogin || s.blocked || s.choices.length || s.suggestions.length) ? "needs a look" : undefined,
    beacons: beacons.value?.beacons.some((b) => !b.helping && !b.declined && b.helperCount < b.helpersWanted) ? "somebody needs help" : undefined,
    game: game.value.problem ? "not connected" : undefined,
    updates: update.value?.state === "ready" ? "update ready" : undefined,
  };
});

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
  unlisten.push(await listen<string>("open-page", (e) => (page.value = known(e.payload))));
  unlisten.push(await listen<AppSettings>("settings", (e) => (settings.value = e.payload)));
  settings.value = await invoke<AppSettings>("app_settings");
});
onUnmounted(() => unlisten.forEach((u) => u()));
</script>

<template>
  <div class="app">
    <nav class="nav" aria-label="Pages">
      <div class="nav__brand"><img :src="logo" alt="" /> Fleetyards <small>Overlay</small></div>
      <button v-for="p in PAGES" :key="p.id" class="nav__item" :class="{ on: page === p.id }" :aria-current="page === p.id ? 'page' : undefined" @click="page = p.id">
        <FaIcon :icon="p.icon" class="nav__icon" /> {{ p.title }}
        <span v-if="waiting[p.id]" class="nav__dot" role="img" :aria-label="waiting[p.id]" :title="waiting[p.id]" />
      </button>
      <div class="nav__foot">Version {{ settings?.version }}</div>
    </nav>

    <main ref="content" class="content">
      <h1>{{ PAGES.find((p) => p.id === page)?.title }}</h1>
      <SyncPanel v-if="page === 'sync'" @open-game="page = 'game'" />
      <SquadPanel v-else-if="page === 'squad'" @open-sync="page = 'sync'" />
      <BeaconsPanel v-else-if="page === 'beacons'" @open-sync="page = 'sync'" />
      <MarkersPanel v-else-if="page === 'markers'" />
      <EnemiesPanel v-else-if="page === 'enemies'" @open-sync="page = 'sync'" />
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
  grid-template-columns: 216px minmax(0, 1fr);
  height: 100%;
  background: var(--color-page);
}
.nav {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 16px 10px 14px;
  background: var(--color-nav);
  border-right: 1px solid var(--color-edge-faint);
  overflow-y: auto;
}
.nav__brand {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 0 8px 18px;
  font-family: var(--display);
  font-size: 0.8125rem;
  font-weight: 600;
  color: var(--color-lifted);
}
.nav__brand img { width: 28px; height: 28px; }
.nav__brand small { font-size: 0.6875rem; font-weight: 400; color: var(--color-text-dim); }
.nav__item {
  display: flex;
  align-items: center;
  gap: 11px;
  height: 38px;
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
.nav__dot { width: 8px; height: 8px; margin-left: auto; border-radius: 50%; background: var(--color-warning); }
.nav__foot { margin-top: auto; padding: 14px 10px 0; font-size: 0.75rem; color: var(--color-text-dim); }

.content { display: block; padding: 26px 32px 32px; overflow-y: auto; border: 0; }
.content > :deep(*) { max-width: 760px; }
h1 { margin: 0 0 16px; font-family: var(--display); font-size: 1.25rem; font-weight: 600; color: var(--color-lifted); }
.legal { margin-top: 20px; max-width: 70ch; }
</style>
