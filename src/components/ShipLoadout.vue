<script setup lang="ts">
// The loadouts of a ship: what each one is, which one it flies, and the way into the editor.
import { computed, onMounted, ref, watch } from "vue";
import { faArrowUpRightFromSquare, faCopy, faPen, faPlus, faTrash } from "@fortawesome/free-solid-svg-icons";
import DuotoneGlyph from "./DuotoneGlyph.vue";
import FaIcon from "./FaIcon.vue";
import LoadingCubes from "./LoadingCubes.vue";
import LoadingLine from "./LoadingLine.vue";
import LoadingRows from "./LoadingRows.vue";
import LoadoutEditor from "./LoadoutEditor.vue";
import LoadoutHolo from "./LoadoutHolo.vue";
import LoadoutSlots from "./LoadoutSlots.vue";
import ShipFigures from "./ShipFigures.vue";
import { totals } from "../lib/figures";
import { clusters, everyPlace, KINDS, kindsOf, locked, rowsOf, sectionsOf, type Place } from "../lib/fitting";
import { MISSILES_GLYPH, MODULE_GLYPH, QUANTUM_GLYPH, SHIELD_GLYPH, SHIP_GLYPH, WEAPONS_GLYPH, type Glyph } from "../lib/glyphs";
import type { HangarShip } from "../lib/hangar";
import { useLoadouts, type Loadout } from "../lib/loadout";
import { openUrl } from "../lib/open";

const props = defineProps<{ ship: HangarShip; /** There is room for the slots beside the hologram. */ wide: boolean }>();
/** The ship may hold more or less now: modules bring cargo space. */
const emit = defineEmits<{ changed: [] }>();

const state = useLoadouts(props.ship);
const { loadouts, problem, busy, load, opened, unread, show, draft, edit, fly, remove } = state;
onMounted(load);

const flown = computed(() => loadouts.value?.find((l) => l.active) ?? null);
const STOCK = "stock";
/** An id, or the stock parts; null: the one that is flown. */
const chosen = ref<string | null>(null);
const selected = computed(() => (chosen.value === STOCK ? null : (loadouts.value?.find((l) => l.id === chosen.value) ?? flown.value)));
/** What there is to see of a link is on another site. */
const linked = computed(() => selected.value?.kind === "link");
const title = computed(() => selected.value?.name || (selected.value ? "Loadout" : "As it comes"));
const read = () => loadouts.value && !linked.value && show(selected.value);
watch([selected, loadouts, () => !!draft.value], () => draft.value || read());

const sure = ref<string | null>(null);
async function twice(key: string, act: () => unknown) {
  if (sure.value !== key) {
    sure.value = key;
    return;
  }
  sure.value = null;
  await act();
}
const andTell = async (done: Promise<boolean>) => (await done) && emit("changed");

// ---- The one looked at -----------------------------------------------------------
const partsIn = (places: Place[]) => everyPlace(places).flatMap((p) => p.part ?? []);
/** What differs from the stock parts comes first. */
const sums = computed(() => {
  const all = opened.value ? totals(partsIn(opened.value.tree), partsIn(opened.value.stock)) : [];
  return [...all.filter((t) => t.change), ...all.filter((t) => !t.change)];
});
const stock = computed(() => new Map(everyPlace(opened.value?.stock ?? []).map((p) => [p.path, p.part?.id])));
const isOther = (p: Place) => p.crafted || stock.value.get(p.path) !== p.part?.id;
const sections = computed(() => (opened.value ? sectionsOf(opened.value.tree) : []));
const pickable = computed(() => !linked.value && !selected.value?.system);
const picks = computed(() => new Set(pickable.value ? sections.value.flatMap((s) => everyPlace(s.places)).filter((p) => !locked(p)).map((p) => p.path) : []));

const ICONS: Record<string, Glyph> = { modules: MODULE_GLYPH, travel: QUANTUM_GLYPH, weapons: WEAPONS_GLYPH, systems: SHIELD_GLYPH, missiles: MISSILES_GLYPH };
const SHORT: Record<string, string> = { missiles: "Missiles", systems: "Ship systems", travel: "Travel" };
const ORDER = ["modules", "weapons", "missiles", "systems", "travel"];
/** The parts by name. A mount is left out, unless it is another one than usual. */
const cards = computed(() => {
  const kinds = kindsOf(opened.value?.tree ?? []);
  return [...sections.value]
    .sort((a, b) => ORDER.indexOf(a.id) - ORDER.indexOf(b.id))
    .map((s) => {
      const parts = new Map<string, { name: string; count: number; other: boolean; colour?: string }>();
      for (const r of clusters(s.places).flatMap((c) => rowsOf(c))) {
        for (const p of r.places) {
          const other = isOther(p);
          if (!p.part || (r.holds && !other)) continue;
          const key = `${p.part.id}${other}`;
          const known = parts.get(key);
          if (known) known.count++;
          else parts.set(key, { name: p.part.name, count: 1, other, colour: KINDS[kinds.get(p.path) ?? ""]?.colour });
        }
      }
      return { id: s.id, title: SHORT[s.id] ?? s.title, parts: [...parts.values()] };
    })
    .filter((c) => c.parts.length);
});
const anyOther = computed(() => cards.value.some((c) => c.parts.some((p) => p.other)));
const what = (l: Loadout) => (l.system ? "From the game" : l.kind === "link" ? "Link to another site" : `${l.items.length} ${l.items.length === 1 ? "change" : "changes"}`);

// ---- Editing ---------------------------------------------------------------------
/** The slot the editor opens with. */
const first = ref<string | null>(null);
async function change(path: string | null = null) {
  first.value = path;
  await edit(selected.value);
}
function saved(id: string) {
  chosen.value = id;
  emit("changed");
}
</script>

<template>
  <LoadoutEditor v-if="draft" :ship="ship" :state="state" :first="first" :wide="wide" @saved="saved" />

  <section v-else class="loadout" :class="{ 'loadout--wide': wide }" aria-label="Loadouts">
    <LoadingLine :on="busy || (loadouts ? !linked && !opened && !unread : !problem)" />
    <div class="rail">
      <slot />
      <div class="rail__head">
        <h2 class="label">Loadouts</h2>
        <button class="btn btn--md" :disabled="busy" @click="((first = null), edit(null))"><FaIcon :icon="faPlus" /> New loadout</button>
      </div>
      <p v-if="problem" class="warn" role="alert">{{ problem }} <button v-if="!loadouts" class="btn btn--sm" @click="((problem = null), load())">Try again</button></p>
      <LoadingRows v-else-if="!loadouts" icon>Loading the loadouts…</LoadingRows>
      <TransitionGroup v-if="loadouts" tag="ul" name="list" appear class="rail__list">
        <li v-for="l in loadouts" :key="l.id" class="entry" :class="{ on: selected?.id === l.id }">
          <button class="entry__pick" :aria-pressed="selected?.id === l.id" @click="chosen = l.id">
            <span class="entry__icon"><FaIcon v-if="l.kind === 'link'" :icon="faArrowUpRightFromSquare" /><DuotoneGlyph v-else :glyph="WEAPONS_GLYPH" /></span>
            <span class="entry__text"><b :title="l.name">{{ l.name || "Loadout" }}</b><span>{{ what(l) }}</span></span>
          </button>
          <span v-if="l.active" class="tag tag--ok">Active</span>
          <button v-else class="btn btn--sm" :disabled="busy" @click="andTell(fly(l, true))">Make active</button>
        </li>
        <li key="stock" class="entry" :class="{ on: !selected }">
          <button class="entry__pick" :aria-pressed="!selected" @click="chosen = STOCK">
            <span class="entry__icon"><DuotoneGlyph :glyph="SHIP_GLYPH" /></span>
            <span class="entry__text"><b>As it comes</b><span>Stock parts</span></span>
          </button>
          <span v-if="!flown" class="tag tag--ok">Active</span>
          <button v-else class="btn btn--sm" :disabled="busy" @click="andTell(fly(flown, false))">Make active</button>
        </li>
      </TransitionGroup>
    </div>

    <section v-if="loadouts" class="shown pane" :aria-label="title">
      <div class="shown__head">
        <h2>{{ title }}</h2>
        <span v-if="selected ? selected.active : !flown" class="tag tag--ok">Active</span>
        <span class="spacer" />
        <template v-if="selected && !selected.system">
          <button class="btn btn--md btn--bare" :class="{ 'btn--icon': sure !== 'delete' }" :disabled="busy" :aria-label="sure === 'delete' ? `Really delete ${title}?` : `Delete ${title}`" title="Delete" @click="twice('delete', () => andTell(remove(selected!)))" @blur="sure = null"><FaIcon :icon="faTrash" /><template v-if="sure === 'delete'"> Really delete?</template></button>
        </template>
        <template v-if="linked">
          <button v-if="selected?.url" class="btn btn--md btn--primary" @click="openUrl(selected.url)">Open <FaIcon :icon="faArrowUpRightFromSquare" /></button>
        </template>
        <template v-else>
          <button v-if="selected" class="btn btn--md" :disabled="busy" @click="((first = null), edit(selected, true))"><FaIcon :icon="faCopy" /> Copy</button>
          <button v-if="!selected?.system" class="btn btn--md btn--primary" :disabled="busy" @click="change()"><FaIcon :icon="faPen" /> {{ selected ? "Edit" : "Change parts" }}</button>
        </template>
      </div>
      <p v-if="linked" class="sub">This loadout is on another site. The overlay can't show what is in it.</p>
      <p v-else-if="unread" class="warn" role="alert">{{ unread }} <button class="btn btn--sm" @click="read">Try again</button></p>
      <div v-else-if="!opened" class="shown__holo"><LoadingCubes>Loading the parts…</LoadingCubes></div>
      <template v-else>
        <p v-if="opened.refused.length" class="warn shown__refused">{{ opened.refused.length === 1 ? "One part no longer fits" : `${opened.refused.length} parts no longer fit` }} since a game update. Edit the loadout to see which.</p>
        <LoadoutHolo class="shown__holo" :slug="ship.slug" :name="ship.model" :image="ship.image" :tree="opened.tree" :picks="picks" @pick="change" />
        <section class="shown__sums" aria-label="Against stock">
          <h3 class="label">Against stock</h3>
          <ShipFigures :totals="sums" list />
        </section>
        <LoadoutSlots v-if="wide && pickable" class="shown__slots" :sections="sections" :marked="isOther" mark="Not a stock part" @pick="change" />
        <div v-else class="shown__cards">
          <section v-for="c in cards" :key="c.id">
            <h3><DuotoneGlyph :glyph="ICONS[c.id]" /> <span class="label">{{ c.title }}</span></h3>
            <div>
              <span v-for="p in c.parts" :key="p.name" class="tag" :class="{ 'tag--tint': p.other }" :title="p.name"><i :style="{ background: p.colour }" /><span>{{ p.name }}</span><small v-if="p.count > 1">×{{ p.count }}</small></span>
            </div>
          </section>
          <p v-if="anyOther" class="sub"><i class="tag tag--tint" /> Not a stock part</p>
        </div>
      </template>
    </section>
  </section>
</template>

<style scoped>
.loadout { position: relative; display: grid; flex: 1; grid-template-columns: 290px minmax(0, 1fr); gap: 20px; min-height: 0; padding: 18px 24px; }
.rail { display: flex; flex-direction: column; gap: 10px; min-width: 0; min-height: 0; overflow-y: auto; }
.rail p { margin: 0; }
.rail__head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
h2, h3 { margin: 0; }
.rail__list { display: grid; gap: 8px; margin: 0; padding: 0; list-style: none; }
.entry { display: flex; align-items: center; gap: 8px; padding-right: 12px; background: var(--color-control); border: 1px solid var(--color-edge-soft); border-radius: 12px; }
.entry.on { background: color-mix(in srgb, var(--color-primary) 14%, transparent); border-color: var(--color-primary); }
.entry__pick { display: flex; flex: 1; align-items: center; gap: 12px; min-width: 0; padding: 10px 0 10px 10px; font: inherit; text-align: left; color: inherit; background: none; border: 0; border-radius: 12px; cursor: pointer; }
.entry__pick:focus-visible { outline: 2px solid var(--color-primary); outline-offset: 1px; }
.entry__icon { display: grid; flex: none; place-content: center; width: 40px; height: 40px; font-size: 1.1875rem; line-height: 1; color: var(--color-text-dim); background: var(--color-well); border-radius: 6px; }
.on .entry__icon { color: var(--color-primary-tint); }
.entry__text { display: grid; min-width: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
.entry__text > * { overflow: hidden; line-height: 1.45; text-overflow: ellipsis; white-space: nowrap; }
.entry b { font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }

.shown { display: grid; grid-template: auto minmax(276px, 1fr) auto / minmax(0, 1fr) 244px; gap: 12px 16px; min-height: 0; padding: 12px 16px 14px; overflow-y: auto; }
.shown > * { grid-column: 1 / -1; }
.shown > p { margin: 0; }
.shown__head { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; min-width: 0; }
.shown__head h2 { overflow: hidden; font-family: var(--display); font-size: 1.25rem; font-weight: 500; line-height: 26px; text-overflow: ellipsis; white-space: nowrap; color: var(--color-lifted); }
.shown .shown__holo { position: relative; grid-column: 1; min-height: 220px; border: 1px solid var(--color-edge-soft); border-radius: 8px; }
.shown .shown__sums { display: flex; grid-column: 2; flex-direction: column; gap: 7px; min-height: 0; }
.shown__sums dl { flex: 1; }
.shown__cards { display: flex; flex-wrap: wrap; gap: 10px; }
.shown__cards section { display: grid; grid-template-columns: minmax(0, 1fr); flex: 1 1 178px; gap: 9px; align-content: start; min-width: 0; padding: 12px 14px; background: var(--color-well); border: 1px solid var(--color-edge-faint); border-radius: 8px; }
.shown__cards h3 { display: flex; align-items: center; gap: 8px; font-size: 0.9375rem; line-height: 1; color: var(--color-text-dim); }
.shown__cards section > div { display: flex; flex-wrap: wrap; gap: 6px; }
.shown__cards .tag { max-width: 100%; }
.shown__cards .tag > span { overflow: hidden; text-overflow: ellipsis; }
.shown__cards section i { flex: none; width: 8px; height: 8px; border-radius: 50%; }
.shown__cards small { font-size: 0.75rem; opacity: 0.85; }
.shown__cards p { display: flex; flex-basis: 100%; align-items: center; gap: 7px; margin: 0; font-size: 0.75rem; }
.shown__cards p i { width: 14px; height: 10px; padding: 0; }

@media (max-width: 900px) {
  .loadout { flex: none; grid-template-columns: minmax(0, 1fr); padding: 14px 16px 20px; }
  .rail, .shown { overflow: visible; }
  .shown { grid-template-rows: auto 300px auto; max-height: none; }
}
/* An upright Edge has the height to spare. */
@media (max-width: 900px) and (min-height: 1400px) {
  .shown { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto 540px auto; }
  .shown .shown__sums { grid-column: 1; }
}

.loadout--wide { grid-template-columns: 380px minmax(0, 1fr); gap: 24px; }
.loadout--wide .rail__head { order: 1; }
.loadout--wide .rail__list { order: 2; gap: 10px; }
.loadout--wide .rail > .loading-rows { order: 2; }
.loadout--wide .shown { grid-template: auto minmax(0, 1fr) / minmax(0, 1fr) clamp(240px, 12vw, 310px) clamp(560px, 30vw, 760px); gap: 14px 24px; max-height: none; padding: 0; overflow: visible; background: none; border: 0; border-radius: 0; }
.loadout--wide .shown__head { grid-column: 1 / 3; }
.loadout--wide .shown__holo { grid-area: 2 / 1; border-color: var(--color-edge); border-radius: 12px; }
.loadout--wide .shown__sums { grid-area: 2 / 2; }
.loadout--wide .shown__refused { grid-area: auto / 1 / auto / 3; }
.loadout--wide .shown__slots, .loadout--wide .shown__cards { grid-area: 1 / 3 / -1 / 4; align-content: start; min-height: 0; overflow-y: auto; }
.loadout--wide .shown__cards section { flex-basis: 100%; }
</style>
