<script setup lang="ts">
// What a ship carries, as a list and as crates in its holds. Where there is room, both at once.
import { computed, toRef } from "vue";
import CargoLoad from "./CargoLoad.vue";
import LoadingLine from "./LoadingLine.vue";
import ShipCargoGrid from "./ShipCargoGrid.vue";
import ShipInventory from "./ShipInventory.vue";
import { useCargo } from "../lib/cargo";
import type { HangarShip } from "../lib/hangar";

const props = defineProps<{ ship: HangarShip; view: "inventory" | "grid"; wide: boolean }>();

const state = useCargo(toRef(() => props.ship.id));
const room = computed(() => props.ship.cargo + props.ship.storage);
const used = computed(() => state.cargo.value?.inventory.totalVolumeScu ?? 0);
const scu = (n: number) => n.toLocaleString("en", { maximumFractionDigits: 2 });
const notes = computed(() => {
  const missed = state.cargo.value?.inventory.unmeasuredCount;
  const { cargo, storage } = props.ship;
  return [cargo ? `Cargo grid ${scu(cargo)} SCU` : null, storage ? `storage ${scu(storage)} SCU` : null, used.value > room.value ? "more than fits" : null, missed ? `${missed} of unknown size not counted` : null].filter(Boolean).join(" · ");
});
</script>

<template>
  <section class="cargo" :class="{ 'cargo--wide': wide }" aria-label="Cargo">
    <LoadingLine :on="state.busy.value || (!state.cargo.value && !state.problem.value)" />
    <div v-if="wide" class="cargo__rail">
      <slot />
      <CargoLoad v-if="room" :stock="state.cargo.value?.stock ?? []" :used="used" :room="room">{{ notes }}</CargoLoad>
    </div>
    <ShipCargoGrid v-if="ship.cargo > 0 && (wide || view === 'grid')" :ship="ship" :state="state" :wide="wide" />
    <ShipInventory v-if="wide || view === 'inventory'" :state="state">
      <CargoLoad v-if="room && !wide" :stock="state.cargo.value?.stock ?? []" :used="used" :room="room">{{ notes }}</CargoLoad>
    </ShipInventory>
  </section>
</template>

<style scoped>
.cargo { position: relative; display: flex; flex: 1; gap: 24px; min-height: 0; padding: 18px 24px; }
.cargo > * { flex: 1; min-width: 0; min-height: 0; }
.cargo > .cargo__rail { display: flex; flex: none; flex-direction: column; gap: 14px; width: 380px; overflow-y: auto; }
@media (max-width: 900px) { .cargo { flex: none; padding: 14px 16px 20px; } }
</style>
