<script setup lang="ts">
// The squad list's window (src-tauri/src/vitals.rs), beside the vitals HUD but
// with a place and size of its own. The size says how many of
// the members' tiles fit beside and below each other.
import { computed, onMounted, onUnmounted, ref, shallowRef, useTemplateRef, watchPostEffect } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import HudFrame from "./components/HudFrame.vue";
import HudSquad, { fitting } from "./components/HudSquad.vue";
import { useHudWindow } from "./lib/hudWindow";
import { memberView, type SquadMember, type SquadStatus } from "./lib/squad";
import "./hud.css";

/** The frame's and the plate's own borders and padding. */
const AROUND = { width: 34, height: 37 };

const frame = useTemplateRef<{ root: HTMLElement | null; bar: HTMLElement | null }>("frame");
const hud = useHudWindow(computed(() => frame.value?.root), true);
const { locked, now, size } = hud;

const squad = shallowRef<SquadStatus | null>(null);
let unlisten: UnlistenFn | null = null;

// Shown while the list is moved without a squad, so its size can be seen.
const EXAMPLE = [
  { name: "Juno", ship: "DRAK_Cutlass_Black", health: 76, hull: 0.9, shields: 0.38, place: "Area18" },
  { name: "mk_tracer", ship: "ANVL_Carrack", health: 100, hull: 0.52, shields: 0.8, place: "Baijini Point" },
  { name: "Halvorsen", ship: "ANVL_Carrack", health: 92, hull: 0.52, shields: 0.8, place: "Baijini Point" },
  { name: "Okonkwo", ship: null, health: 100, hull: null, shields: null, place: "Lorville" },
];
const example = (at: string): SquadMember[] =>
  EXAMPLE.map((m) => ({
    id: m.name,
    username: m.name,
    at,
    lastShip: m.ship,
    status: {
      condition: "ok",
      since: null,
      health: { current: m.health, max: 100 },
      oxygen: { current: 100, max: 100 },
      heartRate: 80,
      ship: m.ship ? { className: m.ship, hull: m.hull, shields: m.shields, underFire: false } : null,
      location: { id: m.place, displayName: m.place },
      quantumTravel: null,
    },
  }));

const others = computed(() => {
  const s = squad.value;
  const mates = (s?.squad?.members ?? []).filter((m) => m.id !== s?.me && m.status);
  const shown = mates.length || locked.value ? mates : example(new Date(now.value).toISOString());
  return shown.map((m) => memberView(m, now.value, s?.shard));
});

// Unlocked, the bar with the buttons takes some of the room.
const bar = ref(0);
watchPostEffect(() => {
  void [locked.value, size.value];
  bar.value = frame.value?.bar?.offsetHeight ?? 0;
});
const width = computed(() => size.value.width - AROUND.width);
const members = computed(() => fitting(others.value, width.value, size.value.height - AROUND.height - bar.value));

const trouble = computed(() => {
  const down = others.value.filter((m) => m.needsHelp);
  return !down.length ? "" : down.some((m) => m.state.tone === "danger") ? "bad" : "warn";
});

onMounted(async () => {
  unlisten = await listen<SquadStatus>("squad-status", (e) => (squad.value = e.payload));
  squad.value = await invoke<SquadStatus>("squad_status");
});
onUnmounted(() => unlisten?.());
</script>

<template>
  <HudFrame
    ref="frame"
    :hud="hud"
    title="Squad"
    hint="Drag it, or pull a corner: a bigger list has room for more members. Keys: arrows, Ctrl and arrows to size, + and − for the text, Tab for the vitals, Enter when done"
    :level="trouble"
    :empty="!others.length"
    roomy
  >
    <HudSquad :members="members" :total="others.length" :width="width" />
  </HudFrame>
</template>
