<script setup lang="ts">
// The key for the quick search, handled by a keyboard hook in Rust
// (src-tauri/src/hotkey.rs). Click, press the new key; Esc cancels.
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import SettingRow from "./SettingRow.vue";
import type { Hotkey } from "../lib/settings";

const hotkey = ref<Hotkey | null>(null);
const capturing = ref(false);
const error = ref<string | null>(null);
const hasModifier = computed(() => !!hotkey.value && (hotkey.value.ctrl || hotkey.value.shift || hotkey.value.alt));
const MODIFIER_CODES = /^(Control|Shift|Alt|Meta)(Left|Right)$/;

function keyLabel(e: KeyboardEvent): string {
  const key = e.code
    .replace(/^Key/, "")
    .replace(/^Digit/, "")
    .replace(/^Numpad/, "Num ")
    .replace(/^Arrow/, "")
    .replace(/([a-z])([A-Z])/g, "$1 $2");
  return [e.ctrlKey && "Ctrl", e.shiftKey && "Shift", e.altKey && "Alt", key].filter(Boolean).join(" + ");
}

function capture(on: boolean) {
  if (capturing.value === on) return;
  capturing.value = on;
  error.value = null;
  invoke("capture_hotkey", { active: on });
}
const stop = () => capture(false);

async function onKey(e: KeyboardEvent) {
  if (!capturing.value) return;
  e.preventDefault();
  e.stopPropagation();
  if (MODIFIER_CODES.test(e.code)) return;
  if (e.code === "Escape") return stop();
  const next = { vk: e.keyCode, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey, label: keyLabel(e) };
  stop();
  try {
    hotkey.value = await invoke<Hotkey>("set_hotkey", { hotkey: next });
  } catch (err) {
    error.value = String(err);
  }
}

onMounted(async () => {
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("blur", stop);
  hotkey.value = await invoke<Hotkey>("get_hotkey");
});
onUnmounted(() => {
  window.removeEventListener("keydown", onKey, true);
  window.removeEventListener("blur", stop);
  stop();
});
</script>

<template>
  <SettingRow title="Key" hint="Opens and closes the quick search, also in game">
    <button class="btn btn--xs key" :class="{ active: capturing }" @click="capture(!capturing)">
      {{ capturing ? "Press a key, Esc cancels" : hotkey?.label }}
    </button>
  </SettingRow>
  <p v-if="error" class="warn" role="alert">{{ error }}</p>
  <p v-else-if="hasModifier" class="warn">Star Citizen uses Ctrl, Shift and Alt itself: holding one triggers its game action first.</p>
</template>

<style scoped>
.key { min-width: 120px; }
</style>
