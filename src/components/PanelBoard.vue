<script setup lang="ts">
// The dashboard's panels, laid out by src/lib/board.ts. While editing, they are
// dragged by their heading and sized by their corner, or both with arrow keys.
import { computed, onMounted, onUnmounted, reactive, ref, useTemplateRef, watch } from "vue";
import { faChevronDown, faChevronUp, faEyeSlash, faListCheck, faSquare, faUpDownLeftRight } from "@fortawesome/free-solid-svg-icons";
import DashPanel from "./DashPanel.vue";
import FaIcon from "./FaIcon.vue";
import type { TileName } from "./TileIcon.vue";
import { COLUMNS, GAP, MIN_HEIGHT, PANELS, VIEWS, WHENS, drop, fit, hasFrameChoice, isBoth, isHolo, isNow, isPicture, minColumns, place, placeSlots, shift, sizeOf, slotsFor, squeeze, type Cell, type PanelId } from "../lib/board";
import { TILES } from "../lib/shipActions";

export interface PanelState {
  shown: boolean;
  /** Not shown right now, but its column stays. */
  keep?: boolean;
  /** Belongs here, but there is nothing to show: says so instead. */
  missing?: boolean;
  meta?: string | null;
}

const props = defineProps<{ panels: Record<PanelId, PanelState>; editing: boolean; /** Fills the height it is given. */ fit: boolean; /** Which of the panels that have a `when` are there. */ inShip: boolean }>();
const cells = defineModel<Cell[]>({ required: true });

const root = useTemplateRef<HTMLElement>("root");
const width = ref(0);
const height = ref(0);
const heights = reactive(new Map<PanelId, number>());
const options = ref<PanelId | null>(null);

const wide = computed(() => sizeOf(width.value) === "wide");
const heightOf = (c: Cell) => c.h ?? heights.get(c.id) ?? 0;

/** A panel is being moved or sized, for which the unused columns come back. */
const arranging = ref(false);
watch(() => props.editing, () => (arranging.value = false));

const visible = (id: PanelId) => props.panels[id].shown || !!props.panels[id].missing;
const inUse = (c: Cell) => !c.hidden && isNow(c, props.inShip);
const onBoard = (c: Cell) => inUse(c) && (visible(c.id) || !!props.panels[c.id].keep);
const fitted = computed(() => fit(cells.value.filter(onBoard), width.value));
const layout = computed(() => {
  const { cells: placed, columns } = arranging.value ? { cells: fitted.value, columns: COLUMNS } : squeeze(fitted.value);
  return { columns, shown: placed.filter((c) => visible(c.id)) };
});
/** One column has too many panels over each other to fit. */
const slots = computed(() => props.fit && sizeOf(width.value) !== "narrow");
const slotSizes = computed(() => slotsFor(height.value));
const boxesOf = (all: Cell[]) =>
  slots.value
    ? placeSlots(fit(all.filter(inUse), width.value), height.value, (c) => visible(c.id))
    : place(all.filter((c) => inUse(c) && visible(c.id)), heightOf);
const boxes = computed(() => {
  if (!slots.value) return place(layout.value.shown, heightOf);
  // Across as squeezed, up and down as they share the height.
  const down = boxesOf(cells.value);
  return new Map(layout.value.shown.map((c) => [c.id, { ...down.get(c.id)!, x: c.x, w: c.w }]));
});
const column = computed(() => (width.value + GAP) / layout.value.columns);
const total = computed(() => Math.max(0, ...[...boxes.value.values()].map((b) => b.y + b.h)));

/** In the order of PANELS: a cell that changes places must not lose its element. */
const shown = computed(() =>
  PANELS.flatMap((panel) => {
    // With its own columns, not the squeezed ones: the tools change the saved layout.
    const cell = fitted.value.find((c) => c.id === panel.id);
    const box = boxes.value.get(panel.id);
    return cell && box ? [{ panel, cell, box, state: props.panels[panel.id] }] : [];
  }),
);

const px = (box: { x: number; w: number; y: number }) => ({
  left: `${box.x * column.value}px`,
  top: `${box.y}px`,
  width: `${box.w * column.value - GAP}px`,
});

const change = (id: PanelId, to: Partial<Cell>) => (cells.value = cells.value.map((c) => (c.id === id ? { ...c, ...to } : c)));

/** Set to be there only in the other case, it is gone from here: so are its options. */
function setWhen(id: PanelId, when: Cell["when"]) {
  if (!isNow({ when }, props.inShip)) options.value = null;
  change(id, { when });
}

function toggleItem(cell: Cell, item: string) {
  change(cell.id, { off: cell.off.includes(item) ? cell.off.filter((i) => i !== item) : [...cell.off, item] });
}

/** The chosen ones in their order, then the rest. */
const tileRows = (cell: Cell): TileName[] => [...cell.tiles, ...TILES.filter((t) => !cell.tiles.includes(t))];
function toggleTile(cell: Cell, tile: TileName) {
  change(cell.id, { tiles: cell.tiles.includes(tile) ? cell.tiles.filter((t) => t !== tile) : [...cell.tiles, tile] });
}
function moveTile(cell: Cell, tile: TileName, by: -1 | 1) {
  const tiles = [...cell.tiles];
  const from = tiles.indexOf(tile);
  if (from < 0 || !tiles[from + by]) return;
  [tiles[from], tiles[from + by]] = [tiles[from + by], tiles[from]];
  change(cell.id, { tiles });
}

/** Calls `move` from the first real movement until the pointer is up. */
function follow(from: PointerEvent, take: (e: PointerEvent) => void, end: () => void) {
  const move = (e: PointerEvent) => {
    if (!arranging.value && Math.hypot(e.clientX - from.clientX, e.clientY - from.clientY) < 4) return;
    arranging.value = true;
    take(e);
  };
  const stop = () => {
    arranging.value = false;
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", stop);
    window.removeEventListener("pointercancel", stop);
    end();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", stop);
  window.addEventListener("pointercancel", stop);
}

const dragged = ref<{ id: PanelId; left: number; top: number } | null>(null);
const sizing = ref<PanelId | null>(null);

function scrollAlong(e: PointerEvent) {
  const scroller = root.value!.closest("[data-scroll]")!;
  const { top, bottom } = scroller.getBoundingClientRect();
  if (e.clientY < top + 30) scroller.scrollTop -= 14;
  else if (e.clientY > bottom - 30) scroller.scrollTop += 14;
}

function startDrag(e: PointerEvent, id: PanelId) {
  const target = e.target as HTMLElement;
  if (!props.editing || !wide.value || e.button !== 0 || !target.closest(".dpanel__head")) return;
  if (target.closest("button:not(.cell__move)")) return;
  const cell = (e.currentTarget as HTMLElement).getBoundingClientRect();
  // Across as a share: its width changes if unused columns come back.
  const grip = { x: (e.clientX - cell.left) / cell.width, y: e.clientY - cell.top };
  follow(
    e,
    (m) => {
      options.value = null;
      scrollAlong(m);
      const area = root.value!.getBoundingClientRect();
      const left = m.clientX - grip.x * (boxes.value.get(id)!.w * column.value - GAP) - area.left;
      const top = m.clientY - grip.y - area.top;
      dragged.value = { id, left, top };
      cells.value = drop(cells.value, id, Math.round(left / column.value), top, boxesOf, onBoard);
    },
    () => (dragged.value = null),
  );
}

function startSize(e: PointerEvent, cell: Cell) {
  if (e.button !== 0) return;
  e.preventDefault();
  options.value = null;
  sizing.value = cell.id;
  const from = { x: e.clientX, y: e.clientY, w: cell.w, h: slots.value ? (cell.share / 12) * height.value : heightOf(cell) };
  follow(
    e,
    (m) => {
      if (slots.value) {
        const share = ((from.h + m.clientY - from.y) / height.value) * 12;
        const nearest = slotSizes.value.reduce((a, b) => (Math.abs(b.share - share) < Math.abs(a.share - share) ? b : a));
        size(cell, from.w + Math.round((m.clientX - from.x) / column.value), cell.h);
        return change(cell.id, { share: nearest.share });
      }
      const h = Math.max(MIN_HEIGHT, Math.round(from.h + m.clientY - from.y));
      // A sideways pull leaves the height to the content.
      const tall = cell.h !== null || Math.abs(m.clientY - from.y) > 12;
      size(cell, from.w + Math.round((m.clientX - from.x) / column.value), tall ? h : null);
    },
    () => (sizing.value = null),
  );
}

function size(cell: Cell, w: number, h: number | null) {
  const columns = Math.min(COLUMNS - cell.x, Math.max(minColumns(width.value), w));
  change(cell.id, wide.value ? { x: cell.x, w: columns, h } : { h });
}

const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

function moveKey(e: KeyboardEvent, cell: Cell) {
  const by = ARROWS[e.key];
  if (!by) return;
  e.preventDefault();
  arranging.value = true;
  if (by[0]) change(cell.id, { x: Math.min(COLUMNS - cell.w, Math.max(0, cell.x + by[0])) });
  else cells.value = shift(cells.value, cell.id, by[1] as -1 | 1, onBoard);
}

function sizeKey(e: KeyboardEvent, cell: Cell) {
  const by = ARROWS[e.key];
  if (!by) return;
  e.preventDefault();
  arranging.value = true;
  if (slots.value && by[1]) {
    const at = slotSizes.value.findIndex((s) => s.share >= cell.share);
    const next = slotSizes.value[at + by[1]];
    if (next) change(cell.id, { share: next.share });
    return;
  }
  size(cell, cell.w + by[0], by[1] ? Math.max(MIN_HEIGHT, heightOf(cell) + by[1] * GAP) : cell.h);
}

const watcher = new ResizeObserver((entries) => {
  for (const { target } of entries) {
    if (target === root.value) [width.value, height.value] = [target.clientWidth, target.clientHeight];
    else heights.set((target as HTMLElement).dataset.id as PanelId, (target as HTMLElement).offsetHeight);
  }
});
const vMeasure = {
  mounted: (el: HTMLElement) => watcher.observe(el),
  unmounted: (el: HTMLElement) => watcher.unobserve(el),
};
onMounted(() => {
  [width.value, height.value] = [root.value!.clientWidth, root.value!.clientHeight];
  watcher.observe(root.value!);
});
onUnmounted(() => watcher.disconnect());
</script>

<template>
  <div ref="root" class="cells" :class="{ 'cells--editing': editing, 'cells--fit': slots }" :style="{ height: slots ? undefined : `${total}px` }">
    <template v-if="width">
      <div v-if="dragged && boxes.get(dragged.id)" class="cells__target" :style="{ ...px(boxes.get(dragged.id)!), height: `${boxes.get(dragged.id)!.h}px` }" />
      <div
        v-for="{ panel, cell, box, state } in shown"
        :key="panel.id"
        v-measure
        @pointerdown="startDrag($event, panel.id)"
        :data-id="panel.id"
        class="cell"
        :class="{ slot: slots, 'cell--dragged': dragged?.id === panel.id, 'cell--sizing': sizing === panel.id, 'cell--open': options === panel.id }"
        :style="{
          ...px(box),
          ...(dragged?.id === panel.id && { left: `${dragged.left}px`, top: `${dragged.top}px` }),
          height: slots ? `${box.h}px` : cell.h === null ? undefined : `${cell.h}px`,
        }"
      >
        <DashPanel :title="panel.title" :meta="editing ? null : state.meta" :flush="isPicture(panel.id) && state.shown" :bare="!cell.framed && (state.shown || editing)">
          <template v-if="editing" #tools>
            <button v-if="wide" class="btn btn--xs btn--bare cell__move" :aria-label="`Move ${panel.title} with the arrow keys`" title="Drag to move" @keydown="moveKey($event, cell)" @blur="arranging = false">
              <FaIcon :icon="faUpDownLeftRight" />
            </button>
            <button v-if="hasFrameChoice(panel.id)" class="btn btn--xs btn--bare" :class="{ active: cell.framed }" :aria-pressed="cell.framed" :aria-label="`Frame around ${panel.title}`" title="With or without the frame" @click="change(panel.id, { framed: !cell.framed })">
              <FaIcon :icon="faSquare" />
            </button>
            <button v-if="panel.items.length || slots" class="btn btn--xs btn--bare" :class="{ active: options === panel.id }" :aria-expanded="options === panel.id" :aria-label="`Options of ${panel.title}`" :title="slots ? 'Height, and what it shows' : 'What it shows'" @click="options = options === panel.id ? null : panel.id">
              <FaIcon :icon="faListCheck" />
            </button>
            <button class="btn btn--xs btn--bare" :aria-label="`Hide ${panel.title}`" title="Hide" @click="change(panel.id, { hidden: true })"><FaIcon :icon="faEyeSlash" /></button>
          </template>
          <slot v-if="state.shown" :name="panel.id" />
          <p v-else class="cell__empty" :class="{ 'cell__empty--picture': isPicture(panel.id) }">{{ panel.empty }}</p>
        </DashPanel>
        <div v-if="editing && options === panel.id" class="cell__options arrive" role="group" :aria-label="`What ${panel.title} shows`">
          <p class="cell__when">{{ panel.empty }}</p>
          <div v-if="slots" class="cell__slots" role="group" :aria-label="`Height of ${panel.title}`">
            <button v-for="s in slotSizes" :key="s.share" class="btn btn--xs" :class="{ active: cell.share === s.share }" :aria-pressed="cell.share === s.share" @click="change(panel.id, { share: s.share })">{{ s.title }}</button>
          </div>
          <div v-if="isBoth(panel.id)" class="cell__slots" role="group" :aria-label="`When ${panel.title} is there`">
            <button v-for="s in WHENS" :key="s.id" class="btn btn--xs" :class="{ active: cell.when === s.id }" :aria-pressed="cell.when === s.id" @click="setWhen(panel.id, s.id)">{{ s.title }}</button>
          </div>
          <template v-if="panel.id === 'holo'">
            <label v-for="v in [{ view: null, title: 'Default view' }, ...VIEWS]" :key="v.title"><input type="radio" name="holo-view" :checked="cell.view === v.view" @change="change(panel.id, { view: v.view })" /> {{ v.title }}</label>
          </template>
          <label v-if="isHolo(panel.id)"><input type="checkbox" :checked="cell.spin" @change="change(panel.id, { spin: !cell.spin })" /> Turn by itself</label>
          <label v-for="item in panel.items" :key="item"><input type="checkbox" :checked="!cell.off.includes(item)" @change="toggleItem(cell, item)" /> {{ item }}</label>
          <div v-if="panel.id === 'ship'" class="tiles" role="group" aria-label="Buttons, in their order">
            <p class="cell__when">Buttons, in their order. Your ship or the game may not have all of them.</p>
            <div v-for="t in tileRows(cell)" :key="t" class="tiles__row">
              <label><input type="checkbox" :checked="cell.tiles.includes(t)" @change="toggleTile(cell, t)" /> {{ t }}</label>
              <template v-if="cell.tiles.includes(t)">
                <button class="btn btn--xs btn--bare" :aria-disabled="t === cell.tiles[0]" :aria-label="`Move ${t} up`" title="Up" @click="moveTile(cell, t, -1)"><FaIcon :icon="faChevronUp" /></button>
                <button class="btn btn--xs btn--bare" :aria-disabled="t === cell.tiles.at(-1)" :aria-label="`Move ${t} down`" title="Down" @click="moveTile(cell, t, 1)"><FaIcon :icon="faChevronDown" /></button>
              </template>
            </div>
          </div>
        </div>
        <button
          v-if="editing"
          class="cell__corner"
          :aria-label="`Size ${panel.title} with the arrow keys`"
          :title="slots ? 'Pull to size' : 'Pull to size. Double-click to fit the content.'"
          @pointerdown="startSize($event, cell)"
          @dblclick="slots || change(panel.id, { h: null })"
          @keydown="sizeKey($event, cell)"
          @blur="arranging = false"
        />
      </div>
    </template>
  </div>
</template>

<style scoped>
.cells { position: relative; }
/* The rest of the page, and under the customize bar too: there the panels stand as they do without it. */
.cells--fit { flex: 1 1 0; min-height: 0; margin-bottom: calc(-1 * var(--bar, 0px)); }
.cell__slots { display: flex; flex-wrap: wrap; gap: 6px; }
.cell { position: absolute; }
.cells__target { position: absolute; background: color-mix(in srgb, var(--color-primary) 12%, transparent); border: 1px dashed var(--color-primary); border-radius: 12px; }

.cells--editing .cell { transition: left 0.18s ease, top 0.18s ease, width 0.18s ease; }
.cells--editing .cell--sizing { transition: none; }
.cells--editing .cell--dragged { z-index: 3; opacity: 0.85; transition: none; }
.cells--editing .cell--open { z-index: 2; }
@media (prefers-reduced-motion: reduce) { .cells--editing .cell { transition: none; } }
.cells--editing :deep(.dpanel) { border-color: color-mix(in srgb, var(--color-primary) 50%, transparent); }
.cells--editing :deep(.dpanel__body) { pointer-events: none; user-select: none; }

.cells--editing :deep(.dpanel__head) { cursor: grab; touch-action: none; user-select: none; }
.cells--editing .cell--dragged :deep(.dpanel__head) { cursor: grabbing; }
.cell__move { cursor: inherit; }
.cell__empty { margin: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
.cell__empty--picture { min-height: 208px; }
.cell__when { margin: 0; color: var(--color-text-dim); }
.cell__options {
  position: absolute;
  top: 52px;
  left: 12px;
  right: 12px;
  display: grid;
  gap: 8px;
  max-height: min(440px, 60vh);
  overflow-y: auto;
  padding: 14px 16px;
  font-size: 0.8125rem;
  background: var(--color-gray-black);
  border: 1px solid var(--color-edge);
  border-radius: 10px;
  box-shadow: 0 12px 30px -8px rgb(0 0 0 / 0.9);
}
.cell__options label { display: flex; gap: 8px; align-items: center; cursor: pointer; }
.tiles { display: grid; gap: 4px; }
.tiles__row { display: flex; gap: 4px; align-items: center; min-height: 28px; }
.tiles__row label { flex: 1; min-width: 0; }
.tiles__row [aria-disabled="true"] { opacity: 0.35; cursor: default; }
.cell__options input { margin: 0; accent-color: var(--color-primary); }
.cell__corner {
  position: absolute;
  right: 0;
  bottom: 0;
  width: 26px;
  height: 26px;
  padding: 0;
  cursor: nwse-resize;
  touch-action: none;
  background: none;
  border: 0;
}
.cell__corner::after { content: ""; position: absolute; right: 6px; bottom: 6px; width: 9px; height: 9px; border: solid var(--color-primary); border-width: 0 2px 2px 0; border-radius: 0 0 5px; }
.cell__corner:focus-visible { outline: 2px solid var(--color-primary); border-radius: 8px; }
</style>
