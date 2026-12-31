<script setup lang="ts">
// The ship's cargo grid with what it carries in crates. Where the player stands a crate is
// kept on Fleetyards, and the website shows it there too.
import { computed, onMounted, onUnmounted, ref, shallowRef, toRef, useTemplateRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faArrowsRotate } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { useCargo } from "../lib/cargo";
import type { PinnedPlacement } from "../lib/grid/arrangement";
import { CARGO_SIZES, CONTAINER_DEFS, type CargoHold, type GridItem } from "../lib/grid/containers";
import { crates, drawable, stow, thingKey, thingOf } from "../lib/grid/load";
import { pack, placementsOf, type Lifted, type Target } from "../lib/grid/pack";
import { gridScene, type GridScene } from "../lib/grid/scene";
import type { HangarShip } from "../lib/hangar";
import { paint } from "../lib/theme";

const props = defineProps<{ ship: HangarShip }>();

/** Told apart from one another; a longer list starts over. */
const COLOURS = ["#4fc3f7", "#ffb74d", "#81c784", "#f06292", "#fff176", "#9575cd", "#4db6ac", "#e57373", "#aed581", "#7986cb", "#a1887f", "#90a4ae"];
const colourOf = (i: number) => COLOURS[i % COLOURS.length];

interface Shapes {
  sizes: Record<string, number[] | null>;
  things: Record<string, { name: string; cells: { x: number; y: number; z: number } | null; volume: number | null }>;
}

const { cargo, problem, busy, load, change } = useCargo(toRef(() => props.ship.id));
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
const show = () => packed.value && scene?.show(packed.value, goods.value.map((_, i) => colourOf(i)), paint.value.tint);
watch([packed, paint], show);
watch([arranging, busy], () => scene?.arrange(arranging.value && !busy.value));
const onKey = (e: KeyboardEvent) => e.key.toLowerCase() === "r" && scene?.turn() && e.preventDefault();

onMounted(() => {
  void loadHolds();
  window.addEventListener("keydown", onKey);
  try {
    scene = gridScene(canvas.value!, moved);
    show();
  } catch (e) {
    console.error("[grid]", e);
    failed.value = "This computer can't draw the cargo grid.";
  }
});
onUnmounted(() => {
  asked++;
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
  <section class="grid" aria-label="Cargo grid">
    <p v-if="problem || failed" class="warn" role="alert">{{ problem ?? failed }} <button class="btn btn--xs" @click="again">Try again</button></p>
    <div class="grid__tools">
      <button class="btn btn--xs" :class="{ active: arranging }" :aria-pressed="arranging" :disabled="!drawn.length" @click="arranging = !arranging">Move crates</button>
      <button v-if="placedByHand" class="btn btn--xs" :disabled="busy" @click="save([])">Pack by itself</button>
      <span class="sub grid__hint">{{ arranging ? "Drag a crate with nothing on top. R turns it." : "Drag to look around." }}</span>
      <button class="btn btn--xs btn--bare" aria-label="Look from the start again" title="Look from the start again" @click="scene?.lookFromStart()"><FaIcon :icon="faArrowsRotate" /></button>
    </div>
    <div class="grid__view">
      <canvas ref="canvas" role="img" :aria-label="`Cargo grid of the ${ship.model}`" />
      <p v-if="!packed && !failed && !problem" class="grid__note" role="status">Loading the cargo grid…</p>
      <p v-else-if="packed && !packed.holds.length" class="grid__note">Fleetyards doesn't know the shape of this ship's cargo grid.</p>
    </div>
    <p v-if="left" class="warn" role="status">{{ left.toLocaleString("en") }} SCU don't fit into the grid.</p>
    <ul v-if="goods.length" class="grid__goods" aria-label="What is in the crates">
      <li v-for="(g, i) in goods" :key="g.label + i"><span class="swatch" :style="{ background: colourOf(i) }" /> {{ g.label }} <span class="sub">{{ g.count ? `${g.count} ×` : `${g.scu.toLocaleString("en")} SCU` }}</span></li>
    </ul>
    <p v-else-if="packed" class="sub">Nothing on board that has a place in the grid.</p>
  </section>
</template>

<style scoped>
.grid { min-width: 0; }
.grid p { margin: 8px 0; }
.grid__tools { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-bottom: 8px; }
.grid__hint { flex: 1; min-width: 12ch; }
.grid__view { position: relative; height: max(300px, calc(100vh - 380px)); overflow: hidden; background: var(--color-well); border: 1px solid var(--color-edge-faint); border-radius: 8px; }
.grid__view canvas { position: absolute; inset: 0; touch-action: none; }
.grid .grid__note { position: absolute; inset: 0; display: grid; place-content: center; margin: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
.grid__goods { display: flex; flex-wrap: wrap; gap: 6px 20px; margin: 12px 0 0; padding: 0; list-style: none; font-size: 0.875rem; }
.swatch { display: inline-block; width: 11px; height: 11px; margin-right: 4px; border-radius: 2px; }
</style>
