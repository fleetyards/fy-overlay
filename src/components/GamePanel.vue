<script setup lang="ts">
// The connection to Star Citizen's telemetry, which everything live needs.
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faCircleCheck, faCircleExclamation } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import SettingRow from "./SettingRow.vue";
import type { AppSettings } from "../lib/settings";
import { useSync } from "../lib/sync";

defineProps<{ settings: AppSettings | null }>();
const emit = defineEmits<{ saved: [settings: AppSettings] }>();

const { status, game } = useSync();

const passphrase = ref("");
const error = ref<string | null>(null);
const SOURCES: Record<string, string> = {
  env: "set by FY_OVERLAY_TELEMETRY_PASSPHRASE",
  pasted: "pasted here",
  "user.cfg": "read from user.cfg",
  profile: "read from the game's profile",
};
const source = computed(() => {
  const s = status.value?.telemetry.passphraseSource;
  return s ? SOURCES[s] : null;
});
async function save(value: string | null) {
  error.value = null;
  try {
    await invoke("telemetry_set_passphrase", { passphrase: value });
    passphrase.value = "";
  } catch (e) {
    error.value = String(e);
  }
}
const settingError = ref<string | null>(null);
async function openWithGame(on: boolean) {
  settingError.value = null;
  try {
    emit("saved", await invoke<AppSettings>("app_set_dashboard_with_game", { on }));
  } catch (e) {
    settingError.value = String(e);
  }
}
</script>

<template>
  <section v-if="status">
    <p class="banner" :class="{ 'banner--ok': game.ok, 'banner--warn': game.problem }">
      <FaIcon :icon="game.ok ? faCircleCheck : faCircleExclamation" /> {{ game.text }}
    </p>

    <h2>Set it up once</h2>
    <ol class="steps">
      <li>
        Open the console in Star Citizen and enter
        <code>server.game.telemetry.enabled 1</code>
      </li>
      <li>
        The overlay finds the passphrase by itself<template v-if="source"> (currently {{ source }})</template>. If it can't, copy it
        from Options → Game Telemetry and paste it here:
        <form class="pass" @submit.prevent="save(passphrase)">
          <input v-model="passphrase" class="text" type="password" autocomplete="off" spellcheck="false" aria-label="Telemetry passphrase" placeholder="Paste the passphrase" />
          <button class="btn btn--xs" type="submit" :disabled="!passphrase.trim()">Save</button>
          <button v-if="status.telemetry.passphraseSource === 'pasted'" class="btn btn--xs" type="button" @click="save(null)">Forget</button>
        </form>
        <p v-if="error" class="warn" role="alert">{{ error }}</p>
      </li>
    </ol>

    <h2>On a second screen</h2>
    <SettingRow title="Dashboard" hint="Your flight, ship, location and vitals, live">
      <button class="btn btn--xs" @click="invoke('dashboard_open')">Open</button>
    </SettingRow>
    <SettingRow v-if="settings" title="Open the dashboard with the game" hint="On the screen it filled last. The game keeps the focus." :on="settings.dashboardWithGame" @change="openWithGame" />
    <p v-if="settingError" class="warn" role="alert">{{ settingError }}</p>
    <SettingRow title="Map" hint="Where you, your squad and your markers are">
      <button class="btn btn--xs" @click="invoke('map_open')">Open</button>
    </SettingRow>

    <h2>For the curious</h2>
    <SettingRow title="Telemetry inspector" hint="Everything the game sends, live. Recordings you make there stay on this computer.">
      <button class="btn btn--xs" @click="invoke('telemetry_open_dashboard')">Open</button>
    </SettingRow>
  </section>
</template>

<style scoped>
.steps { margin: 0; padding-left: 20px; display: grid; gap: 14px; font-size: 0.9375rem; }
.steps code { display: block; width: fit-content; margin-top: 6px; padding: 5px 10px; background: var(--color-field); border: 1px solid var(--color-edge-soft); border-radius: 6px; }
.pass { display: flex; gap: 8px; margin-top: 8px; }
</style>
