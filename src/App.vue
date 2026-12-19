<script setup lang="ts">
import { computed, nextTick, onMounted, ref, shallowRef, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import type Fuse from "fuse.js";
import { compareGroup, loadDataset, type Channel, type Dataset, type Item } from "./lib/data";
import { buildIndex, search } from "./lib/search";
import { faArrowsRotate, faDownload, faKeyboard, faMagnifyingGlass, faRightLeft, faThumbtack, faUserGroup, faXmark } from "@fortawesome/free-solid-svg-icons";
import logo from "./assets/logo.png";
import FaIcon from "./components/FaIcon.vue";
import ItemCard from "./components/ItemCard.vue";
import ResultLabel from "./components/ResultLabel.vue";
import CompareView from "./components/CompareView.vue";
import SquadPanel from "./components/SquadPanel.vue";
import SyncPanel from "./components/SyncPanel.vue";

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
const panel = ref<"sync" | "squad" | null>(null);

// ---- Overlay hotkey -------------------------------------------------------
// Handled by a keyboard hook in Rust (src-tauri/src/hotkey.rs). Rebinding:
// click the footer button, press the new key; Esc cancels.
interface Hotkey {
  vk: number;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  label: string;
}
const hotkey = ref<Hotkey | null>(null);
const capturing = ref(false);
const MODIFIER_CODES = /^(Control|Shift|Alt|Meta)(Left|Right)$/;

function keyLabel(e: KeyboardEvent): string {
  const key = e.code
    .replace(/^Key/, "")
    .replace(/^Digit/, "")
    .replace(/^Numpad/, "Num ")
    .replace(/^Arrow/, "")
    .replace(/([a-z])([A-Z])/g, "$1 $2");
  return [e.ctrlKey && "Ctrl", e.shiftKey && "Shift", e.altKey && "Alt", key].filter(Boolean).join(" + ");
}

function startCapture() {
  capturing.value = true;
  invoke("capture_hotkey", { active: true });
}

function stopCapture() {
  capturing.value = false;
  invoke("capture_hotkey", { active: false });
}

async function onCaptureKey(e: KeyboardEvent) {
  if (!capturing.value) {
    // The Rust hook normally takes the hotkey before the page sees it; if the
    // page gets it anyway, the overlay has focus, so close it here.
    const k = hotkey.value;
    if (k && e.keyCode === k.vk && e.ctrlKey === k.ctrl && e.shiftKey === k.shift && e.altKey === k.alt) {
      e.preventDefault();
      e.stopPropagation();
      hide();
    }
    return;
  }
  e.preventDefault();
  e.stopPropagation();
  if (MODIFIER_CODES.test(e.code)) return;
  if (e.code === "Escape") return stopCapture();
  const next = { vk: e.keyCode, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey, label: keyLabel(e) };
  try {
    hotkey.value = await invoke<Hotkey>("set_hotkey", { hotkey: next });
  } finally {
    stopCapture();
  }
}

// ---- Updates ---------------------------------------------------------------
// Downloaded and installed by src-tauri/src/update.rs; the button only skips
// the wait for the game to close. Mirrors update::Status.
interface UpdateStatus {
  state: "off" | "idle" | "checking" | "downloading" | "ready" | "installing";
  version: string | null;
  error: string | null;
}
const update = ref<UpdateStatus | null>(null);

const hotkeyHasModifier = computed(() => !!hotkey.value && (hotkey.value.ctrl || hotkey.value.shift || hotkey.value.alt));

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
  if (capturing.value) return;
  const list = results.value;
  if (e.key === "ArrowDown") {
    cursor.value = Math.min(list.length - 1, cursor.value + 1);
    e.preventDefault();
    scrollToCursor();
  } else if (e.key === "ArrowUp") {
    cursor.value = Math.max(0, cursor.value - 1);
    e.preventDefault();
    scrollToCursor();
  } else if (e.key === "Enter" && list[cursor.value]) {
    const item = list[cursor.value];
    if (e.ctrlKey) startCompare(item);
    else open(item);
    e.preventDefault();
  } else if (e.key === "Escape") {
    // Step back one level per press: sync panel, query, open item, compare, then hide.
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
const expanded = computed(() => capturing.value || !!panel.value || !!query.value.trim() || !!selected.value || !!pinnedA.value || (!!error.value && !dataset.value));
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
  window.addEventListener("keydown", onCaptureKey, true);
  hotkey.value = await invoke<Hotkey>("get_hotkey");
  await listen("capture-hotkey", startCapture);
  await listen("overlay-shown", () => {
    input.value?.focus();
    input.value?.select();
  });
  await listen<UpdateStatus>("update-status", (e) => (update.value = e.payload));
  update.value = await invoke<UpdateStatus>("update_status");
  input.value?.focus();
  // Shell border (2px top + bottom) plus the header.
  barHeight.value = (header.value?.offsetHeight ?? 83) + 4;
  await applyExpanded(expanded.value);
  load();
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
      <div class="segmented" :class="{ 'segmented--warning': channel === 'ptu' }" :style="{ '--seg-index': channel === 'ptu' ? 1 : 0 }">
        <span class="segmented__thumb" />
        <button :class="{ on: channel === 'live' }" @click="setChannel('live')">LIVE</button>
        <button :class="{ on: channel === 'ptu' }" @click="setChannel('ptu')">PTU</button>
      </div>
      <button class="btn btn--bare" :class="{ active: panel === 'squad' }" title="Squad" @click="panel = panel === 'squad' ? null : 'squad'">
        <FaIcon :icon="faUserGroup" />
      </button>
      <button class="btn btn--bare" :class="{ active: panel === 'sync' }" title="Fleetyards sync" @click="panel = panel === 'sync' ? null : 'sync'">
        <FaIcon :icon="faArrowsRotate" />
      </button>
      <button class="btn btn--bare" :class="{ active: keepOpen }" title="Keep open when the game has focus" @click="keepOpen = !keepOpen">
        <FaIcon :icon="faThumbtack" />
      </button>
      <button class="btn btn--bare" title="Hide (Esc)" @click="hide"><FaIcon :icon="faXmark" /></button>
    </header>

    <div class="drawer" :class="{ open: drawerOpen }" :style="{ '--drawer-h': `${EXPANDED_HEIGHT - barHeight}px` }">
      <div class="drawer__inner">
        <main v-if="panel === 'sync'"><SyncPanel /></main>
        <main v-else-if="panel === 'squad'"><SquadPanel @open-sync="panel = 'sync'" /></main>
        <template v-else>
        <div v-if="pinnedA" class="compare-bar">
          <span class="compare-bar__text">Comparing with <b>{{ pinnedA.name }}</b></span>
          <label class="check"><input v-model="sameTypeOnly" type="checkbox" /> same type only</label>
          <button class="btn btn--xs" :disabled="!selected" title="Swap A and B" @click="swap"><FaIcon :icon="faRightLeft" /></button>
          <button class="btn btn--xs" @click="pinnedA = null">Stop</button>
        </div>

        <main>
          <aside class="results">
            <p v-if="loading && !dataset" class="state">Loading data…</p>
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
          <button
            v-if="update?.state === 'ready' || update?.state === 'installing'"
            class="btn btn--xs active"
            :disabled="update.state === 'installing'"
            :title="update.error ?? 'Restarts the overlay. Otherwise it updates by itself once Star Citizen is closed.'"
            @click="invoke('update_install')"
          >
            <FaIcon :icon="faDownload" /> {{ update.state === "installing" ? "Updating…" : `Update to ${update.version}` }}
          </button>
          <button
            class="btn btn--xs"
            :class="{ active: capturing }"
            :title="capturing ? 'Press the new key, Esc cancels' : 'Change the key that opens the overlay'"
            @click="capturing ? stopCapture() : startCapture()"
          >
            <FaIcon :icon="faKeyboard" /> {{ capturing ? "Press a key…" : hotkey?.label ?? "Hotkey" }}
          </button>
          <span v-if="hotkeyHasModifier && !capturing" class="footer__warn" title="Ctrl, Shift and Alt are bound in Star Citizen; holding one triggers its game action first">
            modifier is bound in game
          </span>
          <span>Data by Fleetyards</span>
        </footer>
      </div>
    </div>
  </div>
</template>
