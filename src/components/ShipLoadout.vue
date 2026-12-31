<script setup lang="ts">
// The loadouts of a ship: which one it flies, and an editor for what sits in its slots.
import { computed, onMounted, ref } from "vue";
import { faArrowsRotate, faArrowUpRightFromSquare, faPlus } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import LoadoutSlot from "./LoadoutSlot.vue";
import PartPicker from "./PartPicker.vue";
import { totals } from "../lib/figures";
import { everyPlace, isModule, REASONS, slotTitle, type Option, type Place } from "../lib/fitting";
import type { HangarShip } from "../lib/hangar";
import { useLoadouts, type Loadout } from "../lib/loadout";
import { openUrl } from "../lib/open";

const props = defineProps<{ ship: HangarShip }>();
/** The ship may hold more or less now: modules bring cargo space. */
const emit = defineEmits<{ changed: [] }>();

const { loadouts, problem, busy, load, draft, edit, close, tree, savedTree, groups, refused, changed, isChanged, same, fitPart, fitModule, save, fly, remove } = useLoadouts(props.ship);
onMounted(load);

const flown = computed(() => loadouts.value?.find((l) => l.active) ?? null);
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

const open = ref<string | null>(null);
const place = computed(() => (open.value ? (everyPlace(tree.value).find((p) => p.path === open.value) ?? null) : null));
const group = computed(() => groups.value.find((g) => everyPlace(g.places).some((p) => p.path === open.value))?.id);
const partsIn = (places: Place[]) => everyPlace(places).flatMap((p) => p.part ?? []);
const sums = computed(() => totals(partsIn(tree.value), partsIn(savedTree.value)));

function pickPart(places: Place[], option: Option | null) {
  fitPart(places, option);
  open.value = null;
}
function pickModule(id: string | null) {
  if (place.value) fitModule(place.value, id);
  open.value = null;
}
function leave() {
  open.value = null;
  close();
}
const what = (l: Loadout) => (l.system ? "From the game" : l.kind === "link" ? "Link to another site" : `${l.items.length} ${l.items.length === 1 ? "change" : "changes"} to the ship`);
</script>

<template>
  <section class="loadout" aria-label="Loadout">
    <p v-if="problem" class="warn" role="alert">{{ problem }}</p>

    <template v-if="!draft">
      <div class="tools">
        <span class="label">Loadouts</span>
        <span class="spacer" />
        <button class="btn btn--xs btn--bare" aria-label="Load again" title="Load again" :disabled="busy" @click="load"><FaIcon :icon="faArrowsRotate" /></button>
        <button class="btn btn--xs" :disabled="busy" @click="edit(null)"><FaIcon :icon="faPlus" /> New loadout</button>
      </div>
      <p v-if="!loadouts && !problem" class="sub" role="status">Loading…</p>
      <ul v-if="loadouts">
        <li>
          <div class="what"><b>As it comes</b><span class="sub">The stock parts</span></div>
          <span v-if="!flown" class="flown">Flown</span>
          <button v-else class="btn btn--xs" :disabled="busy" @click="andTell(fly(flown, false))">Fly this</button>
        </li>
        <li v-for="l in loadouts" :key="l.id">
          <div class="what"><b :title="l.name">{{ l.name }}</b><span class="sub">{{ what(l) }}</span></div>
          <span v-if="l.active" class="flown">Flown</span>
          <button v-else class="btn btn--xs" :disabled="busy" @click="andTell(fly(l, true))">Fly this</button>
          <button v-if="l.kind === 'link' && l.url" class="btn btn--xs" @click="openUrl(l.url)">Open <FaIcon :icon="faArrowUpRightFromSquare" /></button>
          <template v-else-if="l.kind === 'fleetyards'">
            <button v-if="!l.system" class="btn btn--xs" :disabled="busy" @click="edit(l)">Edit</button>
            <button class="btn btn--xs" :disabled="busy" @click="edit(l, true)">Copy</button>
          </template>
          <button v-if="!l.system" class="btn btn--xs" :disabled="busy" :aria-label="`Delete ${l.name}`" @click="twice(l.id, () => andTell(remove(l)))" @blur="sure = null">{{ sure === l.id ? "Really delete?" : "Delete" }}</button>
        </li>
      </ul>
    </template>

    <template v-else>
      <form class="tools" @submit.prevent="andTell(save())">
        <input v-model="draft.name" class="text" placeholder="Name (optional)" aria-label="Name of the loadout" maxlength="200" spellcheck="false" autocomplete="off" />
        <button class="btn btn--xs" type="submit" :disabled="busy || !(changed || refused.length || !draft.id)">{{ busy ? "Saving…" : "Save" }}</button>
        <button class="btn btn--xs btn--bare" type="button" :disabled="busy" @click="changed ? twice('leave', leave) : leave()" @blur="sure = null">{{ sure === "leave" ? "Drop the changes?" : changed ? "Cancel" : "Back" }}</button>
      </form>

      <div v-if="refused.length" class="refused">
        <p class="warn">No longer fits since a game update. Saving takes it out.</p>
        <ul class="plain"><li v-for="r in refused" :key="r.slotPath" class="sub">{{ r.itemName ?? "Empty slot" }} ({{ r.slotPath.split("/").map(slotTitle).join(" › ") }}): {{ REASONS[r.code] ?? r.code }}</li></ul>
      </div>

      <dl v-if="sums.length" class="sums">
        <div v-for="t in sums" :key="t.key">
          <dt>{{ t.label }}</dt>
          <dd>{{ t.text }} <span v-if="t.change" :class="t.change.better ? 'better' : 'worse'">{{ t.change.text }}</span></dd>
        </div>
      </dl>

      <div class="groups">
        <section v-for="g in groups" :key="g.id" :aria-label="g.title">
          <h3 class="label">{{ g.title }}</h3>
          <LoadoutSlot v-for="p in g.places" :key="p.path" :place="p" :open="open" :is-changed="isChanged" @pick="open = open === $event ? null : $event" />
          <PartPicker v-if="place && group === g.id" :key="place.path" :place="place" :slug="ship.slug" :tree="tree" :modules="isModule(place) ? draft.known.modules : null" :same="same(place)" @part="pickPart" @module="pickModule" @close="open = null" />
        </section>
      </div>
      <p class="sub">Figures are those of each part by itself, crafted ones as if they weren't. How power is shared out is not reckoned in.</p>
    </template>
  </section>
</template>

<style scoped>
.loadout { min-width: 0; }
.tools { display: flex; align-items: center; gap: 8px; min-height: 32px; margin-bottom: 6px; }
ul { margin: 0; padding: 0; list-style: none; }
ul:not(.plain) li { display: flex; align-items: center; gap: 8px; min-height: 48px; border-top: 1px solid var(--color-edge-faint); }
.what { display: grid; flex: 1; min-width: 0; }
.what > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.what b { font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }
.flown { padding: 0 7px; font-size: 0.8125rem; color: var(--color-primary-tint); }
.refused { margin: 12px 0; }
.refused p { margin: 0 0 4px; }
.sums { display: flex; flex-wrap: wrap; gap: 10px 28px; margin: 14px 0 18px; }
.sums dt { font-size: 0.75rem; color: var(--color-text-dim); }
.sums dd { margin: 0; font-size: 1rem; font-variant-numeric: tabular-nums; color: var(--color-lifted); }
.sums span { font-size: 0.8125rem; }
.better { color: var(--color-success-text); }
.worse { color: var(--color-warning); }
.groups { display: grid; grid-template-columns: minmax(0, 1fr); gap: 20px 40px; align-items: start; }
@media (min-width: 1200px) { .groups { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); } }
.groups h3 { margin: 0 0 6px; }
</style>
