<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faCheck, faLocationArrow, faPen, faPlus, faCopy, faShareNodes, faTrash } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import HotkeyRow from "./HotkeyRow.vue";
import MarkerAudience from "./MarkerAudience.vue";
import MarkerForm from "./MarkerForm.vue";
import SettingRow from "./SettingRow.vue";
import { ago, climb, degrees, FEW, KINDS, kindOf, nearestFirst, sharedWith, step, systemName, useMarkers, type Marker } from "../lib/markers";

const { status, markers, error, locate, stopWaiting, edit, remove, guide, code, add, share, keep, theirs, autoShip } = useMarkers();
const emit = defineEmits<{ openSync: [] }>();
/** The marker whose audience is being chosen. */
const sharing = ref<string | null>(null);
const filter = ref("");
const pasted = ref("");
const everything = ref(false);
const removing = ref<string | null>(null);
const copied = ref<string | null>(null);
const now = ref(Date.now());
const clock = window.setInterval(() => (now.value = Date.now()), 10_000);
onUnmounted(() => clearInterval(clock));

const query = computed(() => filter.value.trim().toLowerCase());
const matches = (m: Marker, from = "") => `${m.name}\n${m.note}\n${m.near ?? ""}\n${kindOf(m.kind).title}\n${systemName(m.spot.system)}\n${sharedWith(m)}\n${from}`.toLowerCase().includes(query.value);
const shown = computed(() => markers.value.filter((m) => matches(m)));

// Only a few at first: the player's own stay in sight.
const matching = computed(() => nearestFirst(theirs.value.filter((m) => matches(m, m.from))));
const shownTheirs = computed(() => (everything.value || query.value ? matching.value : matching.value.slice(0, FEW)));

const sync = computed(() => {
  const s = status.value;
  switch (s?.sync) {
    case "synced":
      return { text: "Synced with your Fleetyards account, where they are on the star map. Only you see them, and those you share one with." };
    case "local":
      return { text: "On this computer only. Connect your Fleetyards account to have them on its star map and share them with your squad, friends and fleets.", action: "Connect" };
    case "no-scope":
      return { text: "On this computer only: your Fleetyards login needs a new permission to sync and share them.", action: "Update permissions", warn: true };
    case "unavailable":
      return { text: "On this computer only: Fleetyards doesn't keep markers yet." };
    case "error":
      return { text: `Not synced right now. ${s.syncProblem ?? ""}`, warn: true };
    default:
      return null;
  }
});
const way = computed(() => status.value?.guide?.way ?? null);

const where = (m: Marker) =>
  [m.near !== m.name && m.near, systemName(m.spot.system), new Date(m.spot.at).toLocaleDateString(), sharedWith(m) && `shared with ${sharedWith(m)}`, m.shared && !m.helper && "from somebody else", m.ship && "moves with your ship"].filter(Boolean).join(" · ");

// What is being typed: the page is drawn again now and then, which would put the
// saved text back.
const draft = ref<{ key: string; text: string } | null>(null);
const typed = (m: Marker, field: "name" | "note") => (draft.value?.key === `${m.id}:${field}` ? draft.value.text : m[field]);
const type = (m: Marker, field: "name" | "note", e: Event) => (draft.value = { key: `${m.id}:${field}`, text: (e.target as HTMLInputElement).value });

async function change(m: Marker, field: "name" | "note" | "kind", e: Event) {
  const input = e.target as HTMLInputElement | HTMLSelectElement;
  const value = input.value.trim();
  if (value !== m[field]) await edit(m, { [field]: value });
  // A refused name goes back to what it was.
  await nextTick();
  const saved = markers.value.find((x) => x.id === m.id);
  if (saved) input.value = saved[field];
}

const choose = (m: Marker) => (sharing.value = sharing.value === m.id ? null : m.id);

/** The name can be typed over at any time; this only shows where. */
function rename(e: MouseEvent) {
  const name = (e.currentTarget as HTMLElement).closest("li")?.querySelector<HTMLInputElement>(".name");
  name?.focus();
  name?.select();
}

async function copy(m: Marker) {
  const text = await code(m.id);
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    copied.value = m.id;
    setTimeout(() => copied.value === m.id && (copied.value = null), 2000);
  } catch {
    error.value = "The code could not be copied.";
  }
}

async function confirmRemove(m: Marker) {
  if (removing.value !== m.id) return void (removing.value = m.id);
  removing.value = null;
  await remove(m.id);
}

async function addTheirs() {
  if (pasted.value.trim() && (await add(pasted.value))) pasted.value = filter.value = "";
}
</script>

<template>
  <section class="markers">
    <div class="columns">
      <div>
        <p class="intro">Save where you are in game, and let the vitals HUD guide you back. The game only gives your exact position when asked with its chat command /showlocation.</p>
        <h2>New marker</h2>
        <MarkerForm :status="status" />
        <p v-if="error || status?.problem" class="warn" role="alert">{{ error ?? status?.problem }}</p>
        <h2>Keys and codes</h2>
        <HotkeyRow
          action="mark"
          title="Marker key"
          :hint="
            status?.types
              ? 'In game: opens the chat, sends /showlocation for you and saves a marker. While the HUD guides you to one, it updates the way instead. Don\'t press it while you write in the chat: the message would be sent.'
              : 'In game: then type /showlocation into the chat to save a marker, or to update the way while the HUD guides you to one.'
          "
        />
        <HotkeyRow
          action="name"
          title="Marker key with a name"
          :hint="
            status?.types
              ? 'In game: saves a marker the same way, also while the HUD guides you, then lets you type its name. Esc keeps the name of the place.'
              : 'In game: then type /showlocation into the chat to save a marker, also while the HUD guides you, and type its name. Esc keeps the name of the place.'
          "
        />
        <HotkeyRow
          action="ship"
          title="Ship marker key"
          :hint="
            status?.types
              ? 'In game: marks where your ship is, the same way. Each ship you fly has one marker, and the key moves it. You get a reminder when you leave the pilot seat.'
              : 'In game: then type /showlocation into the chat to mark where your ship is. Each ship you fly has one marker, and the key moves it. You get a reminder when you leave the pilot seat.'
          "
        />
        <SettingRow
          v-if="status?.types"
          title="Update the ship marker by itself"
          hint="When you leave the pilot seat of a ship that has a marker, the overlay sends /showlocation without a key press and moves the marker there. Don't write in the chat at that moment: the message would be sent."
          :on="status.autoShip"
          @change="autoShip"
        />
        <SettingRow v-if="status?.guide" title="Update the way without the key" :hint="status.types ? 'Switches to the game for a moment to ask it where you are' : 'Then type /showlocation into the game\'s chat within 2 minutes'">
          <button v-if="status.state === 'waiting'" class="btn btn--xs active" @click="stopWaiting">Waiting for the game… Cancel</button>
          <button v-else class="btn btn--xs" :disabled="status.state === 'typing'" @click="locate">{{ status.state === "typing" ? "Asking the game…" : "Update the way" }}</button>
        </SettingRow>
        <SettingRow title="Marker from somebody else" hint="Paste the code they gave you">
          <form class="code" @submit.prevent="addTheirs">
            <input v-model="pasted" class="text" placeholder="FYM1-…" aria-label="Marker code" spellcheck="false" autocomplete="off" />
            <button class="btn btn--xs" type="submit" :disabled="!pasted.trim()"><FaIcon :icon="faPlus" /> Add</button>
          </form>
        </SettingRow>
      </div>

      <div class="places">
        <div v-if="status?.guide" class="guide" role="status">
          <FaIcon :icon="faLocationArrow" class="guide__icon" />
          <div class="guide__text">
            <strong>{{ status.guide.name }}</strong>
            <span>
              {{ step(way, status.guide.estimated) }}<template v-if="way?.step === 'ground'"><template v-if="way.bearing !== null">, course {{ degrees(way.bearing) }}</template><template v-if="climb(way.up)">, {{ climb(way.up) }}</template></template>
              <span class="sub since">{{ status.fix ? ` · ${status.guide.estimated ? 'estimated, ' : ''}you were located ${ago(status.fix.at, now)}` : " · press the marker key in game" }}</span>
            </span>
          </div>
          <button class="btn btn--xs" @click="guide(null)">Stop</button>
        </div>

        <div v-if="markers.length || theirs.length" class="tools">
          <input v-model="filter" class="text tools__filter" placeholder="Filter" aria-label="Filter markers" spellcheck="false" autocomplete="off" />
          <button class="btn btn--xs" @click="invoke('app_open', { page: 'map' })">Open the map</button>
        </div>

        <div class="lists" :class="{ 'lists--two': theirs.length }">
          <section v-if="theirs.length" class="lists__theirs">
            <div class="head">
              <span class="label">Shared with you</span>
              <button v-if="!query && matching.length > FEW" class="btn btn--xs" :aria-expanded="everything" @click="everything = !everything">{{ everything ? "Show fewer" : `Show all ${matching.length}` }}</button>
            </div>
            <TransitionGroup tag="ul" name="list" appear>
              <li v-for="m in shownTheirs" :key="m.id" :class="{ on: status?.guiding === m.id }">
                <span class="kind" :title="kindOf(m.kind).title"><FaIcon :icon="kindOf(m.kind).icon" /></span>
                <div class="what">
                  <span class="theirs"><b>{{ m.name }}</b> {{ m.note }}</span>
                  <span class="sub where">{{ [`from ${m.from}`, sharedWith(m, false), m.near !== m.name && m.near, systemName(m.spot.system)].filter(Boolean).join(" · ") }}</span>
                </div>
                <button class="btn btn--xs go" :class="{ active: status?.guiding === m.id }" @click="guide(status?.guiding === m.id ? null : m.id)">
                  {{ status?.guiding === m.id ? "Stop" : "Guide me" }}
                </button>
                <button class="btn btn--xs" title="Add it to your own markers. This one goes when they stop sharing it with you." :aria-label="`Keep ${m.name}`" @click="keep(m.id)">Keep</button>
              </li>
            </TransitionGroup>
            <p v-if="!shownTheirs.length" class="sub">None of these matches.</p>
          </section>

          <section>
            <template v-if="markers.length">
              <div class="head">
                <span class="label">{{ markers.length }} {{ markers.length === 1 ? "marker" : "markers" }}</span>
              </div>
              <TransitionGroup tag="ul" name="list" appear>
                <li v-for="m in shown" :key="m.id" :class="{ on: status?.guiding === m.id }">
                  <label class="kind" :title="kindOf(m.kind).title">
                    <FaIcon :icon="kindOf(m.kind).icon" />
                    <select :value="m.kind" :aria-label="`Kind of ${m.name}`" @change="change(m, 'kind', $event)">
                      <option v-for="(k, id) in KINDS" :key="id" :value="id">{{ k.title }}</option>
                    </select>
                  </label>
                  <div class="what">
                    <div class="what__edit">
                      <input class="text quiet name" :value="typed(m, 'name')" aria-label="Name" maxlength="60" autocomplete="off" @input="type(m, 'name', $event)" @blur="draft = null" @change="change(m, 'name', $event)" @keydown.enter="($event.target as HTMLInputElement).blur()" />
                      <input class="text quiet note" :value="typed(m, 'note')" :aria-label="`Note on ${m.name}`" placeholder="Add a note" maxlength="200" autocomplete="off" @input="type(m, 'note', $event)" @blur="draft = null" @change="change(m, 'note', $event)" @keydown.enter="($event.target as HTMLInputElement).blur()" />
                    </div>
                    <span class="sub where">{{ where(m) }}</span>
                  </div>
                  <button class="btn btn--xs go" :class="{ active: status?.guiding === m.id }" @click="guide(status?.guiding === m.id ? null : m.id)">
                    {{ status?.guiding === m.id ? "Stop" : "Guide me" }}
                  </button>
                  <button class="btn btn--xs" title="Rename" :aria-label="`Rename ${m.name}`" @click="rename"><FaIcon :icon="faPen" /></button>
                  <button
                    v-if="!m.helper"
                    class="btn btn--xs"
                    :class="{ active: sharedWith(m) }"
                    :aria-expanded="sharing === m.id"
                    :title="sharedWith(m) ? `Shared with ${sharedWith(m)}` : 'Share with your squad, friends or fleets'"
                    :aria-label="`Choose who sees ${m.name}`"
                    @click="choose(m)"
                  >
                    <FaIcon :icon="faShareNodes" />
                  </button>
                  <button class="btn btn--xs" :title="copied === m.id ? 'Copied' : 'Copy a code to share. Anyone with it can find this place.'" :aria-label="copied === m.id ? 'Copied' : `Copy a code for ${m.name}`" @click="copy(m)">
                    <FaIcon :icon="copied === m.id ? faCheck : faCopy" />
                  </button>
                  <button class="btn btn--xs remove" :title="`Remove ${m.name}`" :aria-label="removing === m.id ? `Confirm removing ${m.name}` : `Remove ${m.name}`" @click="confirmRemove(m)" @blur="removing = null">
                    <template v-if="removing === m.id">Remove?</template>
                    <FaIcon v-else :icon="faTrash" />
                  </button>
                  <MarkerAudience v-if="sharing === m.id" class="audience arrive" :marker="m" :status="status" :share="share" />
                </li>
              </TransitionGroup>
              <p v-if="!shown.length" class="sub">No marker matches.</p>
            </template>
            <p v-else class="sub none arrive">No markers yet.</p>
          </section>
        </div>
        <p v-if="sync" class="sync" :class="sync.warn ? 'warn' : 'sub'">
          {{ sync.text }}
          <a v-if="sync.action" href="#" @click.prevent="emit('openSync')">{{ sync.action }}</a>
        </p>
      </div>
    </div>
  </section>
</template>

<style scoped>
.markers { min-width: 0; }
/* Side by side where there is room. */
@media (min-width: 1200px) {
  .columns { display: grid; grid-template-columns: minmax(480px, 32%) minmax(0, 1fr); gap: 48px; align-items: start; }
  .places > :first-child { margin-top: 0; }
}
/* Wide screens, and above all the Xeneon Edge, have the room beside but not below. */
@media (min-width: 2200px), (min-width: 1600px) and (max-height: 600px) {
  .lists--two { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 40px; align-items: start; }
  .lists--two .lists__theirs { order: 1; }
  .lists--two ul { display: block; }
  /* Both lists begin at the same height, with a button in the heading or not. */
  .lists--two .head { min-height: 29px; }
  :global(html.edge .lists--two .head) { min-height: var(--tap); }
}
h2 { margin: 24px 0 10px; font-size: 1rem; font-weight: 600; color: var(--color-lifted); }
.code { display: flex; gap: 8px; }
.code .text { width: 200px; }
.warn { margin: 12px 0 0; }
.guide { display: flex; align-items: center; gap: 14px; margin-top: 18px; padding: 12px 14px; background: color-mix(in srgb, var(--color-primary) 14%, transparent); border: 1px solid color-mix(in srgb, var(--color-primary) 45%, transparent); border-radius: var(--radius-control); }
.guide__icon { color: var(--color-primary-tint); }
.guide__text { flex: 1; min-width: 0; display: grid; font-size: 0.875rem; }
.guide__text strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--color-lifted); }
.since { white-space: pre-wrap; }
.head { display: flex; align-items: center; justify-content: space-between; margin: 22px 0 6px; }
.tools { display: flex; justify-content: flex-end; gap: 8px; margin-top: 18px; }
.tools__filter { width: 220px; }
.audience { flex-basis: 100%; margin: 2px 0 8px 42px; }
.none { margin-top: 18px; }
ul { margin: 0; padding: 0; list-style: none; }
@media (min-width: 1200px) { ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 640px), 1fr)); column-gap: 40px; } }
li { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-height: 58px; padding: 6px 0; border-top: 1px solid var(--color-edge-faint); }
.kind { position: relative; flex: none; display: grid; place-items: center; width: 34px; height: 34px; color: var(--color-gray-light); border-radius: 7px; }
.kind:hover { background: color-mix(in srgb, var(--color-gray-light) 12%, transparent); }
.kind:focus-within { outline: 2px solid var(--color-primary); }
li.on .kind { color: var(--color-primary-tint); }
.kind select { position: absolute; inset: 0; width: 100%; opacity: 0; cursor: pointer; }
.kind option { color: var(--color-text); background: var(--color-gray-black); }
.what { container-type: inline-size; flex: 1; min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); }
.what__edit { display: flex; gap: 4px; }
/* Beside four finger-sized buttons there is no room for both. */
@container (max-width: 340px) { .what__edit { flex-direction: column; } .what__edit .text { flex: none; width: 100%; } }
.name { flex: 0 1 210px; min-width: 0; font-weight: 600; color: var(--color-lifted); text-overflow: ellipsis; }
.note { flex: 1; width: 0; min-width: 0; text-overflow: ellipsis; }
.quiet:not(:hover, :focus) { background: transparent; border-color: transparent; }
.theirs { padding-left: 9px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 0.875rem; }
.theirs b { margin-right: 6px; font-weight: 600; color: var(--color-lifted); }
span.kind:hover { background: none; }
.sync { margin: 14px 0 0; }
.where { padding-left: 9px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.go { width: 78px; }
.remove { width: 78px; }
</style>
