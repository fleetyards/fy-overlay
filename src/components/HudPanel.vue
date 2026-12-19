<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import SettingRow from "./SettingRow.vue";
import type { AppSettings } from "../lib/settings";

defineProps<{ settings: AppSettings }>();
const emit = defineEmits<{ saved: [settings: AppSettings] }>();
const set = async (cmd: string, on: boolean) => emit("saved", await invoke<AppSettings>(cmd, { on }));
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
      :hint="settings.hudLocked ? 'Opens the HUD so you can drag it, also without the game' : 'Drag the HUD to its place, then choose Done'"
      :disabled="!settings.hud"
    >
      <button class="btn btn--xs" :class="{ active: !settings.hudLocked }" :disabled="!settings.hud" @click="set('app_move_hud', settings.hudLocked)">
        {{ settings.hudLocked ? "Move" : "Done" }}
      </button>
    </SettingRow>
  </section>
</template>
