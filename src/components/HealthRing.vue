<script setup lang="ts">
// Health as a ring with its figure inside: the one vital the You panel leads with.
import { computed } from "vue";
import type { Level } from "../lib/ship";

/** `value` is 0–1. */
const props = defineProps<{ value: number | null; level: Level; dead?: boolean }>();

const R = 50;
const AROUND = 2 * Math.PI * R;
const WORDS: Record<Level, string> = { "": "Stable", warn: "Hurt", bad: "Critical" };

const dash = computed(() => `${(AROUND * (props.value ?? 0)).toFixed(1)} ${AROUND.toFixed(1)}`);
const word = computed(() => (props.dead ? "Dead" : props.value === null ? "" : WORDS[props.level]));
const percent = computed(() => (props.value === null ? "–" : String(Math.round(props.value * 100))));
</script>

<template>
  <div class="ring" :class="dead ? 'ring--bad' : level && `ring--${level}`" role="img" :aria-label="`Health ${percent} %${word ? `, ${word.toLowerCase()}` : ''}`">
    <svg viewBox="0 0 116 116" aria-hidden="true">
      <circle class="ring__track" cx="58" cy="58" :r="R" />
      <circle v-if="value" class="ring__fill" cx="58" cy="58" :r="R" :stroke-dasharray="dash" />
    </svg>
    <div class="ring__inside" aria-hidden="true">
      <span class="ring__value">{{ percent }}<small v-if="value !== null">%</small></span>
      <span class="ring__word">{{ word }}</span>
    </div>
  </div>
</template>

<style scoped>
.ring { --tone: var(--gauge); --word: var(--color-text-dim); position: relative; flex: none; width: 116px; height: 116px; }
.ring--warn { --tone: var(--color-warning); --word: var(--color-warning-text); }
.ring--bad { --tone: var(--color-danger); --word: var(--color-danger-text); }
svg { display: block; width: 100%; height: 100%; transform: rotate(-90deg); mask: var(--ring-mask); }
circle { fill: none; stroke-width: var(--ring-w); }
.ring__track { stroke: var(--color-gray-black); }
.ring__fill { stroke: var(--tone); stroke-linecap: round; transition: stroke-dasharray 0.3s ease, stroke 0.3s ease; }
.ring__inside { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; }
.ring__value { font-size: 28px; font-weight: 600; line-height: 32px; font-variant-numeric: tabular-nums; color: var(--color-lifted); }
.ring__value small { margin-left: 2px; font-size: 13px; font-weight: 400; color: var(--color-text-dim); }
.ring__word { min-height: 12px; font-family: var(--display); font-size: 9px; letter-spacing: 0.16em; text-transform: uppercase; color: var(--word); }
@media (prefers-reduced-motion: reduce) { .ring__fill { transition: none; } }
</style>
