<script setup lang="ts">
// What the player is up against: the ships they pick, next to each other in a
// list, and one of them with its hologram, the parts of its hull and how it
// fights and flies.
import { computed, defineAsyncComponent, ref, watch } from "vue";
import { faArrowUpRightFromSquare, faCheck, faMagnifyingGlass, faXmark } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import ResultLabel from "./ResultLabel.vue";
import type { Item } from "../lib/data";
import { headlines, sections } from "../lib/headlines";
import { openUrl } from "../lib/open";
import { buildIndex, search } from "../lib/search";
import { format, num } from "../lib/stats";
import { hullParts, useTargets } from "../lib/target";

// three.js is large, so it only loads once there is a ship to show. It draws
// one ship at a time: each hologram takes from what the game has.
const ShipHolo = defineAsyncComponent(() => import("./ShipHolo.vue"));

const PARTS_SHOWN = 8;
const { ships, targets, current: ship, shown, loading, error, load, add, remove, clear } = useTargets();

const query = ref("");
const cursor = ref(0);
const allParts = ref(false);
const index = computed(() => buildIndex(ships.value));
const results = computed(() => search(index.value, query.value, undefined, 8));
watch(results, () => (cursor.value = 0));
watch(ship, () => (allParts.value = false));

const COLUMNS = [
  { label: "Hull", path: "metrics.hullHealth", unit: "HP" },
  { label: "DPS", path: "burstDps", unit: "" },
  { label: "SCM", path: "speeds.scmSpeed", unit: "m/s" },
];
const figures = (s: Item) => COLUMNS.map((c) => ({ ...c, value: num(s, c.path) }));

const heads = computed(() => (ship.value ? headlines(ship.value).filter((h) => h.key !== "metrics.cargo") : []));
const groups = computed(() => (ship.value ? sections(ship.value).filter((g) => g.title === "Combat" || g.title === "Flight") : []));
const parts = computed(() => (ship.value ? hullParts(ship.value) : []));
const partsShown = computed(() => (allParts.value ? parts.value : parts.value.slice(0, PARTS_SHOWN)));

function choose(s: Item | undefined) {
  if (!s) return;
  add(s);
  query.value = "";
}

function onKey(e: KeyboardEvent) {
  if (e.key === "ArrowDown") cursor.value = Math.max(0, Math.min(results.value.length - 1, cursor.value + 1));
  else if (e.key === "ArrowUp") cursor.value = Math.max(0, cursor.value - 1);
  else if (e.key === "Enter") choose(results.value[cursor.value]);
  else if (e.key === "Escape") query.value = "";
  else return;
  e.preventDefault();
}
</script>

<template>
  <section class="targets">
    <div class="pick">
      <p class="hint">Pick the ships you're up against to see what they can do. The game doesn't share your target, so none of this is live.</p>

      <div class="field search">
        <span class="field__prefix"><FaIcon :icon="faMagnifyingGlass" /></span>
        <input
          v-model="query"
          role="combobox"
          aria-label="Add a ship"
          aria-autocomplete="list"
          aria-controls="target-results"
          :aria-expanded="!!results.length"
          :aria-activedescendant="results.length ? `target-result-${cursor}` : undefined"
          placeholder="Add a ship"
          spellcheck="false"
          autocomplete="off"
          @keydown="onKey"
        />
      </div>
      <ul v-if="results.length" id="target-results" class="found" role="listbox" aria-label="Ships">
        <!-- Pressing the mouse keeps the focus in the field, for the next ship. -->
        <li
          v-for="(s, i) in results"
          :id="`target-result-${i}`"
          :key="s.slug"
          class="result"
          :class="{ active: i === cursor }"
          role="option"
          :aria-selected="i === cursor"
          @mousemove="cursor = i"
          @mousedown.prevent
          @click="choose(s)"
        >
          <ResultLabel class="found__ship" :item="s" :query="query" />
          <span v-if="targets.includes(s)" class="sub"><FaIcon :icon="faCheck" /> Added</span>
        </li>
      </ul>
      <p v-else-if="query.trim() && ships.length" class="sub" role="status">No ship matches.</p>

      <p v-if="error" class="warn" role="alert">{{ error }} <button class="btn btn--xs" @click="load">Try again</button></p>
      <p v-else-if="loading && !ships.length" class="sub" role="status">Loading ships…</p>

      <template v-if="targets.length">
        <div class="head">
          <span class="label">{{ targets.length }} {{ targets.length === 1 ? "target" : "targets" }}</span>
          <button v-if="targets.length > 1" class="btn btn--xs" @click="clear">Clear all</button>
        </div>
        <ul class="list">
          <li v-for="t in targets" :key="t.slug" class="target" :class="{ on: t === ship }">
            <button class="target__show" :aria-pressed="t === ship" @click="shown = t.slug">
              <span class="target__name">{{ t.name }}</span>
              <span v-for="f in figures(t)" :key="f.label" class="target__figure">
                <span class="sub">{{ f.label }}</span> {{ format(f.value) }}<span v-if="f.unit && f.value !== undefined" class="unit">{{ ` ${f.unit}` }}</span>
              </span>
            </button>
            <button class="btn btn--xs btn--bare" :title="`Remove ${t.name}`" :aria-label="`Remove ${t.name}`" @click="remove(t)"><FaIcon :icon="faXmark" /></button>
          </li>
        </ul>
      </template>
    </div>

    <article v-if="ship" class="ship">
      <div class="ship__head">
        <div>
          <h2 class="masthead__title">{{ ship.name }}</h2>
          <p v-if="ship.manufacturer?.name" class="masthead__mfr">{{ ship.manufacturer.name }}</p>
        </div>
        <button class="btn btn--xs" @click="openUrl(ship.url)">Fleetyards <FaIcon :icon="faArrowUpRightFromSquare" /></button>
      </div>

      <div class="stage">
        <ShipHolo :slug="ship.slug" :name="ship.name" :image="ship.image ?? null" :landed="false" hull="" :shields="null" :hit="false" :view="null" />
      </div>

      <div v-if="heads.length" class="hero">
        <div v-for="(h, i) in heads" :key="h.key" class="tile" :class="{ 'tile--primary': i === 0 }">
          <div class="tile__label">{{ h.label }}</div>
          <div class="tile__value">{{ h.text ?? format(h.value) }}<span v-if="h.unit" class="unit">{{ h.unit }}</span></div>
        </div>
      </div>

      <section v-if="parts.length" class="stat-group">
        <h4 class="stat-group__title">Hull parts</h4>
        <div class="rows">
          <div v-for="p in partsShown" :key="p.key" class="row" :title="p.label">
            <span class="row__label">{{ p.label }} <b v-if="p.vital" class="vital">Vital</b></span>
            <span class="row__value">{{ format(p.health) }}<span class="unit"> HP</span></span>
          </div>
        </div>
        <button v-if="parts.length > PARTS_SHOWN" class="toggle" :aria-expanded="allParts" @click="allParts = !allParts">
          {{ allParts ? "Fewer" : "All" }} parts · {{ parts.length }}
        </button>
      </section>

      <section v-for="g in groups" :key="g.title" class="stat-group">
        <h4 class="stat-group__title">{{ g.title }}</h4>
        <div class="rows">
          <div v-for="r in g.rows" :key="r.key" class="row" :title="`${r.label}: ${r.text ?? format(r.value, r.unit)}`">
            <span class="row__label">{{ r.label }}</span>
            <span class="row__value">{{ r.text ?? format(r.value) }}<span v-if="r.unit && !r.text" class="unit">{{ ` ${r.unit}` }}</span></span>
          </div>
        </div>
      </section>
    </article>
  </section>
</template>

<style scoped>
@media (min-width: 1200px) {
  .targets { display: grid; grid-template-columns: minmax(400px, 2fr) 3fr; align-items: start; gap: 40px; }
  .targets .ship { margin-top: 0; }
}
.pick, .ship { min-width: 0; }
.hint { margin: 0 0 12px; font-size: 0.875rem; }
.search input { height: 41px; font-size: 1rem; }
.found, .list { margin: 6px 0 0; padding: 0; list-style: none; }
.found { padding: 6px; background: var(--color-field); border: 1px solid var(--color-edge-soft); border-radius: var(--radius-control); }
.found .result { display: flex; align-items: center; gap: 10px; }
.found__ship { flex: 1; min-width: 0; }
.head { display: flex; align-items: center; justify-content: space-between; min-height: 29px; margin-top: 16px; }
.target { display: flex; align-items: center; gap: 4px; padding-right: 6px; border-top: 1px solid var(--color-edge-faint); }
.target.on { background: color-mix(in srgb, var(--color-primary) 16%, transparent); box-shadow: inset 3px 0 0 var(--color-primary); }
.target:not(.on):hover { background: color-mix(in srgb, var(--color-gray-light) 12%, transparent); }
.target__show {
  display: grid;
  flex: 1;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 2px 10px;
  min-width: 0;
  padding: 8px 6px 8px 12px;
  font: inherit;
  font-size: 0.875rem;
  text-align: left;
  color: var(--color-text);
  background: none;
  border: 0;
  cursor: pointer;
}
.target__show:focus-visible { outline: 2px solid var(--color-primary); outline-offset: -2px; }
.target__name { grid-column: 1 / -1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; color: var(--color-lifted); }
.target__figure { white-space: nowrap; font-variant-numeric: tabular-nums; }
.ship { margin-top: 24px; }
.ship__head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
.ship__head h2 { margin: 0; font-size: 1.375rem; color: var(--color-strong); }
.stage { height: 260px; margin: 12px 0 16px; border: 1px solid var(--color-edge-faint); border-radius: var(--radius-control); overflow: hidden; }
.hero { display: flex; }
.tile { flex: 1; }
.vital { margin-left: 6px; font-size: 0.6875rem; font-weight: 600; color: var(--color-danger-text); }
</style>
