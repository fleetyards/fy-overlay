<script setup lang="ts">
// Changing a loadout: the slots, the hologram, what changed, and the parts for the slot that is open.
import { computed, nextTick, ref } from "vue";
import { faArrowLeft, faArrowRight, faFloppyDisk, faPen, faRotateLeft } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import LoadoutHolo from "./LoadoutHolo.vue";
import LoadoutSlots from "./LoadoutSlots.vue";
import PartPicker from "./PartPicker.vue";
import ShipFigures from "./ShipFigures.vue";
import { edge } from "../lib/edge";
import { vFade } from "../lib/fade";
import { changeOf, figuresOf, totals } from "../lib/figures";
import { everyPlace, isModule, KINDS, kindsOf, locked, REASONS, slotSize, slotTitle, type Option, type Place } from "../lib/fitting";
import { shipTitle, type HangarShip } from "../lib/hangar";
import type { useLoadouts } from "../lib/loadout";

const props = defineProps<{ ship: HangarShip; state: ReturnType<typeof useLoadouts>; /** The slot to start with. */ first: string | null; /** There is room for a column of figures and one of parts. */ wide: boolean }>();
const emit = defineEmits<{ saved: [id: string] }>();

const { problem, busy, draft, close, tree, savedTree, sections, refused, changed, isChanged, swaps, undo, same, fitPart, fitModule, save } = props.state;

const listed = computed(() => sections.value.flatMap((s) => everyPlace(s.places)));
const picks = computed(() => new Set(listed.value.filter((p) => !locked(p)).map((p) => p.path)));
const open = ref<string | null>(props.first && picks.value.has(props.first) ? props.first : null);
const place = computed(() => (open.value && picks.value.has(open.value) ? (everyPlace(tree.value).find((p) => p.path === open.value) ?? null) : null));
const saved = computed(() => new Map(everyPlace(savedTree.value).map((p) => [p.path, p.part])));
const partsIn = (places: Place[]) => everyPlace(places).flatMap((p) => p.part ?? []);
const sums = computed(() => totals(partsIn(tree.value), partsIn(savedTree.value)));

const kinds = computed(() => kindsOf(tree.value));
const changes = computed(() =>
  swaps.value.map((swap) => {
    const before = figuresOf(swap.was?.part);
    const after = figuresOf(swap.now.part);
    const figures = (after.length ? after : before).flatMap((f) => {
      const [was, now] = [before.find((b) => b.key === f.key), after.find((a) => a.key === f.key)];
      // Two parts of another kind have nothing to compare.
      return before.length && after.length && !was ? [] : [{ key: f.key, label: f.label, text: now?.text ?? "–", change: was && now ? changeOf(was, now) : null }];
    });
    return { swap, title: KINDS[kinds.value.get(swap.now.path) ?? ""]?.one ?? slotTitle(swap.now.slot.name), figures };
  }),
);
/** The name is one too. */
const unsaved = computed(() => swaps.value.reduce((n, s) => n + s.places.length, 0) + (draft.value && draft.value.name.trim() !== draft.value.savedName ? 1 : 0));

/** Where the parts have a place of their own, they stay for the next look. */
const stays = computed(() => edge.value !== null || props.wide);
async function shut() {
  const path = open.value;
  open.value = null;
  await nextTick();
  if (path) document.querySelector<HTMLElement>(`[data-slot="${CSS.escape(path)}"]`)?.focus({ preventScroll: true });
}
function pickPart(places: Place[], option: Option | null) {
  fitPart(places, option);
  if (!stays.value) void shut();
}
function pickModule(id: string | null) {
  if (place.value) fitModule(place.value, id);
  if (!stays.value) void shut();
}
const sure = ref(false);
function leave() {
  if (changed.value && !sure.value) sure.value = true;
  else close();
}
async function keep() {
  const id = await save();
  if (!id) return;
  emit("saved", id);
  close();
}
</script>

<template>
  <section v-if="draft" class="editor" :class="{ 'editor--picking': place }" aria-label="Changing a loadout">
    <form class="bar" @submit.prevent="keep">
      <button class="btn btn--md btn--icon" type="button" aria-label="Back to the loadouts" title="Back to the loadouts" :disabled="busy" @click="leave"><FaIcon :icon="faArrowLeft" /></button>
      <img v-if="ship.art ?? ship.image" v-fade :src="(ship.art ?? ship.image)!" alt="" />
      <div class="bar__name">
        <span>{{ [shipTitle(ship), ship.name ? ship.model : null].filter(Boolean).join(" · ") }}</span>
        <label><input v-model="draft.name" placeholder="Name (optional)" aria-label="Name of the loadout" maxlength="200" spellcheck="false" autocomplete="off" /> <FaIcon :icon="faPen" /></label>
      </div>
      <span class="bar__count" :class="{ on: unsaved }" role="status">{{ unsaved ? `${unsaved} unsaved ${unsaved === 1 ? "change" : "changes"}` : "Nothing changed yet" }}</span>
      <div class="bar__end">
        <button class="btn btn--md" :class="{ 'btn--bare': !sure }" type="button" :disabled="busy" @click="leave" @blur="sure = false">{{ sure ? "Drop the changes?" : "Cancel" }}</button>
        <button class="btn btn--md btn--primary" type="submit" :disabled="busy || !(changed || refused.length || !draft.id)"><FaIcon :icon="faFloppyDisk" /> {{ busy ? "Saving…" : "Save" }}</button>
      </div>
      <p v-if="problem" class="warn bar__problem" role="alert">{{ problem }}</p>
    </form>

    <ShipFigures class="sums" :totals="sums" :list="wide" tell />

    <div class="slots-column">
      <div v-if="refused.length" class="refused">
        <p class="warn">No longer fits since a game update. Saving takes it out.</p>
        <ul><li v-for="r in refused" :key="r.slotPath" class="sub">{{ r.itemName ?? "Empty slot" }} ({{ r.slotPath.split("/").map(slotTitle).join(" › ") }}): {{ REASONS[r.code] ?? r.code }}</li></ul>
      </div>
      <LoadoutSlots :sections="sections" :open="place?.path" :marked="isChanged" mark="Changed" @pick="open = open === $event ? null : $event" />
    </div>

    <LoadoutHolo class="holo" :slug="ship.slug" :name="ship.model" :image="ship.image" :tree="tree" :open="place?.path" :picks="picks" @pick="open = $event" />

    <PartPicker v-if="place" :key="place.path" class="beside" :place="place" :saved="saved.get(place.path)" :slug="ship.slug" :tree="tree" :modules="isModule(place) ? draft.known.modules : null" :same="same(place)" @part="pickPart" @module="pickModule" @close="shut" />
    <aside v-else class="beside pane changes" aria-label="Changed since you saved">
      <h2 class="label">Changed since you saved</h2>
      <p v-if="!changes.length" class="sub">Nothing yet.</p>
      <TransitionGroup name="list" appear>
        <section v-for="c in changes" :key="c.swap.now.path">
          <div class="change">
            <span v-if="slotSize(c.swap.now.slot)" class="size">{{ slotSize(c.swap.now.slot) }}</span>
            <div class="change__text">
              <span>{{ c.title }}<template v-if="c.swap.places.length > 1"> ×{{ c.swap.places.length }}</template></span>
              <b><span>{{ c.swap.was?.part?.name ?? "Empty" }}</span> <FaIcon :icon="faArrowRight" /> {{ c.swap.now.part?.name ?? "Empty" }}</b>
            </div>
            <button class="btn btn--sm btn--bare" :aria-label="`Undo: ${c.title}`" @click="undo(c.swap)"><FaIcon :icon="faRotateLeft" /> Undo</button>
          </div>
          <dl v-if="c.figures.length">
            <div v-for="f in c.figures" :key="f.key"><dt>{{ f.label }}</dt><dd>{{ f.text }} <span v-if="f.change" :class="f.change.better ? 'better' : 'worse'">{{ f.change.text }}</span><span v-else class="even">=</span></dd></div>
          </dl>
        </section>
      </TransitionGroup>
      <div class="changes__foot">
        <p>Pick a slot, or a part on the hologram, to swap it.</p>
        <p class="sub">The figures are those of each part by itself, crafted ones as if they weren't. Power sharing is not included.</p>
      </div>
    </aside>
  </section>
</template>

<style scoped>
.editor { display: grid; flex: 1; grid-template: "bar bar" auto "sums sums" auto "slots holo" 206px "slots side" minmax(0, 1fr) / minmax(0, 1fr) 420px; column-gap: 20px; min-height: 0; padding: 0 24px 16px; }
.bar { display: flex; grid-area: bar; flex-wrap: wrap; align-items: center; gap: 8px 14px; min-height: 64px; margin: 0 -24px; padding: 8px 24px; background: var(--color-panel); border-bottom: 1px solid var(--color-edge-soft); }
.bar img { width: 72px; height: 40px; object-fit: cover; border-radius: 6px; }
.bar__name { display: grid; flex: 1 1 220px; min-width: 0; font-size: 0.75rem; color: var(--color-text-dim); }
.bar__name > span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.bar__name label { display: flex; align-items: center; gap: 8px; min-width: 0; }
.bar__name input { width: 100%; max-width: 300px; height: 28px; min-width: 0; padding: 0; font-family: var(--display); font-size: 1.125rem; font-weight: 500; color: var(--color-lifted); text-overflow: ellipsis; background: none; border: 0; border-bottom: 1px dashed var(--color-edge); }
.bar__name input:focus { outline: none; border-bottom: 1px solid var(--color-primary); }
.bar__count { font-size: 0.8125rem; color: var(--color-text-dim); }
.bar__count.on { color: var(--color-primary-tint); }
.bar__end { display: flex; gap: 8px; }
.bar__problem { flex-basis: 100%; margin: 0; font-size: 0.875rem; }
.sums { grid-area: sums; margin-top: 12px; }
.slots-column { grid-area: slots; min-width: 0; min-height: 0; margin-top: 16px; padding-right: 4px; overflow-y: auto; }
.refused { margin-bottom: 14px; }
.refused p, .refused ul { margin: 0; }
.refused ul { padding: 0; list-style: none; }
.holo { grid-area: holo; margin-top: 16px; border: 1px solid var(--color-edge); border-radius: 12px 12px 0 0; }
.holo.lholo--big { margin: 0; border-radius: 0; }
.beside { grid-area: side; min-height: 0; }
.changes { display: flex; flex-direction: column; overflow-y: auto; border-top: 0; border-radius: 0 0 12px 12px; }
.changes h2 { margin: 0; padding: 12px 16px 4px; }
.changes > p { margin: 4px 16px; }
.change { display: flex; align-items: center; gap: 12px; padding: 6px 8px 6px 16px; }
.change__text { display: grid; flex: 1; min-width: 0; font-size: 0.75rem; color: var(--color-text-dim); }
.change__text b { font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); overflow-wrap: anywhere; }
.change__text b span { font-weight: 400; color: var(--color-text-dim); }
.change__text b .fa-icon { width: 11px; margin: 0 2px; color: var(--color-text-dim); }
.changes dl { margin: 0 16px 8px; }
.changes dl div { display: flex; align-items: baseline; justify-content: space-between; padding: 5px 0; font-size: 0.8125rem; border-bottom: 1px solid var(--color-edge-faint); }
.changes dt { color: var(--color-text-dim); }
.changes dd { display: flex; align-items: baseline; gap: 8px; margin: 0; font-variant-numeric: tabular-nums; color: var(--color-lifted); }
.changes__foot { display: grid; gap: 4px; margin-top: auto; padding: 9px 16px 11px; border-top: 1px solid var(--color-edge-soft); }
.changes__foot p { margin: 0; font-size: 0.8125rem; }
.changes__foot .sub { font-size: 0.75rem; }

/* The parts take the place of the hologram, which is as good as no place at this size. */
@media (min-width: 901px) and (max-width: 1899px) {
  .editor--picking .holo:not(.lholo--big) { display: none; }
  .editor--picking .beside { grid-area: 3 / 2 / 5 / 3; margin-top: 16px; }
}
@media (min-width: 901px) and (max-width: 1099px) {
  .editor { grid-template-columns: minmax(0, 1fr) 340px; }
}
/* One column; the parts for a slot cover the others. */
@media (max-width: 900px) {
  .editor { flex: none; grid-template: "bar" auto "sums" auto "slots" auto "holo" 280px "side" auto / minmax(0, 1fr); padding: 0 16px 20px; }
  .bar { position: sticky; top: 0; z-index: 5; margin: 0 -16px; padding: 8px 16px; }
  .bar img, .bar__count { display: none; }
  .slots-column { overflow: visible; }
}
@media (max-width: 900px) and (max-height: 1399px) {
  .editor--picking { flex: 1; grid-template: "bar" auto "side" minmax(0, 1fr) / minmax(0, 1fr); padding-bottom: 0; }
  .editor--picking .sums, .editor--picking .slots-column, .editor--picking .holo:not(.lholo--big) { display: none; }
  .editor--picking .beside { margin: 0 -16px; border-width: 0; border-radius: 0; }
}
/* An upright Edge: all of it below one another. */
@media (max-width: 900px) and (min-height: 1400px) {
  .editor { flex: 1; grid-template: "bar" auto "holo" 520px "sums" auto "slots" auto "side" minmax(420px, 1fr) / minmax(0, 1fr); gap: 4px; }
  .bar__count { display: block; }
  .holo, .beside { border: 1px solid var(--color-edge); border-radius: 12px; }
  .beside { margin-top: 12px; }
}
@media (min-width: 1900px) {
  .editor { grid-template: "bar holo slots side" auto "sums holo slots side" minmax(0, 1fr) / clamp(280px, 12.5vw, 320px) minmax(0, 1fr) clamp(540px, 29vw, 740px) clamp(380px, 19vw, 480px); column-gap: 24px; padding: 18px 24px; }
  .bar { align-content: flex-start; margin: 0; padding: 0; background: none; border: 0; }
  .bar img { display: none; }
  .bar__count { order: 1; flex: 1 1 100%; }
  .bar__end { order: 2; flex: 1 1 100%; }
  .bar__end .btn { flex: 1; }
  .sums { overflow-y: auto; }
  .slots-column, .holo { margin-top: 0; }
  .holo, .beside { border: 1px solid var(--color-edge); border-radius: 12px; }
}
html.edge .bar__name { font-size: 0.875rem; }
html.edge .bar__name input { height: 40px; }
</style>
