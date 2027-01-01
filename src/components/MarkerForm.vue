<script setup lang="ts">
// A new marker with a name, kind and note of the player's choice: at the
// coordinates they enter, or where they are, which the game only tells in answer
// to its chat command.
import { computed, ref, useId } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { KINDS, type Details, type MarkerStatus } from "../lib/markers";

const props = defineProps<{ status: MarkerStatus | null }>();

const empty = () => ({ name: "", note: "", kind: "spot", coordinates: "" });
const form = ref(empty());
const error = ref<string | null>(null);
const busy = ref(false);
const hint = useId();
const here = computed(() => !form.value.coordinates.trim());
const state = computed(() => props.status?.state);

async function submit() {
  const { coordinates, ...rest } = form.value;
  const details: Details = rest;
  error.value = null;
  busy.value = true;
  try {
    // What was typed stays when no position came.
    if (here.value ? await invoke<boolean>("markers_locate", { details }) : await invoke("markers_create", { details, coordinates })) form.value = empty();
  } catch (e) {
    // The status tells of a position that didn't come.
    if (!here.value) error.value = String(e);
  }
  busy.value = false;
}

</script>

<template>
  <form class="new" @submit.prevent="submit">
    <div class="new__fields">
      <label class="entry entry--wide"><span>Name</span><input v-model="form.name" class="text" maxlength="60" placeholder="Name of the place" autocomplete="off" /></label>
      <label class="entry">
        <span>Kind</span>
        <select v-model="form.kind" class="text">
          <option v-for="(k, id) in KINDS" :key="id" :value="id">{{ k.title }}</option>
        </select>
      </label>
      <label class="entry entry--wide"><span>Note</span><input v-model="form.note" class="text" maxlength="200" placeholder="None" autocomplete="off" /></label>
      <label class="entry entry--wide"><span>Coordinates</span><input v-model="form.coordinates" class="text" maxlength="380" placeholder="Where you are, or x:… y:… z:…" :aria-describedby="hint" spellcheck="false" autocomplete="off" /></label>
    </div>
    <div class="new__foot">
      <button v-if="state === 'waiting'" type="button" class="btn btn--xs active" @click="invoke('markers_stop_waiting')">Waiting for the game… Cancel</button>
      <button v-else class="btn btn--xs" type="submit" :disabled="busy || (here && state === 'typing')">{{ !here ? "Add marker" : state === "typing" ? "Asking the game…" : "Mark where I am" }}</button>
      <span :id="hint" class="sub">{{ here ? (status?.types ? "Switches to the game for a moment to ask it where you are." : "Then type /showlocation into the game's chat within 2 minutes.") : "As /showlocation just gave them: planets turn, so older ones on the ground are off." }}</span>
    </div>
    <p v-if="error" class="warn" role="alert">{{ error }}</p>
  </form>
</template>

<style scoped>
.new { container-type: inline-size; display: grid; gap: 10px; min-width: 0; }
.new p { margin: 0; }
.new__fields { display: flex; flex-wrap: wrap; gap: 10px; }
.entry { display: grid; flex: 1 1 130px; gap: 4px; min-width: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
.entry--wide { flex: 2 1 200px; }
.entry .text { width: 100%; min-width: 0; }
.entry option { color: var(--color-text); background: var(--color-gray-black); }
.new__foot { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 10px; }
.new__foot .sub { flex: 1 1 200px; }
</style>
