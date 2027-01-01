<script setup lang="ts">
import { computed, nextTick, onMounted, ref, shallowRef, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import type Fuse from "fuse.js";
import { compareGroup, loadDataset, ptuAvailable, type Channel, type Dataset, type Item } from "./lib/data";
import { buildIndex, search } from "./lib/search";
import { faCrosshairs, faGear, faMagnifyingGlass, faRightLeft, faThumbtack, faUserGroup, faXmark } from "@fortawesome/free-solid-svg-icons";
import logo from "./assets/logo.png";
import EnemiesPanel from "./components/EnemiesPanel.vue";
import FaIcon from "./components/FaIcon.vue";
import ItemCard from "./components/ItemCard.vue";
import LoadingRows from "./components/LoadingRows.vue";
import ResultLabel from "./components/ResultLabel.vue";
import CompareView from "./components/CompareView.vue";
import SquadPanel from "./components/SquadPanel.vue";
import { isPlayerName, sameName, useEnemies } from "./lib/enemies";
import type { Hotkey, HotkeyChange } from "./lib/settings";
import { useUpdate } from "./lib/update";

const channel = ref<Channel>(readPref("channel", "live") as Channel);
const dataset = shallowRef<Dataset | null>(null);
const index = shallowRef<Fuse<Item> | null>(null);
const error = ref<string | null>(null);
const loading = ref(false);

const query = ref("");
const cursor = ref(0);
const selected = shallowRef<Item | null>(null);
const pinnedA = shallowRef<Item | null>(null);
const sameTypeOnly = ref(true);
const keepOpen = ref(readPref("keepOpen", "false") === "true");
const recent = shallowRef<Item[]>([]);
const input = ref<HTMLInputElement | null>(null);
// The panel open in place of the search results.
const panel = ref<"squad" | "enemies" | null>(null);

// ---- Kill on sight ---------------------------------------------------------
const { enemies, error: enemyError, add: addEnemy } = useEnemies();
const foundEnemies = computed(() => {
  const q = query.value.trim().toLowerCase();
  return q.length < 3 ? [] : enemies.value.filter((e) => e.name.toLowerCase().includes(q)).slice(0, 5);
});
const newEnemy = computed(() => {
  const name = query.value.trim();
  return !pinnedA.value && isPlayerName(name) && !enemies.value.some((e) => sameName(e.name, name)) ? name : null;
});
watch(query, () => (enemyError.value = null));

// ---- Hotkey ---------------------------------------------------------------
// The Rust hook (src-tauri/src/hotkey.rs) normally takes it before the page
// sees it; if the page gets it anyway, the overlay has focus, so close it here.
const hotkey = ref<Hotkey | null>(null);
function onHotkey(e: KeyboardEvent) {
  const k = hotkey.value;
  if (!k || e.keyCode !== k.vk || e.ctrlKey !== k.ctrl || e.shiftKey !== k.shift || e.altKey !== k.alt) return;
  e.preventDefault();
  e.stopPropagation();
  hide();
}

const update = useUpdate();
const openWindow = (page: string | null) => invoke("app_open", { page });

function readPref(key: string, fallback: string): string {
  try {
    return localStorage.getItem(`fy-overlay.${key}`) ?? fallback;
  } catch {
    return fallback;
  }
}
function writePref(key: string, value: string) {
  try {
    localStorage.setItem(`fy-overlay.${key}`, value);
  } catch {
    /* preferences are a convenience only */
  }
}

async function load() {
  loading.value = true;
  error.value = null;
  try {
    const data = await loadDataset(channel.value);
    dataset.value = data;
    index.value = buildIndex(data.items);
    // Keep the open items when switching channel, so LIVE and PTU can be compared quickly.
    const bySlug = new Map(data.items.map((i) => [`${i.kind}:${i.slug}`, i]));
    const remap = (i: Item | null) => (i ? bySlug.get(`${i.kind}:${i.slug}`) ?? null : null);
    selected.value = remap(selected.value);
    pinnedA.value = remap(pinnedA.value);
    recent.value = recent.value.map(remap).filter((i): i is Item => !!i);
  } catch (err) {
    error.value = String(err);
  } finally {
    loading.value = false;
  }
}

const results = computed<Item[]>(() => {
  if (!index.value) return [];
  const filter = pinnedA.value && sameTypeOnly.value ? (i: Item) => compareGroup(i) === compareGroup(pinnedA.value!) : undefined;
  if (!query.value.trim()) return filter ? recent.value.filter(filter) : recent.value;
  return search(index.value, query.value, filter);
});

watch(results, () => (cursor.value = 0));

function open(item: Item) {
  selected.value = item;
  recent.value = [item, ...recent.value.filter((i) => i !== item)].slice(0, 15);
}

function startCompare(item: Item) {
  pinnedA.value = item;
  if (selected.value === item) selected.value = null;
  query.value = "";
  input.value?.focus();
}

function swap() {
  if (pinnedA.value && selected.value) [pinnedA.value, selected.value] = [selected.value, pinnedA.value];
}

function hide() {
  getCurrentWindow().hide();
}

function onKey(e: KeyboardEvent) {
  // An open panel has its own fields and buttons.
  if (panel.value && e.key !== "Escape") return;
  const list = results.value;
  if (e.key === "ArrowDown") {
    cursor.value = Math.min(list.length - 1, cursor.value + 1);
    e.preventDefault();
    scrollToCursor();
  } else if (e.key === "ArrowUp") {
    cursor.value = Math.max(0, cursor.value - 1);
    e.preventDefault();
    scrollToCursor();
  } else if (e.key === "Enter" && e.shiftKey) {
    if (newEnemy.value) addEnemy(newEnemy.value);
    e.preventDefault();
  } else if (e.key === "Enter" && list[cursor.value]) {
    const item = list[cursor.value];
    if (e.ctrlKey) startCompare(item);
    else open(item);
    e.preventDefault();
  } else if (e.key === "Escape") {
    // Step back one level per press: panel, query, open item, compare, then hide.
    if (panel.value) panel.value = null;
    else if (query.value) query.value = "";
    else if (selected.value) selected.value = null;
    else if (pinnedA.value) pinnedA.value = null;
    else hide();
    e.preventDefault();
  }
}

// ---- Collapsed search bar / results drawer ------------------------------
// The window is only as tall as the search bar until there is something to
// show, so it never covers the game with empty space. Expanding grows the
// window first and then slides the drawer down; collapsing slides it up and
// then shrinks the window.
const EXPANDED_HEIGHT = 640;
const SLIDE_MS = 220;
const shell = ref<HTMLElement | null>(null);
const header = ref<HTMLElement | null>(null);
const drawerOpen = ref(false);
const barHeight = ref(87);
const expanded = computed(() => !!panel.value || !!query.value.trim() || !!selected.value || !!pinnedA.value || (!!error.value && !dataset.value));
let resizeSeq = 0;

async function setHeight(height: number) {
  const win = getCurrentWindow();
  const scale = await win.scaleFactor();
  const width = (await win.innerSize()).width / scale;
  await win.setSize(new LogicalSize(width, height));
}

async function applyExpanded(open: boolean) {
  const seq = ++resizeSeq;
  if (open) {
    await setHeight(EXPANDED_HEIGHT);
    if (seq === resizeSeq) drawerOpen.value = true;
  } else {
    drawerOpen.value = false;
    await new Promise((r) => setTimeout(r, SLIDE_MS));
    if (seq === resizeSeq) await setHeight(barHeight.value);
  }
}

watch(expanded, (open) => applyExpanded(open));

function scrollToCursor() {
  nextTick(() => document.querySelector(".result.active")?.scrollIntoView({ block: "nearest" }));
}

// The PTU toggle only shows while the PTU is open. Checked at start and, at most
// every few minutes, when the overlay is shown.
const ptuOpen = ref(false);
const PTU_CHECK_MS = 10 * 60 * 1000;
let ptuCheckedAt = 0;
async function checkPtu() {
  ptuCheckedAt = Date.now();
  ptuOpen.value = await ptuAvailable().catch(() => ptuOpen.value);
  if (!ptuOpen.value && channel.value === "ptu") setChannel("live");
}

function setChannel(c: Channel) {
  if (channel.value === c) return;
  channel.value = c;
  writePref("channel", c);
  load();
}

watch(
  keepOpen,
  (v) => {
    writePref("keepOpen", String(v));
    invoke("set_pinned", { pinned: v });
  },
  { immediate: true },
);

onMounted(async () => {
  window.addEventListener("keydown", onHotkey, true);
  hotkey.value = await invoke<Hotkey>("get_hotkey");
  await listen<HotkeyChange>("hotkey", (e) => {
    if (e.payload.action === "search" && e.payload.hotkey) hotkey.value = e.payload.hotkey;
  });
  await listen("overlay-shown", () => {
    if (Date.now() - ptuCheckedAt > PTU_CHECK_MS) checkPtu();
    input.value?.focus();
    input.value?.select();
  });
  input.value?.focus();
  // Shell border (2px top + bottom) plus the header.
  barHeight.value = (header.value?.offsetHeight ?? 83) + 4;
  await applyExpanded(expanded.value);
  // A saved PTU choice falls back to LIVE once the PTU has closed.
  if (channel.value === "ptu") await checkPtu();
  else checkPtu();
  if (!loading.value) load();
});

const generated = computed(() => {
  const m = dataset.value?.manifest;
  if (!m) return "";
  return `${m.gameVersion} · ${new Date(m.generatedAt).toLocaleString()} · ${m.count.toLocaleString()} items`;
});
</script>

<template>
  <div ref="shell" class="shell" @keydown="onKey">
    <header ref="header" data-tauri-drag-region>
      <span class="brand" data-tauri-drag-region><img :src="logo" alt="Fleetyards" /></span>
      <div class="field">
        <span class="field__prefix"><FaIcon :icon="faMagnifyingGlass" /></span>
        <input
          ref="input"
          v-model="query"
          @input="panel = null"
          :placeholder="pinnedA ? `Compare ${pinnedA.name} with…` : 'Search items and ships…'"
          spellcheck="false"
          autocomplete="off"
        />
        <button v-if="query" class="field__clear" title="Clear (Esc)" @click="query = ''; input?.focus()">
          <FaIcon :icon="faXmark" />
        </button>
      </div>
      <div v-if="ptuOpen || channel === 'ptu'" class="segmented" :class="{ 'segmented--warning': channel === 'ptu' }" :style="{ '--seg-index': channel === 'ptu' ? 1 : 0 }">
        <span class="segmented__thumb" />
        <button :class="{ on: channel === 'live' }" @click="setChannel('live')">LIVE</button>
        <button :class="{ on: channel === 'ptu' }" @click="setChannel('ptu')">PTU</button>
      </div>
      <button class="btn btn--bare" :class="{ active: panel === 'squad' }" title="Squad" @click="panel = panel === 'squad' ? null : 'squad'">
        <FaIcon :icon="faUserGroup" />
      </button>
      <button class="btn btn--bare" :class="{ active: panel === 'enemies' }" title="Kill on sight" @click="panel = panel === 'enemies' ? null : 'enemies'">
        <FaIcon :icon="faCrosshairs" />
      </button>
      <button class="btn btn--bare" :class="{ active: keepOpen }" title="Keep open when the game has focus" @click="keepOpen = !keepOpen">
        <FaIcon :icon="faThumbtack" />
      </button>
      <button class="btn btn--bare gear" :title="update?.state === 'ready' ? `Settings · version ${update.version} is ready` : 'Settings'" @click="openWindow(update?.state === 'ready' ? 'updates' : null)">
        <FaIcon :icon="faGear" /><span v-if="update?.state === 'ready'" class="gear__dot" />
      </button>
      <button class="btn btn--bare" title="Hide (Esc)" @click="hide"><FaIcon :icon="faXmark" /></button>
    </header>

    <div class="drawer" :class="{ open: drawerOpen }" :style="{ '--drawer-h': `${EXPANDED_HEIGHT - barHeight}px` }">
      <div class="drawer__inner">
        <main v-if="panel === 'squad'" class="squad-page"><SquadPanel @open-sync="openWindow('sync')" /></main>
        <main v-else-if="panel === 'enemies'" class="squad-page"><EnemiesPanel @open-sync="openWindow('sync')" /></main>
        <template v-else>
        <div v-if="pinnedA" class="compare-bar">
          <span class="compare-bar__text">Comparing with <b>{{ pinnedA.name }}</b></span>
          <label class="check"><input v-model="sameTypeOnly" type="checkbox" /> same type only</label>
          <button class="btn btn--xs" :disabled="!selected" title="Swap A and B" @click="swap"><FaIcon :icon="faRightLeft" /></button>
          <button class="btn btn--xs" @click="pinnedA = null">Stop</button>
        </div>

        <main>
          <aside class="results">
            <button v-for="e in foundEnemies" :key="e.name" class="enemy" title="Open the list" @click="panel = 'enemies'">
              <FaIcon :icon="faCrosshairs" />
              <span class="enemy__text"><b>{{ e.name }}</b> is on your kill on sight list<span v-if="e.note" class="sub enemy__note">{{ e.note }}</span></span>
            </button>
            <LoadingRows v-if="loading && !dataset" :count="8">Loading data…</LoadingRows>
            <p v-else-if="error && !dataset" class="state state--error">{{ error }}</p>
            <p v-else-if="!results.length" class="state">
              {{ query ? "No matches." : "Type a name, manufacturer or class name." }}
            </p>
            <div v-else-if="!query.trim()" class="results__group label">Recent</div>
            <div
              v-for="(item, i) in results"
              :key="item.kind + item.slug"
              class="result"
              :class="{ active: i === cursor, open: item === selected }"
              @mousemove="cursor = i"
              @click="open(item)"
            >
              <ResultLabel :item="item" :query="query" />
            </div>
            <div v-if="newEnemy" class="enemy-add">
              <p v-if="enemyError" class="state state--error" role="alert">{{ enemyError }}</p>
              <button class="enemy-add__button" @click="addEnemy(newEnemy)">
                <FaIcon :icon="faCrosshairs" />
                <span class="enemy__text">Add player <b>{{ newEnemy }}</b> to kill on sight</span>
                <span class="enemy-add__keys"><kbd>Shift</kbd>+<kbd>Enter</kbd></span>
              </button>
            </div>
          </aside>

          <section class="detail">
            <CompareView v-if="pinnedA && selected" :a="pinnedA" :b="selected" />
            <ItemCard v-else-if="pinnedA" :item="pinnedA" pinned />
            <ItemCard v-else-if="selected" :item="selected" @compare="startCompare(selected)" />
            <div v-else class="empty">
              <div class="empty__icon"><FaIcon :icon="faMagnifyingGlass" /></div>
              <div><kbd>↑</kbd><kbd>↓</kbd> select · <kbd>Enter</kbd> open · <kbd>Ctrl</kbd>+<kbd>Enter</kbd> compare · <kbd>Esc</kbd> hide</div>
              <div v-if="hotkey">
                <template v-for="(part, i) in hotkey.label.split(' + ')" :key="i"><template v-if="i">+</template><kbd>{{ part }}</kbd></template>
                opens the overlay in game
              </div>
            </div>
          </section>
        </main>
        </template>

        <footer>
          <span>{{ generated }}</span>
          <span v-if="dataset?.warning" class="footer__warn" :title="dataset.warning">Offline: using cached data</span>
          <span class="spacer" />
          <span>Data by Fleetyards</span>
        </footer>
      </div>
    </div>
  </div>
</template>
