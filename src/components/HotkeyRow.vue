<script setup lang="ts">
// A hotkey, handled in Rust (src-tauri/src/hotkey.rs): the quick search's,
// the HUD's, the three for markers or the beacons'. Click, press the new key; Esc cancels. On Wayland the desktop has
// a shortcut of its own for each.
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import SettingRow from "./SettingRow.vue";
import { holdKeyboard } from "../lib/focus";
import { LINUX, type DesktopShortcut, type Hotkey, type HotkeyAction, type HotkeyChange } from "../lib/settings";

const props = withDefaults(defineProps<{ action?: HotkeyAction; title?: string; hint?: string }>(), {
  action: "search",
  title: "Key",
  hint: "Opens and closes the quick search, also in game",
});
const search = computed(() => props.action === "search");

const hotkey = ref<Hotkey | null>(null);
const capturing = ref(false);
const desktop = ref<DesktopShortcut | null>(null);
const unlisten: UnlistenFn[] = [];
const desktopHint = computed(() => {
  const d = desktop.value;
  if (d?.state === "on" && !d.trigger) return "No key yet, so the key above only works in windows that run through XWayland. Choose one in your desktop's settings.";
  if (d?.state === "on") return `${d.trigger}. Your desktop keeps this one: change it in its settings.`;
  if (d?.state === "off") return "Lets the key work everywhere. Without it, it only works in windows that run through XWayland, usually including the game.";
  return "Your desktop doesn't let programs ask for a shortcut. For a key that works everywhere, add one for this command in its settings:";
});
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
  holdKeyboard(on);
}
const stop = () => capture(false);
/** The page loses the focus for a moment too while it gets the keyboard from the game. */
const left = () => window.setTimeout(() => document.hasFocus() || stop(), 150);

async function onKey(e: KeyboardEvent) {
  if (!capturing.value) return;
  e.preventDefault();
  e.stopPropagation();
  if (MODIFIER_CODES.test(e.code)) return;
  if (e.code === "Escape") return stop();
  const next = { vk: e.keyCode, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey, label: keyLabel(e) };
  stop();
  try {
    hotkey.value = await invoke<Hotkey | null>("set_hotkey", { hotkey: next, action: props.action });
  } catch (err) {
    error.value = String(err);
  }
}

async function clear() {
  stop();
  try {
    hotkey.value = await invoke<Hotkey | null>("set_hotkey", { hotkey: null, action: props.action });
  } catch (err) {
    error.value = String(err);
  }
}

onMounted(async () => {
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("blur", left);
  unlisten.push(await listen<HotkeyChange>("hotkey", (e) => e.payload.action === props.action && (hotkey.value = e.payload.hotkey)));
  hotkey.value = await invoke<Hotkey | null>("get_hotkey", { action: props.action });
  if (LINUX) {
    unlisten.push(await listen<DesktopShortcut>("hotkey-desktop", (e) => (desktop.value = e.payload)));
    desktop.value = await invoke<DesktopShortcut | null>("hotkey_desktop");
  }
});
onUnmounted(() => {
  unlisten.forEach((u) => u());
  window.removeEventListener("keydown", onKey, true);
  window.removeEventListener("blur", left);
  stop();
});
</script>

<template>
  <SettingRow :title="title" :hint="hint">
    <button class="btn btn--xs key" :class="{ active: capturing }" @click="capture(!capturing)">
      {{ capturing ? "Press a key, Esc cancels" : (hotkey?.label ?? "None") }}
    </button>
    <button v-if="!search && hotkey && !capturing" class="btn btn--xs" @click="clear">Remove</button>
  </SettingRow>
  <p v-if="error" class="warn" role="alert">{{ error }}</p>
  <p v-else-if="hasModifier" class="warn">Star Citizen uses Ctrl, Shift and Alt itself: holding one triggers its game action first.</p>
  <p v-if="!search && desktop?.state === 'on'" class="sub">
    Your desktop's shortcut for this: {{ desktop[`${action as "hud" | "mark" | "beacon" | "ship" | "name"}Trigger`] || "none yet, choose one in its settings" }}.
  </p>
  <SettingRow v-if="search && desktop" title="Desktop shortcut (Wayland)" :hint="desktopHint">
    <button v-if="desktop.state === 'off'" class="btn btn--xs" @click="invoke('hotkey_desktop_setup')">Set up</button>
    <button v-else-if="desktop.configurable" class="btn btn--xs" @click="invoke('hotkey_desktop_setup')">{{ desktop.trigger ? "Change" : "Choose" }}</button>
  </SettingRow>
  <code v-if="search && desktop?.state === 'unavailable'" class="command">{{ desktop.command }}</code>
</template>

<style scoped>
.key { min-width: 120px; }
.command { display: block; width: fit-content; max-width: 100%; margin-top: 8px; padding: 5px 10px; overflow-wrap: anywhere; background: var(--color-field); border: 1px solid var(--color-edge-soft); border-radius: 6px; }
</style>
