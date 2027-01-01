<script setup lang="ts">
// The dashboard's panel with the player's markers: a form for a new one, and the
// list, where they can be renamed and guided to.
import { ref } from "vue";
import FaIcon from "./FaIcon.vue";
import MarkerForm from "./MarkerForm.vue";
import { kindOf, useMarkers, type Marker } from "../lib/markers";

defineProps<{ form: boolean; list: boolean }>();

const { status, markers, error, rename, guide } = useMarkers();

// What is being typed: the list is drawn again now and then, which would put the
// saved name back.
const draft = ref<{ id: string; name: string } | null>(null);

async function save(m: Marker) {
  const name = draft.value?.id === m.id ? draft.value.name : m.name;
  if (name.trim() && name.trim() !== m.name) await rename(m.id, name);
  if (draft.value?.id === m.id) draft.value = null;
}
</script>

<template>
  <div class="marks">
    <MarkerForm v-if="form" :status="status" />
    <p v-if="error || status?.problem" class="warn" role="alert">{{ error ?? status?.problem }}</p>
    <template v-if="list">
      <ul v-if="markers.length">
        <li v-for="m in markers" :key="m.id">
          <FaIcon :icon="kindOf(m.kind).icon" class="marks__icon" :title="kindOf(m.kind).title" />
          <input
            class="text quiet"
            :value="draft?.id === m.id ? draft.name : m.name"
            :aria-label="`Name of ${m.name}`"
            :title="m.note || undefined"
            maxlength="60"
            autocomplete="off"
            @input="draft = { id: m.id, name: ($event.target as HTMLInputElement).value }"
            @blur="save(m)"
            @keydown.enter="($event.target as HTMLInputElement).blur()"
            @keydown.esc="draft = null"
          />
          <button class="btn btn--xs" :class="{ active: status?.guiding === m.id }" @click="guide(status?.guiding === m.id ? null : m.id)">{{ status?.guiding === m.id ? "Stop" : "Guide me" }}</button>
        </li>
      </ul>
      <p v-else class="sub">No markers yet.</p>
    </template>
  </div>
</template>

<style scoped>
.marks { display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; }
.marks p { margin: 0; }
ul { margin: 0; padding: 0; list-style: none; }
li { display: flex; align-items: center; gap: 8px; padding: 4px 0; border-top: 1px solid var(--color-edge-faint); }
.marks__icon { flex: none; width: 16px; color: var(--color-gray-light); }
.text { flex: 1; width: 0; min-width: 0; font-weight: 600; text-overflow: ellipsis; }
.quiet:not(:hover, :focus) { background: transparent; border-color: transparent; }
</style>
