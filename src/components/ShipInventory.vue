<script setup lang="ts">
// What a ship carries: its stock, putting goods in and taking them out, and the log of both.
import { computed, onUnmounted, ref, toRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faArrowDown, faArrowUp, faArrowsRotate, faTrash } from "@fortawesome/free-solid-svg-icons";
import DashBar from "./DashBar.vue";
import FaIcon from "./FaIcon.vue";
import { amount, CATEGORIES, categoryOf, lotKey, lotNote, unitsOf, useCargo, withdrawal, type Goods, type Lot, type Unit } from "../lib/cargo";
import type { HangarShip } from "../lib/hangar";

const props = defineProps<{ ship: HangarShip }>();

const { cargo, problem, busy, load, add, undo, clear } = useCargo(toRef(() => props.ship.id));

// ---- Stock -------------------------------------------------------------------
const filter = ref("");
const stock = computed(() => {
  const q = filter.value.trim().toLowerCase();
  return (cargo.value?.stock ?? []).filter((l) => l.name.toLowerCase().includes(q));
});
const room = computed(() => props.ship.cargo + props.ship.storage);
const used = computed(() => cargo.value?.inventory.totalVolumeScu ?? 0);
const scu = (n: number) => n.toLocaleString("en", { maximumFractionDigits: 2 });

const taking = ref<{ key: string; quantity: number | "" } | null>(null);
async function take(lot: Lot) {
  const quantity = Number(taking.value?.quantity);
  if (!(quantity > 0) || quantity > lot.netQuantity) return;
  if (await add(withdrawal(lot, quantity))) taking.value = null;
}

// ---- Deposit -----------------------------------------------------------------
const category = ref("commodity");
const text = ref("");
const goods = ref<Goods | null>(null);
const found = ref<Goods[]>([]);
const searching = ref(false);
const searchProblem = ref<string | null>(null);
const quantity = ref<number | "">("");
const quality = ref<number | "">("");
const unit = ref<Unit>("scu");
let timer = 0;
let asked = 0;

const units = computed(() => unitsOf(category.value, goods.value?.counted));
watch(units, (all) => all.includes(unit.value) || (unit.value = all[0]), { immediate: true });
const whole = computed(() => category.value !== "commodity");
const ready = computed(() => (goods.value || text.value.trim().length >= 2) && Number(quantity.value) > 0 && (!whole.value || Number.isInteger(Number(quantity.value))));

function look() {
  goods.value = null;
  clearTimeout(timer);
  const mine = ++asked;
  searchProblem.value = null;
  searching.value = false;
  if (text.value.trim().length < 2) {
    found.value = [];
    return;
  }
  searching.value = true;
  timer = window.setTimeout(async () => {
    try {
      const list = await invoke<Goods[]>("catalogue_search", { category: category.value, text: text.value });
      if (mine === asked) found.value = list;
    } catch (e) {
      if (mine === asked) searchProblem.value = String(e);
    } finally {
      if (mine === asked) searching.value = false;
    }
  }, 300);
}
function pickCategory() {
  text.value = "";
  look();
}
function pick(g: Goods) {
  category.value = categoryOf(g, category.value);
  goods.value = g;
  text.value = g.name;
  found.value = [];
}
async function deposit() {
  if (!ready.value) return;
  const done = await add({
    name: goods.value?.name ?? text.value.trim(),
    category: category.value,
    quantity: Number(quantity.value),
    unit: unit.value,
    entryType: "deposit",
    quality: category.value === "commodity" && quality.value !== "" ? Number(quality.value) : null,
    itemType: goods.value?.type,
    itemId: goods.value?.id,
  });
  if (!done) return;
  text.value = "";
  quantity.value = quality.value = "";
  look();
}
onUnmounted(() => {
  asked++;
  clearTimeout(timer);
});

// ---- What can't be taken back asks twice ---------------------------------------
const sure = ref<string | null>(null);
async function twice(key: string, act: () => Promise<unknown>) {
  if (sure.value !== key) {
    sure.value = key;
    return;
  }
  sure.value = null;
  await act();
}
</script>

<template>
  <section class="inventory" aria-label="Inventory">
    <div class="top">
      <DashBar v-if="room" label="Loaded" :value="Math.min(1, used / room)" :text="`${scu(used)} of ${scu(room)} SCU`" />
      <p class="sub">
        {{ [ship.cargo ? `Cargo grid ${scu(ship.cargo)} SCU` : null, ship.storage ? `storage ${scu(ship.storage)} SCU` : null].filter(Boolean).join(" · ") }}
        <template v-if="used > room"> · more than fits</template>
        <template v-if="cargo?.inventory.unmeasuredCount"> · {{ cargo.inventory.unmeasuredCount }} of unknown size not counted</template>
      </p>
    </div>
    <p v-if="problem" class="warn" role="alert">{{ problem }}</p>

    <div class="columns">
      <div>
        <div class="tools">
          <span class="label">On board</span>
          <input v-if="(cargo?.stock.length ?? 0) > 6" v-model="filter" class="text" placeholder="Filter" aria-label="Filter what is on board" spellcheck="false" autocomplete="off" />
          <span class="spacer" />
          <button class="btn btn--xs btn--bare" aria-label="Load again" title="Load again" :disabled="busy" @click="load"><FaIcon :icon="faArrowsRotate" /></button>
          <button v-if="cargo?.inventory.entriesCount" class="btn btn--xs" :disabled="busy" @click="twice('clear', clear)" @blur="sure = null">
            {{ sure === "clear" ? "Remove everything and its log?" : "Clear" }}
          </button>
        </div>
        <p v-if="!cargo && !problem" class="sub" role="status">Loading…</p>
        <p v-else-if="cargo && !cargo.stock.length" class="sub">Nothing on board.</p>
        <ul>
          <li v-for="l in stock" :key="lotKey(l)">
            <div class="what">
              <b :title="l.name">{{ l.name }}</b>
              <span class="sub">{{ [CATEGORIES[l.category] ?? l.category, lotNote(l)].filter(Boolean).join(" · ") }}</span>
            </div>
            <form v-if="taking?.key === lotKey(l)" class="take" @submit.prevent="take(l)">
              <input v-model="taking.quantity" class="text" type="number" min="0" :max="l.netQuantity" :step="l.category === 'commodity' ? 'any' : 1" :aria-label="`How much ${l.name} to take out`" />
              <button class="btn btn--xs" type="submit" :disabled="busy">Take out</button>
              <button class="btn btn--xs btn--bare" type="button" @click="taking = null">Cancel</button>
            </form>
            <template v-else>
              <span class="count">{{ amount(l.netQuantity, l.unit) }}</span>
              <button class="btn btn--xs" :disabled="busy" :aria-label="`Take out ${l.name}`" title="Take out" @click="taking = { key: lotKey(l), quantity: l.netQuantity }"><FaIcon :icon="faArrowUp" /></button>
            </template>
          </li>
        </ul>
      </div>

      <div>
        <form class="deposit" @submit.prevent="deposit">
          <span class="label">Put in</span>
          <select v-model="category" class="text" aria-label="Category" @change="pickCategory">
            <option v-for="(title, id) in CATEGORIES" :key="id" :value="id">{{ title }}</option>
          </select>
          <div class="search">
            <input v-model="text" class="text" placeholder="Name" aria-label="Name of the goods" maxlength="200" spellcheck="false" autocomplete="off" @input="look" />
            <ul v-if="found.length && !goods" class="found">
              <li v-for="g in found" :key="g.id"><button type="button" @click="pick(g)">{{ g.name }}</button></li>
            </ul>
          </div>
          <p v-if="searchProblem" class="sub">{{ searchProblem }}</p>
          <p v-else-if="searching" class="sub" role="status">Searching…</p>
          <p v-else-if="text.trim().length >= 2 && !goods" class="sub">{{ found.length ? "Pick one, or keep the name as typed." : "Not in the catalogue. It is saved by this name." }}</p>
          <div class="fields">
            <input v-model="quantity" class="text" type="number" min="0" :step="whole ? 1 : 'any'" placeholder="Amount" aria-label="Amount" />
            <select v-if="units.length > 1" v-model="unit" class="text" aria-label="Unit"><option value="scu">SCU</option><option value="units">Pieces</option></select>
            <span v-else class="sub">{{ unit === "scu" ? "SCU" : "pieces" }}</span>
            <input v-if="category === 'commodity'" v-model="quality" class="text" type="number" min="0" max="1000" step="1" placeholder="Quality (optional)" aria-label="Quality, 0 to 1000" />
            <button class="btn btn--xs" type="submit" :disabled="!ready || busy"><FaIcon :icon="faArrowDown" /> Put in</button>
          </div>
        </form>

        <template v-if="cargo?.entries.length">
          <div class="label log">Log</div>
          <ul>
            <li v-for="e in cargo.entries" :key="e.id">
              <FaIcon :icon="e.entryType === 'deposit' ? faArrowDown : faArrowUp" class="way" />
              <div class="what">
                <b :title="e.name">{{ e.name }}</b>
                <span class="sub">{{ [e.entryType === "deposit" ? "Put in" : "Taken out", new Date(e.createdAt).toLocaleString(), e.transferId ? "transfer" : null, e.notes].filter(Boolean).join(" · ") }}</span>
              </div>
              <span class="count">{{ amount(e.quantity, e.unit) }}</span>
              <button v-if="!e.transferId" class="btn btn--xs" :disabled="busy" :aria-label="sure === e.id ? `Confirm removing the entry ${e.name}` : `Remove the entry ${e.name}`" title="Remove this entry" @click="twice(e.id, () => undo(e.id))" @blur="sure = null">
                <template v-if="sure === e.id">Remove?</template><FaIcon v-else :icon="faTrash" />
              </button>
            </li>
          </ul>
        </template>
      </div>
    </div>
  </section>
</template>

<style scoped>
.inventory { min-width: 0; }
.top { max-width: 520px; margin-bottom: 16px; }
.top p { margin: 4px 0 0; }
.columns { display: grid; grid-template-columns: minmax(0, 1fr); gap: 28px 40px; }
@media (min-width: 1200px) { .columns { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); } }
.tools { display: flex; align-items: center; gap: 8px; min-height: 32px; }
ul { margin: 0; padding: 0; list-style: none; }
.columns li { display: flex; align-items: center; gap: 10px; min-height: 48px; border-top: 1px solid var(--color-edge-faint); }
.what { display: grid; flex: 1; min-width: 0; }
.what > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.what b { font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }
.count { flex: none; font-size: 0.875rem; font-variant-numeric: tabular-nums; }
.way { flex: none; width: 14px; color: var(--color-gray-light); }
.take { display: flex; gap: 6px; align-items: center; }
.take .text { width: 100px; }
.deposit { display: grid; gap: 8px; }
.deposit p { margin: 0; }
.deposit .search .text { width: 100%; }
.fields { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
.fields .text { width: 110px; }
.fields .text[max] { width: 150px; }
.columns .found { max-height: 220px; margin-top: 4px; overflow-y: auto; background: var(--color-panel); border: 1px solid var(--color-edge-soft); border-radius: 6px; }
.columns .found li { min-height: 0; border: 0; }
.found button { width: 100%; padding: 8px 10px; font: inherit; font-size: 0.875rem; text-align: left; color: var(--color-text); background: none; border: 0; cursor: pointer; }
.found button:hover, .found button:focus-visible { outline: none; background: var(--color-control-hover); color: var(--color-lifted); }
.log { margin: 22px 0 6px; }
</style>
