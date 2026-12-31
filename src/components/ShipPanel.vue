<script setup lang="ts">
// The Ship tab: one ship of the player's hangar, by default the one they are in, and what Fleetyards keeps about it.
import { computed, ref } from "vue";
import { faArrowsRotate } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import ShipCargoGrid from "./ShipCargoGrid.vue";
import ShipInventory from "./ShipInventory.vue";
import ShipLoadout from "./ShipLoadout.vue";
import { carries, shipDetails, shipTitle, useHangar, type HangarShip } from "../lib/hangar";

const emit = defineEmits<{ openSync: [] }>();

const { access, ships, ship, flown, chosen, problem, loading, load } = useHangar();
const filter = ref("");
const picking = ref(false);
const shown = computed(() => {
  const q = filter.value.trim().toLowerCase();
  return ships.value.filter((s) => `${s.name ?? ""}\n${s.model}\n${s.serial ?? ""}`.toLowerCase().includes(q));
});
type View = "loadout" | "inventory" | "grid";
const VIEWS: { id: View; title: string; has: (s: HangarShip) => boolean }[] = [
  { id: "loadout", title: "Loadout", has: (s) => s.flightReady },
  { id: "inventory", title: "Inventory", has: carries },
  { id: "grid", title: "Cargo grid", has: (s) => s.cargo > 0 },
];
const wanted = ref<View>("loadout");
const views = computed(() => VIEWS.filter((v) => ship.value && v.has(ship.value)));
/** The view chosen last, if this ship has it. */
const view = computed(() => (views.value.find((v) => v.id === wanted.value) ?? views.value[0])?.id);
const listed = computed(() => picking.value || !ship.value);

function choose(id: string) {
  chosen.value = id;
  picking.value = false;
  filter.value = "";
}
</script>

<template>
  <section class="ship">
    <p v-if="access === 'unlinked'" class="ask">Your ships come from your Fleetyards hangar. <button class="btn btn--xs" @click="emit('openSync')">Connect</button></p>
    <p v-else-if="access === 'no-scope'" class="ask">Your Fleetyards login needs a new permission for your hangar. <button class="btn btn--xs" @click="emit('openSync')">Update permissions</button></p>
    <p v-if="problem" class="warn" role="alert">{{ problem }} <button class="btn btn--xs" :disabled="loading" @click="load">Try again</button></p>
    <p v-else-if="loading && !ships.length" class="sub" role="status">Loading your hangar…</p>
    <p v-else-if="access === 'ready' && !ships.length" class="sub">There are no ships in your hangar yet.</p>

    <template v-if="ships.length">
      <header v-if="ship" class="head">
        <img v-if="ship.image" :src="ship.image" alt="" class="head__image" />
        <div class="head__text">
          <h2>{{ shipTitle(ship) }}</h2>
          <p class="sub">{{ [shipDetails(ship), ship.id === flown ? "you're in it" : null].filter(Boolean).join(" · ") }}</p>
        </div>
        <button v-if="flown && flown !== ship.id" class="btn btn--xs" @click="choose(flown)">The ship I'm in</button>
        <button class="btn btn--xs" :aria-expanded="listed" @click="picking = !picking">{{ picking ? "Cancel" : "Another ship" }}</button>
        <button class="btn btn--xs btn--bare" aria-label="Load the hangar again" title="Load the hangar again" :disabled="loading" @click="load"><FaIcon :icon="faArrowsRotate" /></button>
      </header>

      <div v-if="listed" class="picker">
        <input v-model="filter" class="text picker__filter" placeholder="Filter by name, model or serial" aria-label="Filter ships" spellcheck="false" autocomplete="off" />
        <ul>
          <li v-for="s in shown" :key="s.id">
            <button class="pick" :class="{ on: s.id === ship?.id }" @click="choose(s.id)">
              <img v-if="s.image" :src="s.image" alt="" loading="lazy" />
              <span class="pick__text">
                <b>{{ shipTitle(s) }}</b>
                <span class="sub">{{ [shipDetails(s), s.cargo ? `${s.cargo.toLocaleString("en")} SCU` : null].filter(Boolean).join(" · ") }}</span>
              </span>
            </button>
          </li>
        </ul>
        <p v-if="!shown.length" class="sub">No ship matches.</p>
      </div>

      <template v-else-if="ship">
        <div v-if="views.length > 1" class="views" role="group" aria-label="Show">
          <button v-for="v in views" :key="v.id" class="btn btn--xs" :class="{ active: v.id === view }" :aria-pressed="v.id === view" @click="wanted = v.id">{{ v.title }}</button>
        </div>
        <ShipLoadout v-if="view === 'loadout'" :key="ship.id" :ship="ship" @changed="load" />
        <ShipInventory v-else-if="view === 'inventory'" :key="ship.id" :ship="ship" />
        <ShipCargoGrid v-else-if="view === 'grid'" :key="ship.id" :ship="ship" />
        <p v-else class="sub">This ship can't be flown yet and has no room for cargo.</p>
      </template>
    </template>
  </section>
</template>

<style scoped>
.ship { min-width: 0; }
.ask { display: flex; align-items: center; gap: 10px; }
.head { display: flex; align-items: center; gap: 12px; margin-bottom: 18px; }
.head__image { flex: none; width: 96px; height: 54px; object-fit: contain; }
.head__text { flex: 1; min-width: 0; }
.head h2 { margin: 0; overflow: hidden; font-size: 1.0625rem; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; color: var(--color-lifted); }
.head p { margin: 2px 0 0; }
.views { display: flex; gap: 6px; margin-bottom: 16px; }
.picker__filter { width: 100%; max-width: 360px; margin-bottom: 10px; }
.picker ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); gap: 6px; margin: 0; padding: 0; list-style: none; }
.pick { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 56px; padding: 6px 10px; font: inherit; text-align: left; color: inherit; background: var(--color-well); border: 1px solid var(--color-edge-faint); border-radius: 6px; cursor: pointer; }
.pick:hover { background: var(--color-control-hover); }
.pick.on { border-color: var(--color-primary); }
.pick:focus-visible { outline: 2px solid var(--color-primary); outline-offset: 1px; }
.pick img { flex: none; width: 64px; height: 40px; object-fit: contain; }
.pick__text { display: grid; min-width: 0; }
.pick__text > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pick b { font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }
</style>
