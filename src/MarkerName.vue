<script setup lang="ts">
// Asks for the name of a marker just saved with its key
// (src-tauri/src/markers/naming.rs). Until then it has the name of the place.
import { nextTick, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { faLocationDot } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./components/FaIcon.vue";

// Mirrors Naming in src-tauri/src/markers/naming.rs.
interface Naming {
  id: string;
  name: string;
}

const marker = ref<Naming | null>(null);
const name = ref("");
const error = ref<string | null>(null);
const input = ref<HTMLInputElement | null>(null);

async function ask(m: Naming | null) {
  if (!m) return;
  marker.value = m;
  name.value = m.name;
  error.value = null;
  await nextTick();
  input.value?.focus();
  input.value?.select();
}

const hide = () => getCurrentWindow().hide();

async function save() {
  if (!marker.value) return;
  try {
    await invoke("markers_rename", { id: marker.value.id, name: name.value });
    await hide();
  } catch (e) {
    error.value = String(e);
  }
}

// A key the player holds in game, like the one to walk, goes on repeating in here.
const pressed = new Set<string>();
function onKeydown(e: KeyboardEvent) {
  if (e.repeat && !pressed.has(e.code)) return e.preventDefault();
  pressed.add(e.code);
  // Enter and Esc may also belong to an input method.
  if (e.isComposing) return;
  if (e.key === "Escape") {
    e.preventDefault();
    hide();
  } else if (e.key === "Enter" && !e.repeat) {
    e.preventDefault();
    save();
  }
}

onMounted(async () => {
  window.addEventListener("keydown", onKeydown, true);
  window.addEventListener("keyup", (e) => pressed.delete(e.code), true);
  window.addEventListener("blur", () => pressed.clear());
  await listen<Naming>("marker-naming", (e) => ask(e.payload));
  await ask(await invoke<Naming | null>("markers_naming"));
});
</script>

<template>
  <div class="shell naming">
    <div class="field">
      <span class="field__prefix"><FaIcon :icon="faLocationDot" /></span>
      <input ref="input" v-model="name" aria-label="Name of the marker" placeholder="Name of the marker" maxlength="60" spellcheck="false" autocomplete="off" />
    </div>
    <p v-if="error" class="naming__line warn" role="alert">{{ error }}</p>
    <p v-else class="naming__line sub">Marker saved · <kbd>Enter</kbd> names it · <kbd>Esc</kbd> keeps {{ marker?.name ?? "its name" }}</p>
  </div>
</template>

<style scoped>
.naming { box-sizing: border-box; height: 100%; justify-content: center; gap: 8px; padding: 12px 16px; }
.naming .field { flex: none; }
.naming__line { margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
