<script setup lang="ts">
// Stars rushing past, as a backdrop during quantum travel.
import { onMounted, onUnmounted, useTemplateRef } from "vue";
import { paint } from "../lib/theme";

const COUNT = 260;
/** Depth a star covers per second; it starts at 1 and passes the viewer at 0. */
const SPEED = 0.55;
/** How far back in time a star's trail reaches, in seconds. */
const TRAIL = 0.11;
const NEAR = 0.04;

const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
const still = window.matchMedia("(prefers-reduced-motion: reduce)");
let raf = 0;
let resize: ResizeObserver | null = null;

interface Star { x: number; y: number; z: number; tint: boolean }
const star = (z: number): Star => ({ x: Math.random() - 0.5, y: Math.random() - 0.5, z, tint: Math.random() < 0.35 });
const stars = Array.from({ length: COUNT }, () => star(NEAR + Math.random() * (1 - NEAR)));

function draw(ctx: CanvasRenderingContext2D, width: number, height: number) {
  ctx.clearRect(0, 0, width, height);
  ctx.lineCap = "round";
  const at = (s: Star, z: number) => [width / 2 + (s.x * width * 0.5) / z, height / 2 + (s.y * height * 0.9) / z] as const;
  for (const s of stars) {
    const [x, y] = at(s, s.z);
    const [fromX, fromY] = at(s, still.matches ? s.z : s.z + SPEED * TRAIL);
    ctx.globalAlpha = Math.min(0.75, (1 - s.z) * 1.1);
    ctx.strokeStyle = s.tint ? paint.value.tint : paint.value.strong;
    ctx.lineWidth = 0.6 + (1 - s.z) * 1.1;
    ctx.beginPath();
    ctx.moveTo(fromX, fromY);
    // A line without length isn't drawn everywhere.
    ctx.lineTo(x + 0.01, y);
    ctx.stroke();
  }
}

onMounted(() => {
  const el = canvas.value!;
  const ctx = el.getContext("2d");
  if (!ctx) return;
  const fit = () => {
    const ratio = window.devicePixelRatio || 1;
    el.width = Math.round(el.clientWidth * ratio);
    el.height = Math.round(el.clientHeight * ratio);
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    draw(ctx, el.clientWidth, el.clientHeight);
  };
  resize = new ResizeObserver(fit);
  resize.observe(el);

  let last = performance.now();
  const step = (now: number) => {
    raf = requestAnimationFrame(step);
    // After a pause, like a minimized window, the stars go on where they were.
    const passed = Math.min(0.05, (now - last) / 1000);
    last = now;
    if (still.matches) return;
    for (const s of stars) {
      s.z -= SPEED * passed;
      if (s.z <= NEAR) Object.assign(s, star(1));
    }
    draw(ctx, el.clientWidth, el.clientHeight);
  };
  raf = requestAnimationFrame(step);
});
onUnmounted(() => {
  cancelAnimationFrame(raf);
  resize?.disconnect();
});
</script>

<template>
  <canvas ref="canvas" class="warp" aria-hidden="true" />
</template>

<style scoped>
.warp {
  display: block;
  width: 100%;
  height: 100%;
  pointer-events: none;
  /* Bright around the middle, gone before the edges, so it never ends in a line. */
  mask-image: radial-gradient(ellipse 62% 50% at 50% 50%, #000 35%, rgb(0 0 0 / 0.3) 75%, transparent 100%);
}
</style>
