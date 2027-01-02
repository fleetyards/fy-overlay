<script setup lang="ts">
// How the game runs: the frame rate with its last minute, and beside it what
// else can slow it down. Low enough to stay out of the way.
import { computed, onMounted, onUnmounted, ref } from "vue";
import type { Level } from "../lib/ship";
import type { Game } from "../lib/telemetry";

const props = defineProps<{
  debug: NonNullable<Game["debug"]>;
  /** Colours what is too slow. */
  judge: boolean;
  /** Whether to show it: src/lib/board.ts has the names. */
  on: (item: string) => boolean;
}>();

/** Above the first it is a warning, above the second it is bad. */
const over = (v: number, warn: number, bad: number): Level => (!props.judge ? "" : v > bad ? "bad" : v > warn ? "warn" : "");
const under = (v: number, warn: number, bad: number) => over(-v, -warn, -bad);

/** One value a second, the newest last. */
const KEPT = 60;
const past = ref([props.debug.fps]);
let timer = 0;
onMounted(() => (timer = window.setInterval(() => (past.value = [...past.value, props.debug.fps].slice(-KEPT)), 1000)));
onUnmounted(() => clearInterval(timer));
/** From the right edge, where now is. Full height is 60, or the best there was. */
const trace = computed(() => {
  const top = Math.max(60, ...past.value) * 1.05;
  const points = past.value.map((v, i) => `${((KEPT - past.value.length + i) / (KEPT - 1)) * 100} ${(100 - (Math.max(0, v) / top) * 100).toFixed(1)}`);
  const from = ((KEPT - past.value.length) / (KEPT - 1)) * 100;
  return { line: `M${points.join("L")}`, area: `M${from} 100L${points.join("L")}L100 100Z` };
});

const frameTime = computed(() => `${props.debug.frame_time_ms.toFixed(1)} ms`);
const figures = computed(() => {
  const { server, network, vram } = props.debug;
  const gb = (mb: number) => (mb / 1024).toFixed(1);
  const all: (false | undefined | { label: string; value: string; unit: string; level: Level; fill?: number })[] = [
    // Otherwise it is beside the frame rate.
    !props.on("FPS") && { label: "Frame time", value: props.debug.frame_time_ms.toFixed(1), unit: "ms", level: "" },
    server && { label: "Server FPS", value: server.fps.toFixed(0), unit: "", level: under(server.fps, 10, 5) },
    network && { label: "Ping", value: network.ping_ms.toFixed(0), unit: "ms", level: over(network.ping_ms, 150, 250) },
    network && { label: "Packet loss", value: network.packet_loss_percent.toFixed(1), unit: "%", level: over(network.packet_loss_percent, 1, 5) },
    vram && { label: "Video memory", value: gb(vram.used_mb), unit: `of ${gb(vram.budget_mb)} GB`, level: over(vram.used_mb / vram.budget_mb, 0.95, 1), fill: vram.budget_mb > 0 ? Math.min(1, vram.used_mb / vram.budget_mb) : 0 },
  ];
  return all.filter((f) => !!f).filter((f) => props.on(f.label));
});
</script>

<template>
  <div class="perf">
    <div class="perf__in">
      <div v-if="on('FPS')" class="rate" :class="`lvl--${under(debug.fps, 30, 20)}`">
        <svg v-if="past.length > 2" class="rate__trace" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><path class="rate__area" :d="trace.area" /><path class="rate__line" :d="trace.line" /></svg>
        <span class="rate__value">{{ debug.fps.toFixed(0) }}</span>
        <span class="rate__unit">FPS<small v-if="on('Frame time')">{{ frameTime }}</small></span>
      </div>
      <div v-if="figures.length" class="figures">
        <div v-for="f in figures" :key="f.label" class="figure" :class="`lvl--${f.level}`">
          <span class="figure__label">{{ f.label }}</span>
          <span class="figure__value">{{ f.value }}<small v-if="f.unit">{{ f.unit }}</small></span>
          <span v-if="f.fill !== undefined" class="figure__track" aria-hidden="true"><i :style="{ width: `${f.fill * 100}%` }" /></span>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.perf { container-type: inline-size; display: flex; flex: 1; min-height: 88px; }
.perf__in { display: flex; flex: 1; gap: 18px; min-width: 0; }
.rate, .figure { --tone: var(--gauge); --ink: var(--color-strong); }
.lvl--warn { --tone: var(--color-warning); --ink: var(--color-warning-text); }
.lvl--bad { --tone: var(--color-danger); --ink: var(--color-danger-text); }
.rate { position: relative; display: flex; flex: 1 1 40%; align-items: flex-start; gap: 8px; min-width: 0; overflow: hidden; border-bottom: 1px solid var(--color-edge-soft); }
.rate__trace { position: absolute; inset: 45% 0 0; width: 100%; height: 55%; }
.rate__area { fill: color-mix(in srgb, var(--tone) 18%, transparent); }
.rate__line { fill: none; stroke: var(--tone); stroke-width: 2; stroke-linejoin: round; vector-effect: non-scaling-stroke; }
.rate__value { font-size: 2.25rem; font-weight: 700; line-height: 1; font-variant-numeric: tabular-nums; color: var(--ink); }
.rate__unit { display: grid; gap: 1px; padding-top: 3px; font-size: 12px; line-height: 1.25; color: var(--color-text-dim); }
.rate__unit small { font-size: 12px; font-variant-numeric: tabular-nums; white-space: nowrap; color: var(--color-text); }
.figures { display: grid; flex: 1 1 60%; grid-template-columns: repeat(2, minmax(0, 1fr)); align-content: space-evenly; gap: 6px 16px; min-width: 0; }
.figure { display: grid; align-content: start; gap: 1px; min-width: 0; }
.figure__label { overflow: hidden; font-size: 12px; line-height: 1.3; text-overflow: ellipsis; white-space: nowrap; color: var(--color-text-dim); }
.figure__value { font-size: 1.0625rem; font-weight: 700; line-height: 1.2; font-variant-numeric: tabular-nums; white-space: nowrap; color: var(--ink); }
.figure__value small { margin-left: 3px; font-size: 11px; font-weight: 400; color: var(--color-text-dim); }
.figure__track { height: 4px; margin-top: 2px; overflow: hidden; background: var(--color-edge-faint); border-radius: 2px; }
.figure__track i { display: block; height: 100%; background: var(--tone); }
/* Alone on the board, as while the game loads, it is as wide as the screen. */
@container (min-width: 760px) { .figures { grid-template-columns: repeat(auto-fit, minmax(90px, 1fr)); align-content: center; } }
</style>
