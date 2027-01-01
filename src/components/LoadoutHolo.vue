<script setup lang="ts">
// The ship as a hologram with the parts of a loadout in it. A click on a part names its slot.
import { computed, onMounted, onUnmounted, ref, shallowRef, useTemplateRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faArrowsRotate, faCompress, faExpand } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import LoadingCubes from "./LoadingCubes.vue";
import { figuresOf } from "../lib/figures";
import { everyPlace, KINDS, kindsOf, partNote, type Place } from "../lib/fitting";
import { mountsOf, type Preview } from "../lib/loadoutHolo";
import { loadoutScene, type LoadoutScene, type Spot } from "../lib/loadoutScene";
import { paint } from "../lib/theme";

const props = defineProps<{ slug: string; name: string; image: string | null; tree: Place[]; /** The slot that is looked at. */ open?: string | null; /** The slots that can be picked. */ picks: Set<string> }>();
const emit = defineEmits<{ pick: [path: string] }>();

const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
const preview = shallowRef<Preview | null>(null);
const state = ref<"loading" | "ready" | "failed">("loading");
const fitting = ref(false);
const big = ref(false);
let scene: LoadoutScene | null = null;
let gone = false;

const places = computed(() => new Map(everyPlace(props.tree).map((p) => [p.path, p])));
const kinds = computed(() => kindsOf(props.tree));
const spot = shallowRef<Spot | null>(null);
const card = computed(() => {
  const place = spot.value && places.value.get(spot.value.path);
  if (!place?.part) return null;
  const kind = KINDS[kinds.value.get(place.path) ?? ""];
  return { kind, part: place.part, note: partNote(place.part), figure: figuresOf(place.part)[0], picks: props.picks.has(place.path) };
});
/** Kept off the edges of the stage. */
const cardAt = computed(() => {
  if (!spot.value) return {};
  const { clientWidth: w, clientHeight: h } = canvas.value!.parentElement!;
  const { x, y } = spot.value;
  return { [x > w / 2 ? "right" : "left"]: `${(x > w / 2 ? w - x : x) + 14}px`, [y > h / 2 ? "bottom" : "top"]: `${(y > h / 2 ? h - y : y) + 14}px` };
});

function pick(path: string) {
  if (!props.picks.has(path)) return;
  big.value = false;
  emit("pick", path);
}

async function fit() {
  if (!preview.value || !scene) return;
  fitting.value = true;
  if (await scene.fit(mountsOf(preview.value, props.tree))) fitting.value = false;
}
async function start() {
  try {
    const found = await invoke<Preview>("holo_loadout", { slug: props.slug });
    if (gone || !scene) return;
    if (!found.holoHull) throw new Error("no hull");
    await scene.hull(found.holoHull.url);
    if (gone) return;
    preview.value = found;
    state.value = "ready";
    await fit();
  } catch (e) {
    if (gone) return;
    console.error("[loadout holo]", e);
    state.value = "failed";
  }
}
watch(() => props.tree, fit);
watch(() => props.open, (path) => scene?.light(path ?? null));
watch(paint, (p) => scene?.tint(p[""]));

function onKey(e: KeyboardEvent) {
  if (e.key !== "Escape" || !big.value) return;
  e.stopPropagation();
  big.value = false;
}
onMounted(() => {
  window.addEventListener("keydown", onKey, { capture: true });
  try {
    scene = loadoutScene(canvas.value!, (s) => (spot.value = s), pick);
    scene.tint(paint.value[""]);
    scene.light(props.open ?? null);
    void start();
  } catch (e) {
    console.error("[loadout holo]", e);
    state.value = "failed";
  }
});
onUnmounted(() => {
  gone = true;
  window.removeEventListener("keydown", onKey, { capture: true });
  scene?.dispose();
});
</script>

<template>
  <div class="lholo" :class="{ 'lholo--big': big }">
    <canvas v-show="state === 'ready'" ref="canvas" role="img" :aria-label="`Hologram of the ${name} with the parts of this loadout`" />
    <template v-if="state === 'ready'">
      <p v-if="fitting" class="lholo__note lholo__note--small waiting" role="status">Fitting the parts…</p>
      <div class="lholo__tools">
        <button class="btn btn--sm btn--icon" aria-label="Look from the start again" title="Look from the start again" @click="scene?.lookFromStart()"><FaIcon :icon="faArrowsRotate" /></button>
        <button class="btn btn--sm btn--icon" :aria-label="big ? 'Smaller hologram' : 'Hologram over the whole window'" :title="big ? 'Smaller (Esc)' : 'Over the whole window'" :aria-pressed="big" @click="big = !big"><FaIcon :icon="big ? faCompress : faExpand" /></button>
      </div>
      <div v-if="card" class="lholo__card" :style="{ ...cardAt, borderColor: card.kind?.holo ?? '#5aa8f0' }">
        <span v-if="card.kind" class="lholo__kind" :style="{ color: card.kind.colour }">{{ card.kind.one }}</span>
        <b>{{ card.part.name }}</b>
        <span v-if="card.note">{{ card.note }}</span>
        <span v-if="card.figure || card.picks">{{ [card.figure && `${card.figure.text}${card.figure.text.includes(" ") ? "" : ` ${card.figure.label}`}`, card.picks && "Click to swap"].filter(Boolean).join(" · ") }}</span>
      </div>
    </template>
    <img v-else-if="state === 'failed' && image" :src="image" :alt="name" />
    <LoadingCubes v-else-if="state === 'loading'">Loading the hologram…</LoadingCubes>
    <p v-else class="lholo__note" role="status">No hologram of this ship.</p>
    <slot />
  </div>
</template>

<style scoped>
.lholo { position: relative; min-width: 0; min-height: 0; overflow: hidden; background: var(--color-well); }
.lholo--big { position: fixed; inset: 0; z-index: 30; border: 0; border-radius: 0; background: var(--color-page); }
canvas { position: absolute; inset: 0; width: 100%; height: 100%; cursor: grab; touch-action: none; }
canvas:active { cursor: grabbing; }
img { width: 100%; height: 100%; padding: 14px; object-fit: contain; }
.lholo__note { position: absolute; inset: 0; display: grid; place-content: center; margin: 0; font-size: 0.8125rem; color: var(--color-text-dim); pointer-events: none; }
.lholo__note--small { inset: auto auto 10px 14px; }
.lholo__tools { position: absolute; top: 8px; right: 8px; display: flex; gap: 6px; }
/* Over a hologram, whose colours are the same in every look. */
.lholo__card { position: absolute; z-index: 1; display: grid; gap: 2px; padding: 8px 12px; font-size: 0.75rem; white-space: nowrap; color: #a9b2ba; background: rgb(10 14 20 / 0.92); border: 1px solid; border-radius: 6px; pointer-events: none; }
.lholo__card b { font-size: 0.8125rem; font-weight: 600; color: #eee; }
.lholo__kind { font-family: var(--display); font-size: 0.625rem; letter-spacing: 0.16em; text-transform: uppercase; }
</style>
