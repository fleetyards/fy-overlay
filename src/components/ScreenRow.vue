<script setup lang="ts">
// Moves the window to another screen. Only there if there is one.
import { onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { UnlistenFn } from "@tauri-apps/api/event";
import SettingRow from "./SettingRow.vue";
import { loadScreens, screenName, type Screen } from "../lib/screens";

const screens = ref<Screen[]>([]);
const error = ref<string | null>(null);
const look = async () => (screens.value = await loadScreens());

async function move(screen: Screen) {
  error.value = null;
  try {
    await invoke("app_to_screen", { screen: screen.id });
  } catch (e) {
    error.value = String(e);
  }
  await look();
}

// The player can drag it over too, or plug one in meanwhile.
let moved = 0;
let gone = false;
const unlisten: UnlistenFn[] = [];
const later = () => {
  window.clearTimeout(moved);
  moved = window.setTimeout(look, 300);
};
onMounted(async () => {
  void look();
  for (const on of [getCurrentWindow().onMoved(later), getCurrentWindow().onFocusChanged(later)]) {
    const stop = await on;
    if (gone) stop();
    else unlisten.push(stop);
  }
});
onUnmounted(() => {
  gone = true;
  window.clearTimeout(moved);
  unlisten.forEach((u) => u());
});
</script>

<template>
  <SettingRow v-if="screens.length > 1" title="Screen" hint="Where this window is. It opens there again, and fills the screen on a Xeneon Edge">
    <div class="screens">
      <button v-for="(s, i) in screens" :key="s.id" class="btn btn--xs" :class="{ active: s.here }" :aria-pressed="s.here" @click="move(s)">{{ screenName(s, i) }}</button>
    </div>
  </SettingRow>
  <p v-if="error" class="warn" role="alert">{{ error }}</p>
</template>

<style scoped>
.screens { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; }
</style>
