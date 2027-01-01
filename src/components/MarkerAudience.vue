<script setup lang="ts">
// Who sees a marker of the player's. Applies at once.
import { computed, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faCheck } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { sharedWith, type Audience, type Marker, type MarkerStatus } from "../lib/markers";
import type { SquadStatus } from "../lib/squad";

const props = defineProps<{ marker: Marker; status: MarkerStatus | null; share: (id: string, to: Audience) => Promise<unknown> }>();

const busy = ref(false);
const inSquad = ref(false);
onMounted(async () => (inSquad.value = !!(await invoke<SquadStatus>("squad_status")).squad));

const fleets = computed(() => props.status?.fleets ?? []);
const friends = computed(() => props.status?.friendCount ?? 0);
const canShare = computed(() => ["synced", "error"].includes(props.status?.sync ?? ""));

async function toggle(who: Partial<Audience>) {
  const m = props.marker;
  busy.value = true;
  await props.share(m.id, { squad: m.squad, friends: m.friends, fleetIds: m.fleets.map((f) => f.id), ...who });
  busy.value = false;
}
const inFleet = (id: string) => props.marker.fleets.some((f) => f.id === id);
const toggleFleet = (id: string) => {
  const ids = props.marker.fleets.map((f) => f.id);
  return toggle({ fleetIds: inFleet(id) ? ids.filter((x) => x !== id) : [...ids, id] });
};
</script>

<template>
  <fieldset class="audience" :disabled="busy || (!canShare && !sharedWith(marker))">
    <legend>Who sees it</legend>
    <button type="button" class="btn btn--xs" :class="{ active: marker.squad }" :aria-pressed="marker.squad" :disabled="!inSquad && !marker.squad" :title="inSquad ? undefined : 'You are in no squad'" @click="toggle({ squad: !marker.squad })"><FaIcon v-if="marker.squad" :icon="faCheck" /> My squad</button>
    <button type="button" class="btn btn--xs" :class="{ active: marker.friends }" :aria-pressed="marker.friends" :disabled="!friends && !marker.friends" :title="friends ? undefined : 'You have no friends on Fleetyards yet'" @click="toggle({ friends: !marker.friends })"><FaIcon v-if="marker.friends" :icon="faCheck" /> My friends<template v-if="friends"> ({{ friends }})</template></button>
    <button v-for="f in fleets" :key="f.id" type="button" class="btn btn--xs fleet" :class="{ active: inFleet(f.id) }" :aria-pressed="inFleet(f.id)" :title="f.name" @click="toggleFleet(f.id)"><FaIcon v-if="inFleet(f.id)" :icon="faCheck" /> <span>{{ f.name }}</span></button>
    <p class="sub">{{ canShare ? "They see its exact position, name and note, and your later changes." : "Sharing needs the markers synced with your Fleetyards account." }}</p>
  </fieldset>
</template>

<style scoped>
.audience { display: flex; flex-wrap: wrap; gap: 8px; min-width: 0; margin: 0; padding: 0; border: 0; }
.audience legend { margin-bottom: 6px; padding: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
.audience p { flex-basis: 100%; margin: 0; }
.fleet { max-width: 100%; }
.fleet span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
