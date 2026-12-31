<script setup lang="ts">
// One slot of a ship with what is in it, and the slots that part brings.
import { computed } from "vue";
import { faLock } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { figuresOf } from "../lib/figures";
import { locked, partNote, slotSize, slotTitle, type Place } from "../lib/fitting";

const props = defineProps<{ place: Place; open: string | null; isChanged: (p: Place) => boolean }>();
const emit = defineEmits<{ pick: [path: string] }>();

const figure = computed(() => figuresOf(props.place.part)[0]);
const note = computed(() => {
  const { slot, part, crafted } = props.place;
  const [size, about] = [slotSize(slot), part ? partNote(part) : ""];
  // The part tells its own size, so the slot's only counts where it is another.
  return [slotTitle(slot.name), about.split(" · ").includes(size) ? null : part && size ? `takes ${size}` : size, about, crafted ? "Crafted" : null].filter(Boolean).join(" · ");
});
</script>

<template>
  <div>
    <button class="slot" :class="{ on: open === place.path, changed: isChanged(place) }" :disabled="locked(place)" :aria-expanded="locked(place) ? undefined : open === place.path" :title="locked(place) ? 'Nothing else fits here' : undefined" @click="emit('pick', place.path)">
      <span class="slot__text">
        <b>{{ place.part?.name ?? "Empty" }}</b>
        <span class="sub">{{ note }}</span>
      </span>
      <span v-if="figure" class="slot__figure">{{ figure.text }} <span class="sub">{{ figure.label }}</span></span>
      <FaIcon v-if="locked(place)" :icon="faLock" class="slot__lock" />
    </button>
    <div v-if="place.below.length" class="below">
      <LoadoutSlot v-for="p in place.below" :key="p.path" :place="p" :open="open" :is-changed="isChanged" @pick="emit('pick', $event)" />
    </div>
  </div>
</template>

<style scoped>
.slot { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 46px; margin-bottom: 4px; padding: 5px 10px; font: inherit; text-align: left; color: inherit; background: var(--color-well); border: 1px solid var(--color-edge-faint); border-radius: 6px; cursor: pointer; }
.slot:disabled { background: none; cursor: default; }
.slot:hover:not(:disabled) { background: var(--color-control-hover); }
.slot.changed { border-left: 3px solid var(--color-primary-tint); }
.slot.on { border-color: var(--color-primary); }
.slot:focus-visible { outline: 2px solid var(--color-primary); outline-offset: 1px; }
.slot__text { display: grid; flex: 1; min-width: 0; }
.slot__text > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.slot b { font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }
.slot__figure { flex: none; font-size: 0.875rem; font-variant-numeric: tabular-nums; }
.slot__lock { flex: none; width: 11px; color: var(--color-text-dim); }
.below { margin-left: 16px; }
</style>
