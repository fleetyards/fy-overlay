<script setup lang="ts">
// The ship's cargo grid with what it carries in crates. Where the player stands a crate is
// kept on Fleetyards, and the website shows it there too.
import { computed, onMounted, onUnmounted, ref, shallowRef, useTemplateRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faArrowsRotate, faBoxesStacked } from "@fortawesome/free-solid-svg-icons";
import CargoLoad from "./CargoLoad.vue";
import FaIcon from "./FaIcon.vue";
import type { useCargo } from "../lib/cargo";
import type { PinnedPlacement } from "../lib/grid/arrangement";
import { CARGO_SIZES, CONTAINER_DEFS, type CargoHold, type GridItem } from "../lib/grid/containers";
import { coloursOf, crates, drawable, stow, thingKey, thingOf } from "../lib/grid/load";
import { containerLooks, loadModel, modelOf, type Look } from "../lib/grid/models";
import { pack, placementsOf, type Crate, type Lifted, type Target } from "../lib/grid/pack";
import { gridScene, type GridScene } from "../lib/grid/scene";
import type { HangarShip } from "../lib/hangar";
import { paint } from "../lib/theme";

const props = defineProps<{ ship: HangarShip; state: ReturnType<typeof useCargo>; /** What is on board is listed beside it. */ wide: boolean }>();

interface Shapes {
  sizes: Record<string, number[] | null>;
  things: Record<string, { name: string; cells: { x: number; y: number; z: number } | null; volume: number | null; model: string | null; frame: string | null }>;
}

const { cargo, problem, busy, load, change } = props.state;
const colour = computed(() => coloursOf(cargo.value?.stock ?? []));
const holds = shallowRef<CargoHold[] | null>(null);
const shapes = shallowRef<Shapes | null>(null);
const failed = ref<string | null>(null);
const pending = shallowRef<PinnedPlacement[] | null>(null);
const arranging = ref(false);

async function loadHolds() {
  try {
    const found = await invoke<{ hull: CargoHold[] | null; modules: { id: string; holds: CargoHold[] | null }[] }>("ship_holds", { slug: props.ship.slug });
    holds.value = [...(found.hull ?? []), ...found.modules.filter((m) => props.ship.moduleIds.includes(m.id)).flatMap((m) => m.holds ?? [])];
  } catch (e) {
    failed.value = String(e);
  }
}

const wanted = computed(() => {
  const stock = cargo.value?.stock;
  if (!stock) return null;
  const commodities = [...new Set(stock.flatMap((l) => (l.item?.type === "Commodity" && l.item.slug ? [l.item.slug] : [])))].sort();
  const things = [...new Set(stock.flatMap((l) => thingOf(l) ?? []).map(thingKey))].sort();
  return JSON.stringify({ commodities, things });
});
let asked = 0;
async function loadShapes() {
  if (!wanted.value) return;
  const mine = ++asked;
  failed.value = null;
  try {
    const found = await invoke<Shapes>("cargo_shapes", JSON.parse(wanted.value));
    if (mine === asked) shapes.value = found;
  } catch (e) {
    if (mine === asked) failed.value = String(e);
  }
}
watch(wanted, loadShapes, { immediate: true });

function itemOf(thing: { kind: string; slug: string }): GridItem | undefined {
  const id = thingKey(thing as Parameters<typeof thingKey>[0]);
  const found = shapes.value?.things[id];
  const cells = thing.kind === "component" ? found?.cells : CONTAINER_DEFS.find((d) => d.size === found?.volume);
  return found && cells ? { id, name: found.name, cells: { x: cells.x, y: cells.y, z: cells.z } } : undefined;
}
function sizesOf(commodity?: string) {
  const offered = CARGO_SIZES.filter((s) => commodity && shapes.value?.sizes[commodity]?.includes(s));
  return offered.length ? offered : CARGO_SIZES;
}

const goods = computed(() => (cargo.value && shapes.value ? stow(cargo.value.stock, itemOf) : []));
const requests = computed(() => (holds.value?.length ? drawable(crates(goods.value, sizesOf, holds.value)) : []));
/** Every lot of a position has the position's placements, so each is read once. */
const stored = computed(() => {
  const once = new Map((cargo.value?.stock ?? []).map((l) => [l.id, l.placements ?? []]));
  return [...once].flatMap(([positionId, all]) => all.map((p): PinnedPlacement => ({ ...p, positionId })));
});
const packed = computed(() => (holds.value && cargo.value && shapes.value ? pack(holds.value, requests.value, pending.value ?? stored.value) : null));
const left = computed(() => packed.value?.left.reduce((sum, r) => sum + r.size * r.quantity, 0) ?? 0);
/** Only those drawn here: the others keep where they stand. */
const drawn = computed(() => [...new Set(goods.value.flatMap((g) => g.positionId ?? []))]);
/** Of the grid; the personal storage is no part of it. */
const used = computed(() => goods.value.reduce((sum, g) => sum + g.scu, 0) - left.value);
const placedByHand = computed(() => stored.value.some((p) => drawn.value.includes(p.positionId)));

async function save(placements: PinnedPlacement[]) {
  pending.value = placements;
  await change("ship_cargo_arrange", { layout: { positionIds: drawn.value, placements } });
  pending.value = null;
}
function moved(lifted: Lifted, target: Target) {
  // One at a time: the next is reckoned from where the last one was kept.
  if (packed.value && !busy.value) void save(placementsOf(packed.value, lifted, target));
}

const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
let scene: GridScene | null = null;
/** More models than this are too much for a graphics card with a game on it: then only the things are drawn as themselves. */
const MODELS = 250;
/** As on the website: what isn't there by then is drawn as a plain box first. */
const PATIENCE = 4000;
let lookOf: Awaited<ReturnType<typeof containerLooks>> | null = null;
function lookOfCrate(crate: Crate): Look | undefined {
  if (!crate.item) return lookOf?.(crate.size, goods.value[crate.goods]?.commodity);
  const found = shapes.value?.things[crate.item.id];
  // A storage container without a model of its own still looks like the cargo of its size.
  if (found?.model) return { url: found.model, frame: found.frame ?? undefined, thing: true };
  return crate.item.id.startsWith("equipment/") ? lookOf?.(crate.size) : undefined;
}
/** What to draw each crate as. */
function looksOf(all: Crate[]): Map<Crate, Look> {
  const few = all.length > MODELS ? all.filter((c) => c.item) : all;
  return new Map(few.length > MODELS ? [] : few.flatMap((c) => { const look = lookOfCrate(c); return look ? [[c, look] as const] : []; }));
}
const settled = ref(false);
let showing = 0;
async function show() {
  if (!packed.value || !scene) return;
  const mine = ++showing;
  const all = packed.value.holds.flatMap((h) => h.crates);
  const draw = (looks: Map<Crate, Look> | null) => {
    if (mine !== showing || !packed.value) return;
    const model = (c: Crate) => { const look = looks?.get(c); return (look && modelOf(look)) ?? null; };
    scene?.show(packed.value, goods.value.map((g) => colour.value(g.label)), paint.value.tint, looks && model);
    settled.value ||= !!looks;
  };
  const missing = () => [...looksOf(all).values()].filter((l) => modelOf(l) === undefined);
  if (all.length && (!lookOf || missing().length)) {
    // The empty hold at least; later the picture stays until the new ones are there.
    if (!settled.value) draw(null);
    const load = async () => {
      lookOf ??= await containerLooks().catch((e) => (console.error("[crate]", e), null));
      await Promise.all(missing().map(loadModel));
    };
    const late = load();
    let waited = false;
    await Promise.race([late, new Promise((r) => setTimeout(r, PATIENCE)).then(() => (waited = true))]);
    draw(looksOf(all));
    if (!waited) return;
    await late;
  }
  draw(looksOf(all));
}
watch([packed, paint], show);
watch([arranging, busy, settled], () => scene?.arrange(arranging.value && !busy.value && settled.value));
const onKey = (e: KeyboardEvent) => e.key.toLowerCase() === "r" && scene?.turn() && e.preventDefault();

onMounted(() => {
  void loadHolds();
  window.addEventListener("keydown", onKey);
  try {
    scene = gridScene(canvas.value!, moved);
    void show();
  } catch (e) {
    console.error("[grid]", e);
    failed.value = "This computer can't draw the cargo grid.";
  }
});
onUnmounted(() => {
  asked++;
  showing++;
  window.removeEventListener("keydown", onKey);
  scene?.dispose();
});

function again() {
  failed.value = null;
  if (!holds.value) void loadHolds();
  if (!shapes.value) void loadShapes();
  void load();
}
</script>

<template>
  <section class="grid" :class="{ 'grid--wide': wide }" aria-label="Cargo grid">
    <div class="grid__view pane">
      <canvas ref="canvas" role="img" :aria-label="`Cargo grid of the ${ship.model}`" />
      <p v-if="!packed && !failed && !problem" class="grid__note waiting waiting--middle" role="status">Loading the cargo grid…</p>
      <p v-else-if="packed?.holds.length && !settled" class="grid__note waiting waiting--middle" role="status">Loading the crates…</p>
      <p v-else-if="packed && !packed.holds.length" class="grid__note">Fleetyards doesn't know the shape of this ship's cargo grid.</p>
      <div class="grid__top">
        <div class="seg" role="group" aria-label="What dragging does">
          <button :class="{ on: !arranging }" :aria-pressed="!arranging" @click="arranging = false">Look around</button>
          <button :class="{ on: arranging }" :aria-pressed="arranging" :disabled="!drawn.length" @click="arranging = true">Move crates</button>
        </div>
        <p v-if="problem || failed" class="warn" role="alert">{{ problem ?? failed }} <button class="btn btn--sm" @click="again">Try again</button></p>
      </div>
      <span class="sub grid__hint">{{ arranging ? "Drag a crate with nothing on top. R turns it." : "Drag to look around." }}</span>
      <button class="btn btn--md btn--icon grid__start" aria-label="Look from the start again" title="Look from the start again" @click="scene?.lookFromStart()"><FaIcon :icon="faArrowsRotate" /></button>
    </div>
    <aside v-if="!wide || left || placedByHand" class="grid__side" :class="{ pane: !wide }">
      <template v-if="!wide">
        <CargoLoad :stock="cargo?.stock ?? []" :used="used" :room="ship.cargo">{{ left ? "" : `${Math.max(0, ship.cargo - used).toLocaleString("en")} SCU free` }}</CargoLoad>
        <ul v-if="goods.length" aria-label="What is in the crates">
          <li v-for="(g, i) in goods" :key="g.label + i"><i :style="{ background: colour(g.label) }" /><span>{{ g.label }}</span> {{ g.count ? `${g.count} ×` : `${g.scu.toLocaleString("en")} SCU` }}</li>
        </ul>
        <p v-else-if="packed" class="sub">Nothing on board that has a place in the grid.</p>
      </template>
      <p v-if="left" class="warn" role="status">{{ left.toLocaleString("en") }} SCU don't fit into the grid.</p>
      <template v-if="placedByHand">
        <p class="sub grid__by-hand">You moved crates by hand. The website shows them the same way.</p>
        <button class="btn btn--md" :disabled="busy" @click="save([])"><FaIcon :icon="faBoxesStacked" /> Pack automatically</button>
      </template>
    </aside>
  </section>
</template>

<style scoped>
.grid { display: grid; grid-template-columns: minmax(0, 1fr) 290px; gap: 20px; }
.grid p { margin: 0; }
.grid__view { position: relative; min-height: 0; overflow: hidden; background: var(--color-well); }
.grid__view canvas { position: absolute; inset: 0; touch-action: none; }
.grid .grid__note { position: absolute; inset: 0; display: grid; place-content: center; font-size: 0.8125rem; color: var(--color-text-dim); pointer-events: none; }
.grid__top { position: absolute; top: 12px; right: 12px; left: 12px; display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; pointer-events: none; }
.grid__top > * { pointer-events: auto; }
.grid__hint { position: absolute; bottom: 14px; left: 16px; pointer-events: none; }
.grid__start { position: absolute; right: 12px; bottom: 12px; }
.grid__side { display: flex; flex-direction: column; gap: 16px; min-height: 0; padding: 16px; overflow-y: auto; }
.grid__side > .btn { flex: none; }
.grid__by-hand { margin-top: auto; font-size: 0.75rem; }
ul { margin: 0; padding: 0; list-style: none; font-size: 0.875rem; }
li { display: flex; align-items: center; gap: 10px; min-height: 38px; border-top: 1px solid var(--color-edge-faint); font-variant-numeric: tabular-nums; white-space: nowrap; }
li i { flex: none; width: 12px; height: 12px; border-radius: 3px; }
li span { overflow: hidden; flex: 1; text-overflow: ellipsis; color: var(--color-lifted); }
.grid--wide { grid-template: minmax(0, 1fr) auto / minmax(0, 1fr); gap: 12px; }
.grid--wide .grid__side { flex-flow: row wrap; align-items: center; justify-content: space-between; padding: 0; }
.grid--wide .grid__by-hand { flex: 1; margin: 0; }
@media (max-width: 1099px) { .grid:not(.grid--wide) { grid-template-columns: minmax(0, 1fr) 250px; } }
@media (max-width: 900px) {
  .grid:not(.grid--wide) { grid-template: clamp(280px, 52vh, 620px) auto / minmax(0, 1fr); }
  .grid__side { overflow: visible; }
}
</style>
