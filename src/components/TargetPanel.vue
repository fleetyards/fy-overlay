<script setup lang="ts">
// What the player is up against: the ships they pick, next to each other in a
// list, and one of them with its hologram, the parts of its hull and how it
// fights and flies.
import { computed, defineAsyncComponent, nextTick, ref, watch } from "vue";
import { faArrowUpRightFromSquare, faCheck, faMagnifyingGlass, faXmark } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import LoadingLine from "./LoadingLine.vue";
import LoadingRows from "./LoadingRows.vue";
import ResultLabel from "./ResultLabel.vue";
import type { Item } from "../lib/data";
import { headlines, sections } from "../lib/headlines";
import { openUrl } from "../lib/open";
import { buildIndex, search } from "../lib/search";
import { format, num } from "../lib/stats";
import { compare, type Threat } from "../lib/threat";
import { hullParts, useOwnModel, useTargets } from "../lib/target";

// three.js is large, so it only loads once there is a ship to show. It draws
// one ship at a time: each hologram takes from what the game has.
const ShipHolo = defineAsyncComponent(() => import("./ShipHolo.vue"));

const props = defineProps<{ flown: string | null; aboard: boolean }>();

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

const { mine, unknown } = useOwnModel(() => props.flown);
const threats = computed(() => new Map(mine.value ? targets.value.map((t) => [t.slug, compare(t, mine.value!)] as const) : []));
const threat = computed<Threat | undefined>(() => (ship.value ? threats.value.get(ship.value.slug) : undefined));
const crewed = computed(() => [ship.value, mine.value].some((s) => s && (num(s, "crew.value") ?? 1) > 1));

const heads = computed(() => (ship.value ? headlines(ship.value).filter((h) => h.key !== "metrics.cargo") : []));
const groups = computed(() => (ship.value ? sections(ship.value).filter((g) => g.title === "Combat" || g.title === "Flight") : []));
const parts = computed(() => (ship.value ? hullParts(ship.value) : []));
const partsShown = computed(() => (allParts.value ? parts.value : parts.value.slice(0, PARTS_SHOWN)));

const details = ref<HTMLElement | null>(null);
/** In a small window the details start below the list: without this, a click seems to do nothing. */
async function show(s: Item) {
  shown.value = s.slug;
  await nextTick();
  const top = details.value?.getBoundingClientRect().top ?? 0;
  if (top > window.innerHeight * 0.7) {
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    // Not scrollIntoView: it also moves the window, tabs and all.
    const page = details.value?.closest(".content");
    page?.scrollBy({ top: top - page.getBoundingClientRect().top - 16, behavior: still ? "auto" : "smooth" });
  }
}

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
    <LoadingLine :on="loading" />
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
      <ul v-if="results.length" id="target-results" class="found arrive" role="listbox" aria-label="Ships">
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
      <LoadingRows v-else-if="loading && !ships.length">Loading ships…</LoadingRows>

      <template v-if="targets.length">
        <div class="head">
          <span class="label">{{ targets.length }} {{ targets.length === 1 ? "target" : "targets" }}</span>
          <button v-if="targets.length > 1" class="btn btn--xs" @click="clear">Clear all</button>
        </div>
        <TransitionGroup tag="ul" name="list" appear class="list">
          <li v-for="t in targets" :key="t.slug" class="target" :class="{ on: t === ship }">
            <button class="target__show" :aria-pressed="t === ship" @click="show(t)">
              <span class="target__top">
                <span class="target__name">{{ t.name }}</span>
                <span v-if="threats.get(t.slug)?.level" class="danger" :class="`danger--${threats.get(t.slug)!.level!.key}`"><span class="sr-only">Danger: </span>{{ threats.get(t.slug)!.level!.label }}</span>
              </span>
              <span v-for="f in figures(t)" :key="f.label" class="target__figure">
                <span class="sub">{{ f.label }}</span> {{ format(f.value) }}<span v-if="f.unit && f.value !== undefined" class="unit">{{ ` ${f.unit}` }}</span>
              </span>
            </button>
            <button class="btn btn--xs btn--bare" :title="`Remove ${t.name}`" :aria-label="`Remove ${t.name}`" @click="remove(t)"><FaIcon :icon="faXmark" /></button>
          </li>
        </TransitionGroup>
      </template>
    </div>

    <article v-if="ship" ref="details" class="ship">
      <div class="ship__main">
      <div class="ship__head">
        <div>
          <h2 class="masthead__title">{{ ship.name }}</h2>
          <p v-if="ship.manufacturer?.name" class="masthead__mfr">{{ ship.manufacturer.name }}</p>
        </div>
        <button class="btn btn--xs" @click="openUrl(ship.url)">Fleetyards <FaIcon :icon="faArrowUpRightFromSquare" /></button>
      </div>

      <section class="threat" aria-label="Danger">
        <template v-if="mine && threat">
          <div class="threat__head">
            <h4 class="stat-group__title">Danger to your {{ mine.name }}</h4>
            <span v-if="threat.level" class="danger danger--big" :class="`danger--${threat.level.key}`">{{ threat.level.label }}</span>
          </div>
          <p v-if="threat.missing" class="sub">Can't tell: Fleetyards has no {{ threat.missing.what }} for the {{ threat.missing.ship }}.</p>
          <template v-else>
            <div class="rows">
              <div v-for="f in threat.factors" :key="f.label" class="row">
                <span class="row__label">{{ f.label }}</span>
                <span class="row__value" :class="`tone--${f.tone}`">{{ f.text }}</span>
              </div>
            </div>
            <p class="sub">
              An estimate from both ships' standard guns, hull and turn rates{{ crewed ? ", with the full crew aboard" : "" }}.
              Shields, missiles and the pilots aren't counted.{{ aboard ? "" : ` The ${mine.name} is the last ship you were in.` }}
            </p>
          </template>
        </template>
        <p v-else-if="unknown" class="sub">Can't tell how dangerous it is: Fleetyards doesn't know the ship you're in.</p>
        <p v-else-if="!flown" class="sub">Get into your ship to see how dangerous this one is to it. The game and its telemetry have to be on.</p>
      </section>

      <div class="stage">
        <ShipHolo :slug="ship.slug" :name="ship.name" :image="ship.image ?? null" :landed="false" hull="" :shields="null" :hit="false" :view="null" />
      </div>

      <div v-if="heads.length" class="hero">
        <div v-for="(h, i) in heads" :key="h.key" class="tile" :class="{ 'tile--primary': i === 0 }">
          <div class="tile__label">{{ h.label }}</div>
          <div class="tile__value">{{ h.text ?? format(h.value) }}<span v-if="h.unit" class="unit">{{ h.unit }}</span></div>
        </div>
      </div>

      </div>
      <div class="ship__data">
      <section v-if="parts.length" class="stat-group">
        <h4 class="stat-group__title">Hull parts</h4>
        <div class="rows">
          <div v-for="p in partsShown" :key="p.key" class="row arrive" :title="p.label">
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
          <div v-for="r in g.rows" :key="r.key" class="row" :class="{ 'row--long': (r.text?.length ?? 0) > 16 }" :title="`${r.label}: ${r.text ?? format(r.value, r.unit)}`">
            <span class="row__label">{{ r.label }}</span>
            <span class="row__value">{{ r.text ?? format(r.value) }}<span v-if="r.unit && !r.text" class="unit">{{ ` ${r.unit}` }}</span></span>
          </div>
        </div>
      </section>
      </div>
    </article>
  </section>
</template>

<style scoped>
.targets { position: relative; }
@media (min-width: 1200px) {
  .targets { display: grid; grid-template-columns: minmax(400px, 2fr) 3fr; align-items: start; gap: 40px; }
  .targets .ship { margin-top: 0; }
}
/* The figures get a column of their own: a Xeneon Edge is only 720 pixels high. */
@media (min-width: 1900px) {
  .targets { grid-template-columns: minmax(400px, 1fr) minmax(0, 3fr); }
  /* Stays while a long list scrolls. */
  .ship { position: sticky; top: 26px; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); align-items: start; gap: 40px; }
  .ship__data > .stat-group:first-child { margin-top: 0; }
}
@media (min-width: 2400px) {
  .ship__data .rows { grid-template-columns: repeat(3, minmax(0, 1fr)); }
}
.ship .toggle { margin-top: 8px; }
.row--long { grid-column: 1 / -1; }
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
.target__top { display: flex; grid-column: 1 / -1; align-items: center; justify-content: space-between; gap: 10px; min-width: 0; }
.target__name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; color: var(--color-lifted); }
.target__figure { white-space: nowrap; font-variant-numeric: tabular-nums; }
.danger {
  flex: none;
  padding: 1px 8px;
  font-size: 0.75rem;
  font-weight: 600;
  white-space: nowrap;
  color: var(--color-text);
  border: 1px solid var(--color-edge);
  border-radius: 4px;
}
.danger--high { color: var(--color-warning); border-color: currentColor; }
.danger--extreme { color: var(--color-danger-text); background: color-mix(in srgb, var(--color-danger) 14%, transparent); border-color: var(--color-danger); }
.sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
.danger--big { padding: 3px 12px; font-size: 1rem; }
.threat { margin-top: 12px; }
.threat__head { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 14px; margin-bottom: 6px; }
.threat__head h4 { margin: 0; }
.threat .tone--good { color: var(--color-success); }
.threat .tone--worse { color: var(--color-warning); }
/* Between the two, as the text one alone looks milder than the orange. */
.threat .tone--bad { color: color-mix(in srgb, var(--color-danger) 65%, var(--color-danger-text)); }
.threat p { margin: 6px 0 0; }
.ship { margin-top: 24px; }
.ship__head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
.ship__head h2 { margin: 0; font-size: 1.375rem; color: var(--color-strong); }
.stage { height: 260px; margin: 12px 0 16px; border: 1px solid var(--color-edge-faint); border-radius: var(--radius-control); overflow: hidden; }
.hero { display: flex; }
.tile { flex: 1; }
.vital { margin-left: 6px; font-size: 0.6875rem; font-weight: 600; color: var(--color-danger-text); }
</style>
