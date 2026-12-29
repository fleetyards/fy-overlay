<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { faMinus, faPlus } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import HotkeyRow from "./HotkeyRow.vue";
import SettingRow from "./SettingRow.vue";
import type { AppSettings } from "../lib/settings";

const props = defineProps<{ settings: AppSettings }>();
const emit = defineEmits<{ saved: [settings: AppSettings] }>();
const set = async (cmd: string, on: boolean) => emit("saved", await invoke<AppSettings>(cmd, { on }));
const resize = async (scale: number) => {
  const hudScale = await invoke<number>("vitals_set_scale", { scale });
  emit("saved", { ...props.settings, hudScale });
};
</script>

<template>
  <section>
    <p class="intro">
      Your health and oxygen, your ship's hull and shields, and your squad, on top of the game. Plain white means all is well; amber and red don't.
      It needs no Fleetyards account, and clicks go through it.
    </p>
    <SettingRow title="Show the HUD" hint="While Star Citizen is running" :on="settings.hud" @change="set('app_set_hud', $event)" />
    <SettingRow
      title="Position"
      :hint="settings.hudLocked ? 'Opens the HUD so you can drag and size it, also without the game' : 'Drag the HUD to its place and pull a corner to size it, then choose Done'"
      :disabled="!settings.hud"
    >
      <button class="btn btn--xs" :class="{ active: !settings.hudLocked }" :disabled="!settings.hud" @click="set('app_move_hud', settings.hudLocked)">
        {{ settings.hudLocked ? "Move" : "Done" }}
      </button>
    </SettingRow>
    <SettingRow title="Quantum travel" hint="Destination and time left, only during a jump" :on="settings.hudQuantum" :disabled="!settings.hud" @change="set('app_set_hud_quantum', $event)" />
    <SettingRow title="Where I am" hint="The place's name. Anyone who sees your screen can read it, for example on a stream." :on="settings.hudPlace" :disabled="!settings.hud" @change="set('app_set_hud_place', $event)" />
    <SettingRow title="Size" hint="Also by pulling a corner, or with + and −, while you move it">
      <span class="size">
        <button class="btn btn--xs" title="Smaller" :disabled="settings.hudScale <= 0.6" @click="resize(settings.hudScale - 0.05)"><FaIcon :icon="faMinus" /></button>
        <button class="btn btn--xs size__pct" title="Own size" @click="resize(1)">{{ Math.round(settings.hudScale * 100) }} %</button>
        <button class="btn btn--xs" title="Bigger" :disabled="settings.hudScale >= 2" @click="resize(settings.hudScale + 0.05)"><FaIcon :icon="faPlus" /></button>
      </span>
    </SettingRow>
    <HotkeyRow
      action="hud"
      title="Move key"
      hint="In game: unlocks the HUD to move it with the arrow keys and size it with + and −. Press it again, or Enter, when done."
    />
  </section>
</template>

<style scoped>
.size { display: flex; gap: 4px; }
.size__pct { min-width: 64px; font-variant-numeric: tabular-nums; }
</style>
