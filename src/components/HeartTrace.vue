<script setup lang="ts">
// A monitor's trace of the player's heartbeat: it runs at a steady speed with
// more beats on it the faster their pulse, takes the colour of its level,
// and lies flat when there is no pulse.
import { computed, onBeforeUnmount, useTemplateRef, watch } from "vue";
import type { Level } from "../lib/ship";

const props = defineProps<{ bpm: number | null; health: number | null; level?: Level; /** The figures are around it already. */ lineOnly?: boolean }>();

/** How far the trace runs in a second, and how much of it the screen shows: 4 seconds. */
const SPEED = 100;
const SCREEN = 400;
/** One beat: the line, a small wave, the spike and a wider wave. */
const BEAT = "L22 50 Q26 43 30 50 L38 50 L41 56 L45 14 L49 70 L52 50 L62 50 Q69 38 76 50";
const BEAT_WIDTH = 76;

const beating = computed(() => (props.bpm ?? 0) >= 1);

const line = useTemplateRef<SVGSVGElement>("line");
/** The beats drawn, oldest first. `scale` narrows a beat that has less than a second. */
let beats: { x: number; scale: number }[] = [];
/** The left edge of the screen on the trace. */
let left = 0;
let frame = 0;

/** Adds the beats that start between `from` and `to`, spaced by the pulse as it is now. */
function addBeats(from: number, to: number): boolean {
  const gap = (SPEED * 60) / Math.max(props.bpm ?? 0, 1);
  const count = beats.length;
  for (;;) {
    const last = beats.at(-1);
    const x = last ? Math.max(from, last.x + gap, last.x + last.scale * BEAT_WIDTH) : from;
    if (x > to) return beats.length > count;
    beats.push({ x, scale: Math.min(1, gap / SPEED) });
  }
}

function draw(svg: SVGSVGElement) {
  const d = beats.map((b) => `L${b.x} 50 ${BEAT.replace(/([\d.]+) ([\d.]+)/g, (_, x, y) => `${(b.x + x * b.scale).toFixed(1)} ${y}`)}`);
  svg.firstElementChild!.setAttribute("d", `M${Math.min(0, beats[0]?.x ?? 0)} 50 ${d.join(" ")} L${SCREEN * 2} 50`);
}

function start(svg: SVGSVGElement) {
  beats = [];
  left = 0;
  addBeats(0, SCREEN);
  draw(svg);
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  let before = performance.now();
  const run = (now: number) => {
    // A window that was hidden gets no frames: go on from where it was.
    const step = (Math.min(Math.max(now - before, 0), 100) / 1000) * SPEED;
    before = now;
    // New beats come in at the right edge, so those on screen stay as they are.
    let changed = addBeats(left + SCREEN, left + SCREEN + step);
    left += step;
    if (left >= SCREEN) {
      left -= SCREEN;
      beats = beats.map((b) => ({ ...b, x: b.x - SCREEN })).filter((b, i, all) => i === all.length - 1 || b.x + b.scale * BEAT_WIDTH > 0);
      changed = true;
    }
    if (changed) draw(svg);
    svg.style.transform = `translateX(${(-left / (SCREEN * 2)) * 100}%)`;
    frame = requestAnimationFrame(run);
  };
  frame = requestAnimationFrame(run);
}

watch(line, (svg) => {
  cancelAnimationFrame(frame);
  if (svg) start(svg);
}, { flush: "post" });
// Without motion no beats come in: draw them anew.
watch(() => props.bpm, () => {
  if (line.value && matchMedia("(prefers-reduced-motion: reduce)").matches) {
    cancelAnimationFrame(frame);
    start(line.value);
  }
}, { flush: "post" });
onBeforeUnmount(() => cancelAnimationFrame(frame));
</script>

<template>
  <div class="trace" :class="[level && `trace--${level}`, { 'trace--flat': !beating }]">
    <div class="trace__screen" role="img" :aria-label="beating ? `Heartbeat at ${Math.round(bpm!)} beats a minute` : 'No pulse'">
      <svg v-if="beating" ref="line" class="trace__line" :viewBox="`0 0 ${SCREEN * 2} 80`" preserveAspectRatio="none"><path /></svg>
      <svg v-else class="trace__flat" viewBox="0 0 100 80" preserveAspectRatio="none"><path d="M0 50 L100 50" /></svg>
    </div>
    <div v-if="!lineOnly" class="trace__read">
      <span class="trace__bpm">{{ beating ? Math.round(bpm!) : "–" }}<span class="unit">bpm</span></span>
      <span class="trace__health">{{ health === null ? "" : `Health ${Math.round(health * 100)} %` }}</span>
    </div>
  </div>
</template>

<style scoped>
.trace { --tone: var(--color-success); display: flex; flex-direction: column; gap: 10px; }
.trace--warn { --tone: var(--color-warning); }
.trace--bad,
.trace--flat { --tone: var(--color-danger); }
.trace__screen {
  position: relative;
  height: 92px;
  overflow: hidden;
  background:
    linear-gradient(color-mix(in srgb, var(--color-primary-tint) 7%, transparent) 1px, transparent 1px) 0 0 / 100% 18px,
    linear-gradient(90deg, color-mix(in srgb, var(--color-primary-tint) 7%, transparent) 1px, transparent 1px) 0 0 / 18px 100%,
    var(--color-well);
  border: 1px solid var(--color-edge-soft);
  border-radius: 8px;
}
/* Twice as wide as the screen, and moved on by up to half of it. */
.trace__line { position: absolute; top: 0; left: 0; width: 200%; height: 100%; will-change: transform; }
.trace__flat { width: 100%; height: 100%; }
.trace path { fill: none; stroke: var(--tone); stroke-width: 2.2; stroke-linejoin: round; vector-effect: non-scaling-stroke; filter: drop-shadow(0 0 4px var(--tone)); }
.trace--flat path { animation: blink 1.2s steps(2) infinite; }
@keyframes blink { 50% { opacity: 0.35; } }
@media (prefers-reduced-motion: reduce) { .trace--flat path { animation: none; } }
.trace__read { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; }
.trace__bpm { font-family: var(--display); font-size: 30px; font-weight: 700; line-height: 1; font-variant-numeric: tabular-nums; color: var(--tone); }
.trace__bpm .unit { margin-left: 6px; font-size: 12px; letter-spacing: 0.1em; }
.trace__health { font-size: 0.8125rem; color: var(--color-text-dim); }
</style>
