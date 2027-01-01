<script setup lang="ts">
// The Ship tab: one ship of the player's hangar, by default the one they are in, and what Fleetyards keeps about it.
import { computed, onUnmounted, ref } from "vue";
import { faArrowLeft, faArrowsRotate } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import LoadingLine from "./LoadingLine.vue";
import LoadingRows from "./LoadingRows.vue";
import ShipCargo from "./ShipCargo.vue";
import ShipHeader from "./ShipHeader.vue";
import ShipLoadout from "./ShipLoadout.vue";
import { CARGO_GLYPH, INVENTORY_GLYPH, WEAPONS_GLYPH, type Glyph } from "../lib/glyphs";
import { carries, shipDetails, shipTitle, useHangar, type HangarShip } from "../lib/hangar";
import { isEditing } from "../lib/loadout";
import { vFade } from "../lib/fade";
import { dropCrateModels } from "../lib/grid/models";
import { dropModels } from "../lib/loadoutScene";

const emit = defineEmits<{ openSync: [] }>();

const { access, ships, ship, flown, chosen, problem, loading, load } = useHangar();
const filter = ref("");
const picking = ref(false);
const shown = computed(() => {
  const q = filter.value.trim().toLowerCase();
  return ships.value.filter((s) => `${s.name ?? ""}\n${s.model}\n${s.serial ?? ""}`.toLowerCase().includes(q));
});
/** Room for a column of its own for the ship, and for the list and the crates side by side. */
const query = window.matchMedia("(min-width: 1900px)");
const wide = ref(query.matches);
const measure = () => (wide.value = query.matches);
query.addEventListener("change", measure);
onUnmounted(() => {
  query.removeEventListener("change", measure);
  dropModels();
  dropCrateModels();
});

type View = "loadout" | "inventory" | "grid";
const VIEWS: { id: View; title: string; icon: Glyph; has: (s: HangarShip) => boolean }[] = [
  { id: "loadout", title: "Loadout", icon: WEAPONS_GLYPH, has: (s) => s.flightReady },
  { id: "inventory", title: "Inventory", icon: INVENTORY_GLYPH, has: carries },
  { id: "grid", title: "Cargo grid", icon: CARGO_GLYPH, has: (s) => s.cargo > 0 },
];
const wanted = ref<View>("loadout");
const views = computed(() => {
  const all = VIEWS.filter((v) => ship.value && v.has(ship.value));
  return wide.value ? all.filter((v) => v.id !== "grid").map((v) => (v.id === "inventory" ? { ...v, title: "Cargo", icon: CARGO_GLYPH } : v)) : all;
});
/** The view chosen last, if this ship has it. */
const view = computed(() => (views.value.find((v) => v.id === (wide.value && wanted.value === "grid" ? "inventory" : wanted.value)) ?? views.value[0])?.id);
const listed = computed(() => picking.value || !ship.value);
const heading = computed(() => ({ ship: ship.value!, flown: ship.value?.id === flown.value, away: !!flown.value && flown.value !== ship.value?.id, loading: loading.value, views: views.value, view: view.value }));
/** The editor has a heading of its own. */
const editing = computed(() => !!ship.value && view.value === "loadout" && isEditing(ship.value));

function choose(id: string) {
  chosen.value = id;
  picking.value = false;
  filter.value = "";
}
</script>

<template>
  <section class="ship-page">
    <LoadingLine :on="loading" />
    <div v-if="access === 'unlinked' || access === 'no-scope' || problem || !ships.length" class="notes">
      <h1 v-if="!ships.length">Ship</h1>
      <p v-if="access === 'unlinked'">Your ships come from your Fleetyards hangar. <button class="btn btn--md btn--primary" @click="emit('openSync')">Connect</button></p>
      <p v-else-if="access === 'no-scope'">Your Fleetyards login needs a new permission for your hangar. <button class="btn btn--md btn--primary" @click="emit('openSync')">Update permissions</button></p>
      <p v-if="problem" class="warn" role="alert">{{ problem }} <button class="btn btn--md" :disabled="loading" @click="load">Try again</button></p>
      <LoadingRows v-else-if="loading && !ships.length" cards :count="6">Loading your hangar…</LoadingRows>
      <p v-else-if="access === 'ready' && !ships.length" class="sub">There are no ships in your hangar yet.</p>
    </div>

    <template v-if="ships.length && listed">
      <header class="hangar">
        <button v-if="ship" class="btn btn--md btn--icon" :aria-label="`Back to ${shipTitle(ship)}`" title="Back" @click="picking = false"><FaIcon :icon="faArrowLeft" /></button>
        <h1>Your hangar</h1>
        <span class="sub">{{ ships.length }} {{ ships.length === 1 ? "ship" : "ships" }}</span>
        <span class="spacer" />
        <input v-model="filter" class="text" placeholder="Filter by name, model or serial" aria-label="Filter ships" spellcheck="false" autocomplete="off" />
        <button class="btn btn--md btn--icon" aria-label="Load the hangar again" title="Load the hangar again" :disabled="loading" @click="load"><FaIcon :icon="faArrowsRotate" :class="{ turning: loading }" /></button>
      </header>
      <div class="cards">
        <ul>
          <li v-for="(s, i) in shown" :key="s.id" class="settle" :style="{ '--i': i }">
            <button class="card" :class="{ on: s.id === ship?.id }" @click="choose(s.id)">
              <span class="card__art"><img v-if="s.art ?? s.image" v-fade :src="(s.art ?? s.image)!" alt="" loading="lazy" :class="{ drawn: !s.art }" /><span v-if="s.id === flown" class="card__in">You're in it</span></span>
              <span class="card__text"><b>{{ shipTitle(s) }}</b><span>{{ shipDetails(s) || "No name yet" }}</span></span>
              <span class="card__cargo">{{ s.cargo ? `${s.cargo.toLocaleString("en")} SCU` : "No cargo" }}</span>
            </button>
          </li>
        </ul>
        <p v-if="!shown.length" class="sub">No ship matches.</p>
      </div>
    </template>

    <template v-else-if="ship">
      <ShipHeader v-if="!wide && !editing" v-bind="heading" @change="picking = true" @back="choose(flown!)" @reload="load" @view="wanted = $event as View" />
      <ShipLoadout v-if="view === 'loadout'" :key="ship.id" :ship="ship" :wide="wide" @changed="load">
        <ShipHeader v-if="wide" column v-bind="heading" @change="picking = true" @back="choose(flown!)" @reload="load" @view="wanted = $event as View" />
      </ShipLoadout>
      <ShipCargo v-else-if="view" :key="ship.id" :ship="ship" :view="view" :wide="wide">
        <ShipHeader v-if="wide" column v-bind="heading" @change="picking = true" @back="choose(flown!)" @reload="load" @view="wanted = $event as View" />
      </ShipCargo>
      <p v-else class="sub notes">This ship can't be flown yet and has no room for cargo.</p>
    </template>
  </section>
</template>

<style scoped>
.ship-page { position: relative; display: flex; flex-direction: column; height: 100%; min-width: 0; overflow: hidden; }
h1 { margin: 0; font-family: var(--display); font-size: 1.25rem; font-weight: 500; color: var(--color-lifted); }
.notes { display: grid; flex: none; gap: 14px; padding: 26px 32px 14px; }
.notes p { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin: 0; }
.hangar { display: flex; flex: none; flex-wrap: wrap; align-items: center; gap: 10px 14px; min-height: 64px; padding: 10px 24px; background: var(--color-panel); border-bottom: 1px solid var(--color-edge-soft); }
.hangar .text { flex: 0 1 320px; min-width: 0; min-height: var(--field, 36px); }
.cards { flex: 1; min-height: 0; padding: 18px 24px; overflow-y: auto; }
.cards ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(300px, 100%), 1fr)); gap: 14px; margin: 0; padding: 0; list-style: none; }
.card { display: grid; grid-template: 170px auto / minmax(0, 1fr) auto; width: 100%; overflow: hidden; padding: 0; font: inherit; font-size: 0.8125rem; text-align: left; color: inherit; background: var(--color-control); border: 1px solid var(--color-edge-soft); border-radius: 12px; cursor: pointer; }
.card:hover { background: var(--color-control-hover); border-color: var(--color-edge); }
.card.on { border-color: var(--color-primary); }
.card:focus-visible { outline: 2px solid var(--color-primary); outline-offset: 1px; }
.card__art { position: relative; grid-column: 1 / -1; background: var(--color-well); }
.card__art img { display: block; width: 100%; height: 100%; object-fit: cover; }
.card__art img.drawn { padding: 14px; object-fit: contain; }
.card__in { position: absolute; top: 10px; left: 10px; padding: 2px 8px; font-size: 0.75rem; font-weight: 600; color: var(--color-on-primary); background: var(--color-tab); border-radius: 4px; }
.card__text { display: grid; min-width: 0; padding: 10px 14px 12px; color: var(--color-text-dim); }
.card__text > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.card b { font-family: var(--display); font-size: 0.9375rem; font-weight: 500; color: var(--color-lifted); }
.card__cargo { align-self: center; padding-right: 14px; white-space: nowrap; }
@media (max-width: 900px) { .ship-page { overflow-y: auto; } .cards { flex: none; overflow: visible; } }
</style>
