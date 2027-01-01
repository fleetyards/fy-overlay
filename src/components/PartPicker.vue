<script setup lang="ts">
// What else fits into a slot, best first, and how each compares with what was in it.
import { computed, onMounted, onUnmounted, ref, shallowRef, useTemplateRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faCheck, faXmark } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import LoadingLine from "./LoadingLine.vue";
import LoadingRows from "./LoadingRows.vue";
import { changeOf, figuresOf, type Figure } from "../lib/figures";
import { above, partNote, slotSize, slotTitle, type Module, type Option, type Part, type Place } from "../lib/fitting";

const props = defineProps<{ place: Place; /** What was in the slot when the loadout was saved. */ saved?: Part; slug: string; tree: Place[]; /** For a slot that takes those. */ modules: Module[] | null; /** Slots like this one, itself first. */ same: Place[] }>();
const emit = defineEmits<{ part: [places: Place[], option: Option | null]; module: [id: string | null]; close: [] }>();

const options = shallowRef<Option[] | null>(null);
const problem = ref<string | null>(null);
const filter = ref("");
const everywhere = ref(true);
let gone = false;

async function look() {
  problem.value = null;
  try {
    const { hardpointId, stock } = props.place.slot;
    const found = await invoke<Option[]>("slot_parts", { slug: props.slug, slot: hardpointId, stock: stock?.id ?? null, above: above(props.tree, props.place.path).map((p) => p.slot.hardpointId) });
    if (!gone) options.value = found;
  } catch (e) {
    if (!gone) problem.value = String(e);
  }
}

const base = computed(() => props.saved ?? props.place.part);
const before = computed(() => new Map(figuresOf(base.value).map((f) => [f.key, f])));
const change = (f: Figure | undefined) => (f && before.value.has(f.key) ? changeOf(before.value.get(f.key), f) : null);
const all = computed(() => (options.value ?? []).map((option) => ({ option, part: option.component, figures: figuresOf(option.component) })));

/** Figures of the parts here, by what they are ranked with first. */
const sorts = computed(() => {
  const found = new Map<string, Figure>();
  for (const { figures } of all.value) for (const f of figures) if (!found.has(f.key)) found.set(f.key, f);
  return [...found.values()].slice(0, 5);
});
const chosen = ref<string | null>(null);
const sort = computed(() => sorts.value.find((s) => s.key === chosen.value) ?? sorts.value[0]);
const rows = computed(() => {
  const q = filter.value.trim().toLowerCase();
  const key = sort.value?.key;
  const worth = (f?: Figure) => (!f ? -Infinity : f.less ? -f.value : f.value);
  return all.value
    .map((r) => ({ ...r, figure: r.figures.find((f) => f.key === key), here: r.part.id === props.place.part?.id }))
    .filter((r) => `${r.part.name}\n${partNote(r.part)}`.toLowerCase().includes(q))
    .sort((a, b) => Number(b.here) - Number(a.here) || worth(b.figure) - worth(a.figure) || a.part.name.localeCompare(b.part.name));
});
const isStock = (p: Part) => p.id === props.place.slot.stock?.id;

/** The part pointed at, or else the new one in the slot, against what was there. */
const pointed = shallowRef<Part | null>(null);
const against = computed(() => {
  const part = pointed.value ?? props.place.part;
  if (!part || !base.value || part.id === base.value.id) return null;
  const figures = figuresOf(part).filter((f) => before.value.has(f.key));
  return figures.length ? { part, figures: figures.map((f) => ({ ...f, change: change(f) })) } : null;
});

const fitting = computed(() => (props.modules ?? []).filter((m) => m.slot === props.place.path));
/** The hull's own filler is no module to choose. */
const holdsModule = computed(() => fitting.value.some((m) => m.id === props.place.part?.id));
const pick = (option: Option | null) => emit("part", everywhere.value ? props.same : [props.place], option);
const holds = computed(() => (!props.place.part ? "Empty" : base.value?.id === props.place.part.id ? `${props.place.part.name} is in it` : `${base.value?.name} when you last saved`));

const root = useTemplateRef<HTMLElement>("root");
onMounted(() => {
  if (!props.modules) void look();
  root.value?.focus({ preventScroll: true });
});
onUnmounted(() => (gone = true));
</script>

<template>
  <aside ref="root" class="picker pane" tabindex="-1" :aria-label="`Parts for ${slotTitle(place.slot.name)}`" @keydown.esc.stop="emit('close')">
    <div class="picker__top">
      <span v-if="slotSize(place.slot)" class="size">{{ slotSize(place.slot) }}</span>
      <div class="picker__title">
        <h2>{{ slotTitle(place.slot.name) }}</h2>
        <span>{{ holds }}</span>
      </div>
      <button class="btn btn--md btn--bare btn--icon" aria-label="Close the parts" title="Close (Esc)" @click="emit('close')"><FaIcon :icon="faXmark" /></button>
    </div>
    <label v-if="same.length > 1" class="picker__same"><input v-model="everywhere" type="checkbox" /> {{ same.length === 2 ? "Both slots like this" : `All ${same.length} slots like this` }}</label>
    <ul v-if="modules">
      <li v-if="holdsModule"><button @click="emit('module', null)"><span class="name"><b>Leave empty</b></span></button></li>
      <li v-for="m in fitting" :key="m.id">
        <button :class="{ on: m.id === place.part?.id }" :aria-pressed="m.id === place.part?.id" @click="emit('module', m.id)"><span class="name"><b>{{ m.name }}</b></span><FaIcon v-if="m.id === place.part?.id" :icon="faCheck" class="check" /></button>
      </li>
    </ul>
    <p v-else-if="problem" class="warn note" role="alert">{{ problem }} <button class="btn btn--sm" @click="look">Try again</button></p>
    <div v-else-if="!options" class="picker__wait"><LoadingLine on /><LoadingRows :count="6">Loading the parts…</LoadingRows></div>
    <template v-else>
      <div v-if="options.length > 8 || sorts.length > 1" class="picker__tools">
        <input v-if="options.length > 8" v-model="filter" class="text" placeholder="Filter by name, class or grade" aria-label="Filter parts" spellcheck="false" autocomplete="off" />
        <div v-if="sorts.length > 1" class="picker__sorts" role="group" aria-label="Best first by">
          <span>Best by</span>
          <button v-for="s in sorts" :key="s.key" :class="{ on: s.key === sort?.key }" :aria-pressed="s.key === sort?.key" @click="chosen = s.key">{{ s.label }}</button>
        </div>
      </div>
      <ul @pointerleave="pointed = null">
        <li v-for="(r, i) in rows" :key="r.part.id" class="settle" :style="{ '--i': i }">
          <button :class="{ on: r.here }" :aria-pressed="r.here" @click="pick(r.option)" @pointerenter="pointed = r.part" @focus="pointed = r.part">
            <span class="name"><b>{{ r.part.name }}</b><span>{{ [partNote(r.part), isStock(r.part) ? "Stock" : null].filter(Boolean).join(" · ") }}</span></span>
            <span v-if="r.figure" class="value">{{ r.figure.text }}</span>
            <span class="end"><FaIcon v-if="r.here" :icon="faCheck" class="check" /><template v-else-if="r.figure && before.has(r.figure.key)"><span v-if="change(r.figure)" :class="change(r.figure)!.better ? 'better' : 'worse'">{{ change(r.figure)!.text }}</span><span v-else class="even">=</span></template></span>
          </button>
        </li>
        <li v-if="place.part && !filter"><button @click="pick(null)"><span class="name"><b>Leave empty</b></span></button></li>
        <li v-if="!rows.length" class="sub note">Nothing matches.</li>
      </ul>
    </template>
    <div v-if="against" class="picker__against">
      <h3 class="label">{{ against.part.name }} against {{ base!.name }}</h3>
      <dl>
        <div v-for="f in against.figures" :key="f.key">
          <dt>{{ f.label }}</dt>
          <dd>{{ f.text }} <span v-if="f.change" :class="f.change.better ? 'better' : 'worse'">{{ f.change.text }}</span><span v-else class="even">=</span></dd>
        </div>
      </dl>
    </div>
  </aside>
</template>

<style scoped>
.picker { display: flex; flex-direction: column; min-height: 0; overflow: hidden; outline: none; }
.picker__top { display: flex; flex: none; align-items: center; gap: 10px; padding: 12px 10px 10px 14px; }
.picker__title { display: grid; flex: 1; min-width: 0; }
.picker__title > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
h2 { margin: 0; font-size: 0.9375rem; font-weight: 600; line-height: 20px; color: var(--color-lifted); }
.picker__title span { font-size: 0.75rem; color: var(--color-text-dim); }
.picker__same { display: flex; flex: none; align-items: center; gap: 8px; margin: 0 14px 10px; font-size: 0.8125rem; cursor: pointer; }
.picker__same input { width: 16px; height: 16px; margin: 0; accent-color: var(--color-primary); }
.picker__tools { display: flex; flex: none; flex-wrap: wrap; gap: 10px 14px; padding: 0 14px 12px; border-bottom: 1px solid var(--color-edge-soft); }
.picker__tools .text { flex: 1 1 240px; min-height: var(--field, 36px); }
.picker__sorts { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; font-size: 0.75rem; color: var(--color-text-dim); }
.picker__sorts button { height: 28px; padding: 0 10px; font: inherit; font-size: 0.8125rem; line-height: 1; color: var(--color-text); background: none; border: 1px solid var(--color-edge-soft); border-radius: 8px; cursor: pointer; }
.picker__sorts button:hover { color: var(--color-lifted); border-color: var(--color-edge); }
.picker__sorts button.on { color: var(--color-strong); background: color-mix(in srgb, var(--color-primary) 28%, transparent); border-color: var(--color-primary); }
.picker__sorts button:focus-visible { outline: 2px solid var(--color-primary); outline-offset: 1px; }
.picker__wait { position: relative; padding: 14px; }
.note { margin: 6px 14px 14px; }
ul { display: flex; flex: 1; flex-direction: column; gap: 2px; min-height: 120px; margin: 0; padding: 6px; overflow-y: auto; list-style: none; }
li button { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 46px; padding: 4px 12px; font: inherit; font-size: 0.875rem; text-align: left; color: var(--color-lifted); background: none; border: 1px solid transparent; border-radius: 6px; cursor: pointer; }
li button:hover, li button:focus-visible { outline: none; background: var(--color-control-hover); border-color: var(--color-edge); }
li button.on { background: color-mix(in srgb, var(--color-primary) 14%, transparent); border-color: var(--color-primary); }
.name { display: grid; flex: 1; min-width: 0; }
.name > * { overflow: hidden; line-height: 1.35; text-overflow: ellipsis; white-space: nowrap; }
.name b { font-weight: 600; }
.name span { font-size: 0.75rem; color: var(--color-text-dim); }
.value { flex: none; font-variant-numeric: tabular-nums; }
.end { flex: none; width: 48px; text-align: right; }
.check { color: var(--color-primary-tint); }
.picker__against { flex: none; padding: 11px 14px 13px; background: var(--color-page); border-top: 1px solid var(--color-edge-soft); }
h3 { margin: 0 0 6px; letter-spacing: 0.08em; }
dl { display: grid; grid-template-columns: repeat(auto-fit, minmax(160px, 1fr)); gap: 0 20px; margin: 0; }
dl div { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; padding: 4px 0; font-size: 0.8125rem; border-bottom: 1px solid var(--color-edge-faint); }
dt { color: var(--color-text-dim); }
dd { display: flex; align-items: baseline; gap: 7px; margin: 0; white-space: nowrap; font-variant-numeric: tabular-nums; color: var(--color-lifted); }
html.edge .picker li button { min-height: calc(var(--tap) + 6px); font-size: 1rem; }
html.edge .picker .picker__sorts button { height: calc(var(--tap) - 8px); padding: 0 13px; font-size: 0.875rem; }
html.edge .picker .picker__same { min-height: calc(var(--tap) - 8px); font-size: 0.9375rem; }
html.edge .picker .picker__same input { width: 22px; height: 22px; }
</style>
