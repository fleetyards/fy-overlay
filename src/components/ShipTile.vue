<script setup lang="ts">
// One part of the ship: what it is doing now, and with an action, a button that changes it.
// Or something for the player to do, with an icon of its own.
import { invoke } from "@tauri-apps/api/core";
import { computed, onUnmounted, ref, watch } from "vue";
import type { IconDefinition } from "@fortawesome/free-solid-svg-icons";
import type { ShipAction } from "../lib/shipActions";
import FaIcon from "./FaIcon.vue";
import TileIcon, { type TileName } from "./TileIcon.vue";

const props = defineProps<{ label: string; icon?: IconDefinition; /** It takes a second tap: what it asks after the first. Short, for a low tile. */ confirm?: string | null; /** Empty: the game tells no state, the tile only asks. */ value: string; tone: string; action: ShipAction | null }>();
const emit = defineEmits<{ problem: [text: string | null] }>();

/** Until the ship shows the change, or doesn't. */
const PATIENCE_MS = 3000;
const waiting = ref(false);
/** Without a state to follow, the tile says itself that the game took it. */
const sent = ref(false);
const SENT_MS = 2000;
let timer: ReturnType<typeof setTimeout> | undefined;
/** Tapped once, where it takes two. */
const asking = ref(false);
const ASKS_MS = 4000;

function done() {
  clearTimeout(timer);
  waiting.value = false;
  sent.value = false;
  asking.value = false;
}
async function press() {
  if (!props.action || waiting.value) return;
  const sure = asking.value || !props.confirm;
  done();
  if (!sure) {
    asking.value = true;
    timer = setTimeout(done, ASKS_MS);
    return;
  }
  waiting.value = true;
  emit("problem", null);
  try {
    await invoke("ship_action", { action: props.action.action });
    if (!props.value) {
      waiting.value = false;
      sent.value = true;
      timer = setTimeout(done, SENT_MS);
    } else if (waiting.value) timer = setTimeout(done, PATIENCE_MS);
  } catch (e) {
    done();
    emit("problem", String(e));
  }
}
watch(() => props.value, done);
const said = computed(() => (asking.value ? (props.confirm ?? "Sure?") : sent.value ? "Sent" : props.value));
onUnmounted(() => clearTimeout(timer));
</script>

<template>
  <component
    :is="action ? 'button' : 'div'"
    class="switch"
    :class="[asking ? 'switch--warn' : tone && `switch--${tone}`, { 'switch--button': action, 'switch--waiting': waiting }]"
    :type="action ? 'button' : undefined"
    :title="action?.title"
    :aria-label="action ? value ? `${label}: ${value}. ${action.title}` : action.title : undefined"
    :aria-busy="waiting || undefined"
    @click="press"
  >
    <FaIcon v-if="icon" class="switch__icon" :icon="icon" /><TileIcon v-else :name="label as TileName" /><span class="switch__text"><span class="switch__name">{{ label }}</span><span v-if="said" class="switch__state" :role="sent || asking ? 'status' : undefined">{{ said }}</span></span>
  </component>
</template>

<style scoped>
.switch { display: flex; align-items: center; gap: 11px; min-width: 0; padding: 2px 12px; font: inherit; line-height: 1.3; text-align: left; color: inherit; background: var(--color-gray-black); border: 1px solid var(--color-edge-soft); border-radius: 6px; }
.switch__icon { flex: none; width: 20px; height: 20px; margin: 0 2px; }
.switch__text { display: grid; min-width: 0; }
.switch__name { font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }
.switch__state { font-size: 0.8125rem; color: var(--color-text-dim); }
.switch--on { background: color-mix(in srgb, var(--color-primary) 28%, var(--color-gray-black)); border-color: var(--color-primary); }
.switch--on .switch__state { color: var(--color-primary-tint); }
.switch--warn { background: color-mix(in srgb, var(--color-warning) 22%, var(--color-gray-black)); border-color: var(--color-warning); }
.switch--warn .switch__state { color: var(--color-warning-text); }
/* Raised, so it can be told from one that only shows. */
.switch--button { cursor: pointer; touch-action: manipulation; box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.09), 0 2px 0 rgb(0 0 0 / 0.45); transition: transform 0.08s, filter 0.12s; }
.switch--button:hover { filter: brightness(1.18); }
.switch--button:active { transform: translateY(2px); box-shadow: none; }
.switch--button:focus-visible { outline: 2px solid var(--color-primary-tint); outline-offset: 2px; }
.switch--waiting { animation: wait 0.8s ease-in-out infinite alternate; }
@keyframes wait { to { opacity: 0.5; } }
@media (prefers-reduced-motion: reduce) { .switch--waiting { animation: none; opacity: 0.6; } }
</style>
