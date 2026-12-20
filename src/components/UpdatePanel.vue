<script setup lang="ts">
import { computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faArrowsRotate, faDownload } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import SettingRow from "./SettingRow.vue";
import { openUrl } from "../lib/open";
import { LINUX, type AppSettings } from "../lib/settings";
import type { UpdateStatus } from "../lib/update";

const props = defineProps<{ settings: AppSettings; update: UpdateStatus }>();
const RELEASES = "https://github.com/fleetyards/fy-overlay/releases";
const busy = computed(() => ["checking", "downloading", "installing"].includes(props.update.state));

const title = computed(() => {
  const { state, version, checked } = props.update;
  if (state === "ready") return `Version ${version} is ready`;
  if (state === "installing") return `Updating to ${version}…`;
  if (state === "downloading") return `Downloading version ${version}…`;
  if (state === "checking") return "Looking for updates…";
  if (state === "off") return "This build doesn't update itself";
  return checked ? "You have the latest version" : "Not looked for updates yet";
});
const hint = computed(() => {
  const { state, checked } = props.update;
  if (state === "ready") return "It installs by itself once Star Citizen and this window are closed. Updating now restarts the overlay.";
  if (state === "off") return LINUX ? "Only the AppImage does. Installed from the Fleetyards repository, the package updates with your system; the README shows how to add it." : "Only an installed overlay does.";
  return checked ? `Last looked ${new Date(checked).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })}` : "";
});
</script>

<template>
  <section>
    <div class="update" :class="{ 'update--ready': update.state === 'ready' }">
      <div class="update__text" role="status">
        <div class="update__title">{{ title }}</div>
        <div class="sub">{{ hint }}</div>
      </div>
      <button v-if="update.state === 'ready'" class="btn" @click="invoke('update_install')"><FaIcon :icon="faDownload" /> Update now</button>
      <button v-else-if="update.state !== 'off'" class="btn" :disabled="busy" @click="invoke('update_check')"><FaIcon :icon="faArrowsRotate" /> Check now</button>
    </div>
    <p v-if="update.error" class="warn" role="alert">That didn't work: {{ update.error }}</p>

    <SettingRow
      title="What's new"
      :hint="update.version ? `You have ${settings.version}; this is about ${update.version}` : `You have ${settings.version}`"
    >
      <button class="btn btn--xs" @click="openUrl(`${RELEASES}/tag/v${update.version ?? settings.version}`)">Release notes</button>
      <button class="btn btn--xs btn--bare" @click="openUrl(RELEASES)">All releases</button>
    </SettingRow>
    <p v-if="update.state !== 'off'" class="sub note">
      The overlay looks for a new version when it starts and every six hours, and tells you with a notification when one is ready. While you
      play, {{ LINUX ? "your desktop" : "Windows" }} may keep it in the notification center.
    </p>
  </section>
</template>

<style scoped>
.update {
  display: flex;
  align-items: center;
  gap: 20px;
  padding: 18px 20px;
  background: var(--color-field);
  border: 1px solid var(--color-edge-soft);
  border-radius: 10px;
}
.update--ready { border-color: var(--color-primary); background: color-mix(in srgb, var(--color-primary) 14%, transparent); }
.update__text { flex: 1; }
.update__title { font-size: 1.125rem; color: var(--color-lifted); }
.note { margin-top: 14px; max-width: 70ch; }
</style>
