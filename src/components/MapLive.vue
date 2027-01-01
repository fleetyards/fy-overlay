<script setup lang="ts">
// Who and what is on the map right now: beacons, the squad and the markers.
import { computed, ref } from "vue";
import { faLocationDot, faShareNodes } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import MarkerAudience from "./MarkerAudience.vue";
import { kindOf as beaconKind, placeName, type Beacon } from "../lib/beacons";
import { FEW, kindOf, sharedWith, type Audience, type Marker, type MarkerStatus } from "../lib/markers";

export interface Mate { id: string; name: string; text: string; /** It can be shown, here or in another system. */ there: boolean }
export type Shown<T> = T & { there: boolean };

const props = defineProps<{
  beacons: Shown<Beacon>[];
  mates: Mate[];
  markers: (Marker & { from: string | null })[];
  status: MarkerStatus | null;
  error: string | null;
  beaconError: string | null;
  busy: boolean;
  share: (id: string, to: Audience) => Promise<unknown>;
}>();
const emit = defineEmits<{ beacon: [id: string]; help: [id: string]; mate: [id: string]; marker: [id: string]; guide: [id: string | null] }>();
/** The marker whose audience is being chosen. */
const sharing = defineModel<string | null>("sharing", { required: true });

const everything = ref(false);
/** The player's own, and a few of the others. */
const listed = computed(() => (everything.value ? props.markers : props.markers.filter((m, i, all) => !m.from || m.id === sharing.value || all.slice(0, i).filter((x) => x.from).length < FEW)));
const open = (b: Beacon) => !b.helping && !b.declined && b.helperCount < b.helpersWanted;
</script>

<template>
  <div class="live">
    <section v-if="beacons.length" class="card">
      <h2>Beacons</h2>
      <TransitionGroup name="list" appear>
        <div v-for="b in beacons" :key="b.id" class="row">
          <button class="line" :disabled="!b.there" @click="emit('beacon', b.id)">
            <span><FaIcon :icon="beaconKind(b.kind).icon" class="orange" /> {{ b.user.username }} {{ beaconKind(b.kind).needs }}</span><small>{{ placeName(b.place) ?? "Place not shared" }}</small>
          </button>
          <small v-if="b.helping">Going</small>
          <button v-else-if="open(b)" class="btn btn--xs" :disabled="busy" title="I'm on my way" :aria-label="`On my way to ${b.user.username}`" @click="emit('help', b.id)">Go</button>
        </div>
      </TransitionGroup>
      <p v-if="beaconError" class="warn" role="alert">{{ beaconError }}</p>
    </section>

    <section v-if="mates.length" class="card">
      <h2>Squad</h2>
      <TransitionGroup name="list" appear>
        <button v-for="m in mates" :key="m.id" class="line" :disabled="!m.there" @click="emit('mate', m.id)">
          <span>{{ m.name }}</span><small>{{ m.text }}</small>
        </button>
      </TransitionGroup>
    </section>

    <section v-if="markers.length" class="card">
      <h2>Markers</h2>
      <TransitionGroup name="list" appear>
        <div v-for="m in listed" :key="m.id" class="row">
          <button class="line" @click="emit('marker', m.id)">
            <span><FaIcon :icon="kindOf(m.kind).icon" :class="m.from ? 'blue' : 'gold'" /> {{ m.name }}</span><small v-if="m.from || (m.near && m.near !== m.name)">{{ [m.from && `from ${m.from}`, m.near !== m.name && m.near].filter(Boolean).join(" · ") }}</small>
          </button>
          <button v-if="!m.from && !m.helper" class="btn btn--xs" :class="{ active: sharedWith(m) }" :aria-expanded="sharing === m.id" :title="sharedWith(m) ? `Shared with ${sharedWith(m)}` : 'Share with your squad, friends or fleets'" :aria-label="`Choose who sees ${m.name}`" @click="sharing = sharing === m.id ? null : m.id">
            <FaIcon :icon="faShareNodes" />
          </button>
          <button class="btn btn--xs" :class="{ active: status?.guiding === m.id }" :aria-pressed="status?.guiding === m.id" :title="status?.guiding === m.id ? 'Stop guiding' : 'Guide me there in the HUD'" :aria-label="`Guide me to ${m.name}`" @click="emit('guide', status?.guiding === m.id ? null : m.id)">
            <FaIcon :icon="faLocationDot" />
          </button>
          <MarkerAudience v-if="sharing === m.id" class="audience arrive" :marker="m" :status="status" :share="share" />
        </div>
      </TransitionGroup>
      <button v-if="listed.length < markers.length || everything" class="btn btn--xs" :aria-expanded="everything" @click="everything = !everything">{{ everything ? "Show fewer" : `Show all ${markers.length}` }}</button>
      <p v-if="error" class="warn" role="alert">{{ error }}</p>
    </section>
  </div>
</template>

<style scoped>
.live { display: flex; flex-direction: column; gap: 10px; overflow-y: auto; }
.card { flex: none; padding: 10px 12px; background: rgb(18 20 23 / 0.78); border: 1px solid var(--color-edge-soft); border-radius: var(--radius-surface-slim); backdrop-filter: blur(12px); }
.card h2 { margin: 0 0 4px; font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }
.card p { margin: 6px 0 0; font-size: 0.8125rem; color: var(--color-text-dim); }
.card p.warn { color: var(--color-warning-text); }
.row { padding: 0; border: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
.line { display: grid; flex: 1; width: calc(100% + 14px); min-width: 0; margin: 0 -7px; padding: 4px 7px; font: inherit; font-size: 0.8125rem; line-height: 1.35; text-align: left; color: var(--color-lifted); background: none; border: 0; border-radius: 6px; cursor: pointer; }
.row > .line { margin-right: 0; }
.line:hover:not(:disabled) { background: rgb(122 130 136 / 0.16); }
.line:disabled { cursor: default; }
.line > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
small { font-size: 0.75rem; color: var(--color-text-dim); }
.audience { flex-basis: 100%; margin: 6px 0 8px; }
.gold { color: var(--color-gold); }
.blue { color: #92bce0; }
.orange { color: var(--color-warning); }
</style>
