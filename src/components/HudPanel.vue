<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { faMinus, faPlus } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import HotkeyRow from "./HotkeyRow.vue";
import SettingRow from "./SettingRow.vue";
import type { HudSize } from "../lib/hudWindow";
import type { AppSettings } from "../lib/settings";

const props = defineProps<{ settings: AppSettings }>();
const emit = defineEmits<{ saved: [settings: AppSettings] }>();
const set = async (cmd: string, on: boolean) => emit("saved", await invoke<AppSettings>(cmd, { on }));
const resize = async (squad: boolean, wanted: number) => {
  const { scale } = await invoke<HudSize>("vitals_set_scale", { squad, scale: wanted });
  emit("saved", { ...props.settings, [squad ? "hudSquadScale" : "hudScale"]: scale });
};
</script>

<template>
  <section>
    <p class="intro">
      Your health and oxygen, your ship's hull and shields, and your squad, on top of the game. Plain white means all is well; amber and red don't.
      Warnings, beacons and your fleet events pop up at the top centre of the screen, or where you move them.
      It needs no Fleetyards account, and clicks go through it.
    </p>
    <SettingRow title="Show the HUD" hint="While Star Citizen is running" :on="settings.hud" @change="set('app_set_hud', $event)" />
    <SettingRow
      title="Position"
      :hint="settings.hudLocked ? 'Opens the vitals, the squad list and an example notification so you can drag each, also without the game' : 'Drag each to its place, pull a corner of the vitals or the squad list to size it, then choose Done'"
      :disabled="!settings.hud"
    >
      <button class="btn btn--xs" :class="{ active: !settings.hudLocked }" :disabled="!settings.hud" @click="set('app_move_hud', settings.hudLocked)">
        {{ settings.hudLocked ? "Move" : "Done" }}
      </button>
    </SettingRow>
    <SettingRow title="Quantum travel" hint="Destination and time left, only during a jump" :on="settings.hudQuantum" :disabled="!settings.hud" @change="set('app_set_hud_quantum', $event)" />
    <SettingRow title="Where I am" hint="The place's name. Anyone who sees your screen can read it, for example on a stream." :on="settings.hudPlace" :disabled="!settings.hud" @change="set('app_set_hud_place', $event)" />
    <SettingRow title="Vitals size" hint="Also by pulling a corner, or with + and −, while you move it">
      <span class="size">
        <button class="btn btn--xs" title="Smaller" :disabled="settings.hudScale <= 0.6" @click="resize(false, settings.hudScale - 0.05)"><FaIcon :icon="faMinus" /></button>
        <button class="btn btn--xs size__pct" title="Own size" @click="resize(false, 1)">{{ Math.round(settings.hudScale * 100) }} %</button>
        <button class="btn btn--xs" title="Bigger" :disabled="settings.hudScale >= 2" @click="resize(false, settings.hudScale + 0.05)"><FaIcon :icon="faPlus" /></button>
      </span>
    </SettingRow>
    <SettingRow title="Squad list" hint="In a window of its own, once someone else in your squad shares their status" :on="settings.hudSquad" :disabled="!settings.hud" @change="set('app_set_hud_squad', $event)" />
    <SettingRow title="Squad text size" hint="Pull a corner of the list while you move it to make room for more members" :disabled="!settings.hudSquad">
      <span class="size">
        <button class="btn btn--xs" title="Smaller" :disabled="!settings.hudSquad || settings.hudSquadScale <= 0.6" @click="resize(true, settings.hudSquadScale - 0.05)"><FaIcon :icon="faMinus" /></button>
        <button class="btn btn--xs size__pct" title="Own size" :disabled="!settings.hudSquad" @click="resize(true, 1)">{{ Math.round(settings.hudSquadScale * 100) }} %</button>
        <button class="btn btn--xs" title="Bigger" :disabled="!settings.hudSquad || settings.hudSquadScale >= 2" @click="resize(true, settings.hudSquadScale + 0.05)"><FaIcon :icon="faPlus" /></button>
      </span>
    </SettingRow>
    <HotkeyRow
      action="hud"
      title="Move key"
      hint="In game: unlocks the HUD to move it with the arrow keys and size it with + and −; Tab switches to the squad list and the notifications. Press it again, or Enter, when done."
    />
  </section>
</template>

<style scoped>
.size { display: flex; gap: 4px; }
.size__pct { min-width: 64px; font-variant-numeric: tabular-nums; }
</style>
