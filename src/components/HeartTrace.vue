<script setup lang="ts">
// A monitor's trace of the player's heartbeat: it beats at their pulse, takes
// the colour of their health, and lies flat when there is no pulse.
import { computed } from "vue";
import type { Level } from "../lib/ship";

const props = defineProps<{ bpm: number | null; health: number | null; level?: Level }>();

const BEATS = 4;
/** One beat, 100 wide: the line, a small wave, the spike and a wider wave. */
const BEAT = "L22 50 Q26 43 30 50 L38 50 L41 56 L45 14 L49 70 L52 50 L62 50 Q69 38 76 50 L100 50";
const path = Array.from({ length: BEATS * 2 }, (_, i) => `M${i * 100} 50 ${BEAT.replace(/(-?\d+(?:\.\d+)?) (-?\d+(?:\.\d+)?)/g, (_, x, y) => `${+x + i * 100} ${y}`)}`).join(" ");

const beating = computed(() => (props.bpm ?? 0) >= 1);
/** The trace moves on by BEATS beats, then starts over where it looks the same. */
const period = computed(() => (beating.value ? `${(BEATS * 60) / props.bpm!}s` : "0s"));
</script>

<template>
  <div class="trace" :class="[level && `trace--${level}`, { 'trace--flat': !beating }]">
    <div class="trace__screen" role="img" :aria-label="beating ? `Heartbeat at ${Math.round(bpm!)} beats a minute` : 'No pulse'">
      <svg v-if="beating" class="trace__line" :viewBox="`0 0 ${BEATS * 200} 80`" preserveAspectRatio="none" :style="{ '--period': period }">
        <path :d="path" />
      </svg>
      <svg v-else class="trace__flat" viewBox="0 0 100 80" preserveAspectRatio="none"><path d="M0 50 L100 50" /></svg>
    </div>
    <div class="trace__read">
      <span class="trace__bpm">{{ beating ? Math.round(bpm!) : "–" }}<span class="unit">bpm</span></span>
      <span class="trace__health">{{ health === null ? "" : `Health ${Math.round(health * 100)} %` }}</span>
    </div>
  </div>
</template>

<style scoped>
.trace { --tone: #5cb85c; display: flex; flex-direction: column; gap: 10px; }
.trace--warn { --tone: var(--color-warning); }
.trace--bad,
.trace--flat { --tone: var(--color-danger); }
.trace__screen {
  position: relative;
  height: 92px;
  overflow: hidden;
  background:
    linear-gradient(rgb(146 188 224 / 0.07) 1px, transparent 1px) 0 0 / 100% 18px,
    linear-gradient(90deg, rgb(146 188 224 / 0.07) 1px, transparent 1px) 0 0 / 18px 100%,
    rgb(0 0 0 / 0.25);
  border: 1px solid var(--color-edge-soft);
  border-radius: 8px;
}
/* Twice as wide as the screen, and moved on by half of it. */
.trace__line { position: absolute; top: 0; left: 0; width: 200%; height: 100%; animation: run var(--period) linear infinite; }
.trace__flat { width: 100%; height: 100%; }
.trace path { fill: none; stroke: var(--tone); stroke-width: 2.2; stroke-linejoin: round; vector-effect: non-scaling-stroke; filter: drop-shadow(0 0 4px var(--tone)); }
.trace--flat path { animation: blink 1.2s steps(2) infinite; }
@keyframes run { to { transform: translateX(-50%); } }
@keyframes blink { 50% { opacity: 0.35; } }
@media (prefers-reduced-motion: reduce) { .trace__line, .trace--flat path { animation: none; } }
.trace__read { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; }
.trace__bpm { font-family: var(--orbitron); font-size: 30px; font-weight: 700; line-height: 1; font-variant-numeric: tabular-nums; color: var(--tone); }
.trace__bpm .unit { margin-left: 6px; font-size: 12px; letter-spacing: 0.1em; }
.trace__health { font-size: 0.8125rem; color: var(--color-text-dim); }
</style>
