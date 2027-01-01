<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faLocationDot, faXmark } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import HotkeyRow from "./HotkeyRow.vue";
import SettingRow from "./SettingRow.vue";
import { KINDS, coming, kindOf, money, placeName, useBeacons, type Beacon, type BeaconHere } from "../lib/beacons";
import { ago, useMarkers } from "../lib/markers";
import { memberView, type SquadStatus } from "../lib/squad";

const emit = defineEmits<{ openSync: [] }>();

const { status, error, busy, refresh, send, close, respond, withdraw, decline, mute } = useBeacons();
const { status: marks, error: unlocated, locate: ask } = useMarkers();
const squad = ref<SquadStatus | null>(null);
const here = ref<BeaconHere | null>(null);
const now = ref(Date.now());

// Who gets it and what it says about the place are remembered.
const saved = JSON.parse(localStorage.getItem("beacon-form") ?? "{}") as { squad?: boolean; friends?: boolean; fleetIds?: string[]; place?: boolean };
const form = reactive({ kind: "medical", note: "", reward: null as number | "" | null, helpers: 1, squad: saved.squad ?? true, friends: saved.friends ?? false, fleetIds: saved.fleetIds ?? [], place: saved.place ?? true, exact: false });

const own = computed(() => status.value?.own ?? null);
const others = computed(() => (status.value?.beacons ?? []).filter((b) => new Date(b.expiresAt).getTime() > now.value).sort((a, b) => Number(b.helping) - Number(a.helping)));
const fleets = computed(() => status.value?.fleets ?? []);
const inSquad = computed(() => !!squad.value?.squad);
// A fleet that was left since is not asked.
const chosen = computed(() => form.fleetIds.filter((id) => fleets.value.some((f) => f.id === id)));
const friends = computed(() => status.value?.friendCount ?? 0);
const reaches = computed(() => (inSquad.value && form.squad) || (friends.value > 0 && form.friends) || chosen.value.length > 0);
const fixAge = computed(() => (here.value?.fixAt ? ago(here.value.fixAt, now.value) : null));

const left = (b: Beacon) => {
  const min = Math.ceil((new Date(b.expiresAt).getTime() - now.value) / 60_000);
  return min > 1 ? `${min} min left` : "about to end";
};
const to = (b: Beacon) => [b.squad && "your squad", b.friends && (b.id === own.value?.id ? "your friends" : "a friend"), ...b.fleets.map((f) => f.name)].filter(Boolean).join(", ");
const full = (b: Beacon) => b.helperCount >= b.helpersWanted;
const elsewhere = (b: Beacon) => !!b.shard && !!here.value?.shard && b.shard !== here.value.shard;

async function submit() {
  localStorage.setItem("beacon-form", JSON.stringify({ squad: form.squad, friends: form.friends, fleetIds: chosen.value, place: form.place }));
  const ok = await send({
    kind: form.kind,
    note: form.note,
    reward: Number(form.reward) || null,
    helpersWanted: Math.max(1, Math.round(form.helpers) || 1),
    squad: form.squad && inSquad.value,
    friends: form.friends && friends.value > 0,
    fleetIds: chosen.value,
    place: form.place,
    exact: form.exact && !!here.value?.fixAt,
  });
  if (ok) Object.assign(form, { note: "", reward: null, helpers: 1, exact: false });
}

async function locate() {
  await ask();
  await look();
}

async function look() {
  now.value = Date.now();
  here.value = await invoke<BeaconHere>("beacons_here");
  squad.value = await invoke<SquadStatus>("squad_status");
}
// In game the overlay hears of changes at once; otherwise the page asks.
let ticks = 0;
const clock = window.setInterval(() => {
  look();
  if (++ticks % 4 === 0 && !status.value?.live && status.value?.access === "ready") refresh();
}, 5000);
onMounted(() => {
  look();
  refresh();
});
onUnmounted(() => clearInterval(clock));

const member = (b: Beacon) => {
  const m = squad.value?.squad?.members.find((x) => x.id === b.user.id);
  return m ? memberView(m, now.value, squad.value!.shard) : null;
};
</script>

<template>
  <section class="beacons">
    <p class="intro">Call your squad, fleets and friends for help, with a reward if you like, and answer their calls.</p>

    <p v-if="status?.access === 'loading'" class="ask" :class="{ waiting: !status.problem }" role="status">{{ status.problem ?? "Loading the beacons…" }}</p>
    <p v-else-if="status?.access === 'unlinked'" class="ask">Beacons need your Fleetyards account. <button class="btn btn--xs" @click="emit('openSync')">Connect</button></p>
    <p v-else-if="status?.access === 'no-scope'" class="ask">Your Fleetyards login needs a new permission for beacons. <button class="btn btn--xs" @click="emit('openSync')">Update permissions</button></p>
    <p v-else-if="status?.access === 'unavailable'" class="ask">Fleetyards doesn't offer beacons yet.</p>
    <template v-else-if="status">
      <p v-if="error || status.problem" class="warn" role="alert">{{ error ?? status.problem }}</p>

      <div class="columns">
        <div>
          <div v-if="own" class="own" role="status">
            <div class="own__head">
              <FaIcon :icon="kindOf(own.kind).icon" class="own__icon" />
              <strong>Your beacon: {{ kindOf(own.kind).title }}</strong>
              <span class="sub">{{ left(own) }}</span>
            </div>
            <p class="own__what">{{ [own.note, own.reward && money(own.reward), placeName(own.place), `to ${to(own)}`].filter(Boolean).join(" · ") }}</p>
            <TransitionGroup v-if="own.helpers.length" tag="ul" name="list" appear class="helpers">
              <li v-for="h in own.helpers" :key="h.id">
                <span>{{ h.username }} is on the way</span>
                <button class="btn btn--xs btn--bare" :title="`Send ${h.username} away`" :aria-label="`Send ${h.username} away`" :disabled="busy" @click="decline(own.id, h.id)"><FaIcon :icon="faXmark" /></button>
              </li>
            </TransitionGroup>
            <p v-else class="own__what arrive">Nobody is on the way yet.</p>
            <div class="buttons">
              <button class="btn btn--xs" :disabled="busy" @click="close(own.id, true)">I've been helped</button>
              <button class="btn btn--xs" :disabled="busy" @click="close(own.id, false)">Cancel the beacon</button>
            </div>
          </div>

          <form v-else class="new" @submit.prevent="submit">
            <h2>Send a beacon</h2>
            <div class="kinds" role="radiogroup" aria-label="What you need">
              <button v-for="(k, id) in KINDS" :key="id" type="button" class="btn btn--xs" :class="{ active: form.kind === id }" role="radio" :aria-checked="form.kind === id" @click="form.kind = String(id)"><FaIcon :icon="k.icon" /> {{ k.title }}</button>
            </div>
            <div class="fields">
              <label class="entry entry--note"><span>Note</span><input v-model="form.note" class="text" maxlength="200" placeholder="What happened, what to bring" autocomplete="off" /></label>
              <label class="entry"><span>Reward in aUEC</span><input v-model="form.reward" class="text" type="number" min="0" max="1000000000" step="1" placeholder="None" /></label>
              <label class="entry entry--helpers"><span>Helpers</span><input v-model="form.helpers" class="text" type="number" min="1" max="20" step="1" required /></label>
            </div>
            <fieldset class="checks">
              <legend>Who gets it</legend>
              <label :class="{ off: !inSquad }"><input v-model="form.squad" type="checkbox" :disabled="!inSquad" /> My squad<small v-if="!inSquad"> (you're in none)</small></label>
              <label :class="{ off: !friends }"><input v-model="form.friends" type="checkbox" :disabled="!friends" /> My friends<small>{{ friends ? ` (${friends})` : " (none on Fleetyards yet)" }}</small></label>
              <label v-for="f in fleets" :key="f.id"><input v-model="form.fleetIds" type="checkbox" :value="f.id" /> {{ f.name }}</label>
            </fieldset>
            <fieldset class="checks">
              <legend>What it says about where you are</legend>
              <label><input v-model="form.place" type="checkbox" /> The place<small>{{ here?.place ? `: ${here.place}` : " (the game doesn't say right now)" }}</small></label>
              <label :class="{ off: !here?.fixAt || !form.place }">
                <input v-model="form.exact" type="checkbox" :disabled="!here?.fixAt || !form.place" /> My exact position, only for helpers<small v-if="fixAge">: located {{ fixAge }}</small>
              </label>
              <button v-if="marks?.state === 'waiting'" type="button" class="btn btn--xs active" @click="invoke('markers_stop_waiting')">Type /showlocation into the chat… Cancel</button>
              <button v-else type="button" class="btn btn--xs" :disabled="marks?.state === 'typing'" :title="marks?.types ? 'Switches to the game for a moment to ask it where you are' : 'Then type /showlocation into the game\'s chat within 2 minutes'" @click="locate">{{ marks?.state === "typing" ? "Asking the game…" : fixAge ? "Locate me again" : "Locate me" }}</button>
              <p v-if="unlocated" class="warn" role="alert">{{ unlocated }}</p>
            </fieldset>
            <div class="buttons">
              <button class="btn btn--xs send" type="submit" :disabled="busy || !reaches">Send the beacon</button>
              <span class="sub">{{ reaches ? "Ends by itself after an hour. A reward is paid between you in game." : "Choose who gets it first." }}</span>
            </div>
          </form>
        </div>

        <div>
          <h2>Open beacons</h2>
          <TransitionGroup v-if="others.length" tag="ul" name="list" appear class="list">
            <li v-for="b in others" :key="b.id" :class="{ on: b.helping }">
              <FaIcon :icon="kindOf(b.kind).icon" class="list__icon" />
              <div class="list__what">
                <span class="list__title"><strong>{{ b.user.username }}</strong> {{ kindOf(b.kind).needs }}<b v-if="b.reward" class="reward">{{ money(b.reward) }}</b></span>
                <span v-if="b.note" class="list__note">{{ b.note }}</span>
                <span class="sub">
                  <template v-if="placeName(b.place)"><FaIcon :icon="faLocationDot" /> {{ placeName(b.place) }} · </template>{{ to(b) }} · {{ left(b) }}<template v-if="member(b) && !member(b)!.quiet"> · {{ member(b)!.state.text }}</template><template v-if="elsewhere(b)"> · on another server</template>
                </span>
                <span v-if="b.helperCount" class="sub">On the way: {{ coming(b) }}</span>
              </div>
              <button v-if="b.helping" class="btn btn--xs" :disabled="busy" @click="withdraw(b.id)">I can't come</button>
              <span v-else-if="b.declined" class="sub">Doesn't need you</span>
              <span v-else-if="full(b)" class="sub">Enough helpers</span>
              <button v-else class="btn btn--xs go" :disabled="busy" @click="respond(b.id)">I'm on my way</button>
            </li>
          </TransitionGroup>
          <p v-else class="sub none arrive">Nobody needs help right now.</p>
        </div>

        <div>
          <h2>Hear about</h2>
          <HotkeyRow action="beacon" title="Beacon key" hint="In game: answers a new beacon while the HUD shows it, for 30 seconds. Otherwise opens this page." />
          <SettingRow title="Kinds" hint="Tell me about new beacons for these, on the HUD, or as a notification without it">
            <div class="kinds kinds--mute">
              <button v-for="(k, id) in KINDS" :key="id" class="btn btn--xs" :class="{ active: !status.muted.includes(String(id)) }" :aria-pressed="!status.muted.includes(String(id))" :title="k.title" :aria-label="k.title" @click="mute(String(id), !status.muted.includes(String(id)))"><FaIcon :icon="k.icon" /></button>
            </div>
          </SettingRow>
        </div>
      </div>
    </template>
  </section>
</template>

<style scoped>
.beacons { min-width: 0; }
.beacons p { margin: 0 0 10px; }
h2 { margin: 24px 0 10px; font-size: 1rem; font-weight: 600; color: var(--color-lifted); }
/* Side by side where there is room: the form, then what is open and what to hear about under or beside it. */
@media (min-width: 1200px) {
  .columns { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 40px; align-items: start; }
  .columns > :first-child { grid-row: span 2; }
  .columns > :nth-child(2) h2 { margin-top: 0; }
}
@media (min-width: 1900px) {
  .columns { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .columns > :first-child { grid-row: auto; }
  .columns h2 { margin-top: 0; }
}
.ask { display: flex; align-items: center; gap: 10px; font-size: 0.875rem; }
.new { padding: 14px 16px; background: color-mix(in srgb, var(--color-surface) 44%, transparent); border: 1px solid var(--color-edge-faint); border-radius: var(--radius-control); }
.new h2 { margin-top: 0; }
.kinds { display: flex; flex-wrap: wrap; gap: 6px; }
.kinds--mute .btn:not(.active) { opacity: 0.45; }
.fields { display: flex; gap: 10px; margin: 14px 0; }
.entry { display: grid; gap: 4px; width: 150px; font-size: 0.8125rem; color: var(--color-text-dim); }
.entry .text { width: 100%; min-width: 0; }
.entry--note { flex: 1; }
.entry--helpers { width: 76px; }
.checks { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 18px; margin: 0 0 14px; padding: 0; border: 0; font-size: 0.875rem; }
.checks legend { margin-bottom: 6px; padding: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
.checks label { cursor: pointer; }
.checks label.off { cursor: default; opacity: 0.6; }
.checks input { margin: 0 4px 0 0; vertical-align: -2px; accent-color: var(--color-primary); }
.checks small { color: var(--color-text-dim); }
.buttons { display: flex; align-items: center; gap: 10px; }
.send:not(:disabled), .go:not(:disabled) { color: var(--color-on-primary); background: var(--color-primary); border-color: var(--color-primary); }
.own { padding: 14px 16px; background: color-mix(in srgb, var(--color-warning) 10%, transparent); border: 1px solid color-mix(in srgb, var(--color-warning) 45%, transparent); border-radius: var(--radius-control); font-size: 0.875rem; }
.own__head { display: flex; align-items: center; gap: 9px; margin-bottom: 6px; }
.own__head strong { color: var(--color-lifted); }
.own__icon { color: var(--color-warning); }
.helpers { margin: 0 0 10px; padding: 0; list-style: none; }
.helpers li { display: flex; align-items: center; gap: 6px; color: var(--color-lifted); }
.list { margin: 0; padding: 0; list-style: none; }
.list li { display: flex; align-items: center; gap: 14px; padding: 10px 0; border-top: 1px solid var(--color-edge-faint); }
.list__icon { flex: none; width: 20px; color: var(--color-gray-light); }
li.on .list__icon { color: var(--color-primary-tint); }
.list__what { flex: 1; min-width: 0; display: grid; gap: 1px; font-size: 0.875rem; }
.list__title strong { color: var(--color-lifted); }
.list__note { overflow-wrap: anywhere; }
.reward { margin-left: 10px; font-weight: 600; color: var(--color-gold); }
</style>
