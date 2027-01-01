<script setup lang="ts">
// What a ship carries: its stock, putting goods in and taking them out, and the log of both.
import { computed, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faArrowDown, faArrowUp, faArrowsRotate, faRotateLeft, faTrash } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import LoadingRows from "./LoadingRows.vue";
import { amount, CATEGORIES, categoryOf, lotKey, lotNote, unitsOf, useCargo, withdrawal, type Goods, type Lot, type Unit } from "../lib/cargo";
import { coloursOf } from "../lib/grid/load";

const props = defineProps<{ state: ReturnType<typeof useCargo> }>();

const { cargo, problem, busy, load, add, undo, clear } = props.state;

// ---- Stock -------------------------------------------------------------------
const filter = ref("");
const stock = computed(() => {
  const q = filter.value.trim().toLowerCase();
  return (cargo.value?.stock ?? []).filter((l) => l.name.toLowerCase().includes(q));
});
const colour = computed(() => coloursOf(cargo.value?.stock ?? []));
const when = (at: string) => new Date(at).toLocaleString("en-GB", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });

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
    <div class="stock">
      <slot />
      <p v-if="problem" class="warn" role="alert">{{ problem }}</p>
      <div class="tools">
        <h2 class="label">On board</h2>
        <input v-if="(cargo?.stock.length ?? 0) > 6" v-model="filter" class="text" placeholder="Filter" aria-label="Filter what is on board" spellcheck="false" autocomplete="off" />
        <span class="spacer" />
        <button class="btn btn--md btn--bare btn--icon" aria-label="Load again" title="Load again" :disabled="busy" @click="load"><FaIcon :icon="faArrowsRotate" /></button>
        <button v-if="cargo?.inventory.entriesCount" class="btn btn--md btn--bare" :disabled="busy" @click="twice('clear', clear)" @blur="sure = null"><FaIcon :icon="faTrash" /> {{ sure === "clear" ? "Remove everything and its log?" : "Clear" }}</button>
      </div>
      <LoadingRows v-if="!cargo && !problem">Loading what is on board…</LoadingRows>
      <p v-else-if="cargo && !cargo.stock.length" class="sub arrive">Nothing on board.</p>
      <table v-if="cargo?.stock.length">
        <thead><tr><th scope="col">Goods</th><th scope="col" class="kind">Kind</th><th scope="col" class="right quality">Quality</th><th scope="col" class="right">Amount</th><th><span class="unseen">Take out</span></th></tr></thead>
        <TransitionGroup tag="tbody" name="list" appear>
          <tr v-for="l in stock" :key="lotKey(l)">
            <th scope="row"><div class="goods"><i :style="{ background: colour(l.name) }" /><span :title="l.name">{{ l.name }}</span><span v-if="l.crafted" class="tag">{{ lotNote(l) }}</span></div></th>
            <td v-if="taking?.key === lotKey(l)" colspan="4">
              <form class="take" @submit.prevent="take(l)">
                <input v-model="taking.quantity" class="text" type="number" min="0" :max="l.netQuantity" :step="l.category === 'commodity' ? 'any' : 1" :aria-label="`How much ${l.name} to take out`" />
                <button class="btn btn--md btn--primary" type="submit" :disabled="busy">Take out</button>
                <button class="btn btn--md btn--bare" type="button" @click="taking = null">Cancel</button>
              </form>
            </td>
            <template v-else>
              <td class="kind">{{ CATEGORIES[l.category] ?? l.category }}</td>
              <td class="right quality">{{ l.category === "commodity" ? l.quality : null }}</td>
              <td class="right">{{ amount(l.netQuantity, l.unit) }}</td>
              <td class="right"><button class="btn btn--sm btn--icon" :disabled="busy" :aria-label="`Take out ${l.name}`" title="Take out" @click="taking = { key: lotKey(l), quantity: l.netQuantity }"><FaIcon :icon="faArrowUp" /></button></td>
            </template>
          </tr>
          <tr v-if="!stock.length" key="none"><td colspan="5" class="sub">Nothing matches.</td></tr>
        </TransitionGroup>
      </table>
    </div>

    <div class="more">
      <form class="deposit pane" @submit.prevent="deposit">
        <h2 class="label">Put in</h2>
        <div class="fields">
          <div class="search">
            <label>Goods<input v-model="text" class="text" placeholder="Search the catalogue" maxlength="200" spellcheck="false" autocomplete="off" @input="look" /></label>
            <ul v-if="found.length && !goods" class="found arrive">
              <li v-for="g in found" :key="g.id"><button type="button" @click="pick(g)">{{ g.name }}</button></li>
            </ul>
          </div>
          <label class="category">Kind<select v-model="category" class="text" @change="pickCategory">
            <option v-for="(title, id) in CATEGORIES" :key="id" :value="id">{{ title }}</option>
          </select></label>
        </div>
        <p v-if="searchProblem" class="sub">{{ searchProblem }}</p>
        <p v-else-if="searching" class="sub waiting" role="status">Searching…</p>
        <p v-else-if="text.trim().length >= 2 && !goods" class="sub">{{ found.length ? "Pick one, or keep the name as typed." : "Not in the catalogue. It is saved by this name." }}</p>
        <div class="fields">
          <label>{{ units.length > 1 ? "Amount" : unit === "scu" ? "Amount in SCU" : "Pieces" }}<input v-model="quantity" class="text" type="number" min="0" :step="whole ? 1 : 'any'" placeholder="0" /></label>
          <label v-if="units.length > 1">Unit<select v-model="unit" class="text"><option value="scu">SCU</option><option value="units">Pieces</option></select></label>
          <label v-if="category === 'commodity'">Quality (optional)<input v-model="quality" class="text" type="number" min="0" max="1000" step="1" placeholder="0 to 1000" /></label>
          <button class="btn btn--md btn--primary" type="submit" :disabled="!ready || busy"><FaIcon :icon="faArrowDown" /> Put in</button>
        </div>
      </form>

      <section v-if="cargo?.entries.length" class="log">
        <h2 class="label">Log</h2>
        <TransitionGroup tag="ul" name="list" appear>
          <li v-for="e in cargo.entries" :key="e.id">
            <FaIcon :icon="e.entryType === 'deposit' ? faArrowDown : faArrowUp" class="way" :class="`way--${e.entryType}`" />
            <div class="what">
              <b :title="e.name">{{ e.name }}</b>
              <span class="sub" :title="new Date(e.createdAt).toLocaleString()">{{ [e.entryType === "deposit" ? "Put in" : "Taken out", when(e.createdAt), e.transferId ? "transfer" : null, e.notes].filter(Boolean).join(" · ") }}</span>
            </div>
            <span class="count">{{ amount(e.quantity, e.unit) }}</span>
            <button v-if="!e.transferId" class="btn btn--sm btn--bare" :class="{ 'btn--icon': sure !== e.id }" :disabled="busy" :aria-label="sure === e.id ? `Confirm: undo ${e.name}` : `Undo: ${e.name}`" title="Undo: takes this entry out of the log" @click="twice(e.id, () => undo(e.id))" @blur="sure = null"><template v-if="sure === e.id">Undo?</template><FaIcon v-else :icon="faRotateLeft" /></button>
          </li>
        </TransitionGroup>
      </section>
    </div>
  </section>
</template>

<style scoped>
.inventory { display: grid; grid-template-columns: minmax(0, 1fr) 380px; gap: 20px; }
.stock, .more { display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow-y: auto; }
.stock { gap: 10px; }
.more { gap: 18px; }
h2, p { margin: 0; }
.tools { display: flex; align-items: center; gap: 8px; margin-top: 6px; }
table { width: 100%; border-spacing: 0; background: var(--color-panel); border: 1px solid var(--color-edge-soft); border-radius: 12px; }
thead th { position: sticky; top: 0; z-index: 1; padding: 9px 14px; font-size: 0.75rem; font-weight: 400; text-align: left; color: var(--color-text-dim); background: var(--color-page); border-bottom: 1px solid var(--color-edge-soft); }
thead th:first-child { border-top-left-radius: 11px; }
thead th:last-child { width: 1%; border-top-right-radius: 11px; }
.right { text-align: right; }
.unseen { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
tbody th, tbody td { height: 46px; padding: 6px 14px; font-size: 0.875rem; font-weight: 400; font-variant-numeric: tabular-nums; border-bottom: 1px solid var(--color-edge-faint); }
tbody tr:last-child > * { border-bottom: 0; }
tbody th { width: 45%; max-width: 0; text-align: left; }
.goods { display: flex; align-items: center; gap: 10px; min-width: 0; font-weight: 600; color: var(--color-lifted); }
.goods i { flex: none; width: 12px; height: 12px; border-radius: 3px; }
.goods > span:not(.tag) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
td { white-space: nowrap; }
.kind { color: var(--color-text-dim); }
.take { display: flex; justify-content: flex-end; gap: 6px; }
.take .text { width: 100px; }
.deposit { display: grid; flex: none; gap: 12px; padding: 16px; }
.fields { display: flex; align-items: flex-end; gap: 10px; }
.fields > * { flex: 1; min-width: 0; }
.fields > .btn { flex: none; }
.fields > .category { flex: 0 1 130px; }
label { display: grid; gap: 5px; font-size: 0.75rem; color: var(--color-text-dim); }
label .text { width: 100%; min-width: 0; min-height: var(--field, 36px); }
.search { position: relative; }
ul { margin: 0; padding: 0; list-style: none; }
.found { position: absolute; z-index: 2; top: 100%; right: 0; left: 0; max-height: 220px; margin-top: 4px; overflow-y: auto; background: var(--color-panel); border: 1px solid var(--color-edge); border-radius: 6px; }
.found button { width: 100%; padding: 8px 10px; font: inherit; font-size: 0.875rem; text-align: left; color: var(--color-text); background: none; border: 0; cursor: pointer; }
.found button:hover, .found button:focus-visible { outline: none; background: var(--color-control-hover); color: var(--color-lifted); }
.log { display: grid; gap: 8px; }
.log li { display: flex; align-items: center; gap: 12px; min-height: 50px; border-top: 1px solid var(--color-edge-faint); }
.way { flex: none; width: 13px; color: var(--color-warning-text); }
.way--deposit { color: var(--color-success-text); }
.what { display: grid; flex: 1; min-width: 0; }
.what > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.what b { font-size: 0.875rem; font-weight: 400; color: var(--color-lifted); }
.what .sub { font-size: 0.75rem; }
.count { flex: none; font-size: 0.875rem; font-variant-numeric: tabular-nums; }
@media (max-width: 1099px) { .inventory { grid-template-columns: minmax(0, 1fr) 320px; } .kind { display: none; } }
@media (max-width: 900px) {
  .inventory { grid-template-columns: minmax(0, 1fr); }
  .stock, .more { overflow: visible; }
}
@media (min-width: 1900px) { .inventory { grid-template-columns: minmax(0, 1.36fr) minmax(0, 1fr); gap: 24px; } }
html.edge tbody th, html.edge tbody td { height: 60px; font-size: 1rem; }
html.edge .found button { min-height: var(--tap); font-size: 1rem; }
</style>
