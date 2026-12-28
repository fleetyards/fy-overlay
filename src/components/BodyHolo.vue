<script setup lang="ts">
// The player as a hologram, drawn like the ship's: a figure of plain shapes,
// see-through with its facets on top. Health colours it, and an injured part
// glows in the colour of its injury. Like the ship it draws at most 30 times a
// second, and not at all while nobody can see it.
import { onMounted, onUnmounted, ref, useTemplateRef } from "vue";
import {
  AmbientLight,
  CapsuleGeometry,
  CircleGeometry,
  Color,
  DirectionalLight,
  DoubleSide,
  EdgesGeometry,
  Group,
  LineBasicMaterial,
  LineSegments,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  PerspectiveCamera,
  RingGeometry,
  Scene,
  SphereGeometry,
  WebGLRenderer,
  type BufferGeometry,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Level } from "../lib/ship";
import type { BodyPart, Injury } from "../lib/telemetry";

const props = defineProps<{ health: Level; dead: boolean; injuries: Injury[] }>();

const COLORS: Record<Level, string> = { "": "#428bca", warn: "#fa6800", bad: "#dc3545" };
const FRAME_MS = 1000 / 30;

/** A severe injury is red, any other orange. */
const injuryLevel = (i: Injury | undefined): Level | null => (!i ? null : i.severity === "severe" ? "bad" : "warn");

const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
const failed = ref(false);
let stop: (() => void) | null = null;

interface Part { id: BodyPart; geometry: () => BufferGeometry; x: number; y: number; z?: number; tilt?: number; scale?: [number, number, number] }

/** About 1.8 high, standing on 0. */
const PARTS: Part[] = [
  { id: "head", geometry: () => new SphereGeometry(0.115, 12, 9), x: 0, y: 1.64, scale: [0.92, 1.08, 1] },
  { id: "torso", geometry: () => new CapsuleGeometry(0.16, 0.42, 4, 10), x: 0, y: 1.2, scale: [1.3, 1, 0.75] },
  { id: "left_arm", geometry: () => new CapsuleGeometry(0.05, 0.58, 3, 8), x: 0.3, y: 1.12, tilt: 0.1 },
  { id: "right_arm", geometry: () => new CapsuleGeometry(0.05, 0.58, 3, 8), x: -0.3, y: 1.12, tilt: -0.1 },
  { id: "left_leg", geometry: () => new CapsuleGeometry(0.075, 0.7, 3, 8), x: 0.11, y: 0.47, tilt: 0.03 },
  { id: "right_leg", geometry: () => new CapsuleGeometry(0.075, 0.7, 3, 8), x: -0.11, y: 0.47, tilt: -0.03 },
];

function start(el: HTMLCanvasElement) {
  const renderer = new WebGLRenderer({ canvas: el, alpha: true, antialias: true, powerPreference: "low-power" });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 1.5));
  const scene = new Scene();
  const camera = new PerspectiveCamera(30, 1, 0.01, 100);
  camera.position.set(1.3, 1.45, 4.3);
  const light = new DirectionalLight("#ffffff", 2.2);
  light.position.set(2, 4, 3);
  scene.add(new AmbientLight("#ffffff", 0.7), light);

  const still = window.matchMedia("(prefers-reduced-motion: reduce)");
  const controls = new OrbitControls(camera, el);
  controls.target.set(0, 0.88, 0);
  controls.enableZoom = false;
  controls.enablePan = false;
  controls.enableDamping = true;
  controls.minPolarAngle = Math.PI * 0.3;
  controls.maxPolarAngle = Math.PI * 0.62;
  controls.autoRotateSpeed = 1.6;
  controls.update();

  const materials: { dispose(): void }[] = [];
  const geometries: BufferGeometry[] = [];
  const depth = new MeshBasicMaterial({ colorWrite: false, side: DoubleSide, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
  materials.push(depth);

  const figure = new Group();
  const parts = PARTS.map((p) => {
    const geometry = p.geometry();
    const surface = new MeshLambertMaterial({ transparent: true, opacity: 0.38, depthWrite: false, side: DoubleSide, forceSinglePass: true });
    const lines = new LineBasicMaterial({ transparent: true, opacity: 0.45, depthWrite: false });
    materials.push(surface, lines);
    const mesh = new Mesh(geometry, surface);
    mesh.renderOrder = 1;
    mesh.position.set(p.x, p.y, p.z ?? 0);
    mesh.rotation.z = p.tilt ?? 0;
    if (p.scale) mesh.scale.set(...p.scale);
    mesh.add(new Mesh(geometry, depth));
    const edges = new EdgesGeometry(geometry, 25);
    geometries.push(geometry, edges);
    const wire = new LineSegments(edges, lines);
    wire.renderOrder = 2;
    mesh.add(wire);
    figure.add(mesh);
    return { id: p.id, surface, lines, color: new Color(COLORS[""]), target: new Color() };
  });
  scene.add(figure);

  // The pad it stands on.
  const padMaterial = new MeshBasicMaterial({ color: "#428bca", transparent: true, opacity: 0.12, depthWrite: false });
  const ringMaterial = new MeshBasicMaterial({ color: "#92bce0", transparent: true, opacity: 0.45, depthWrite: false, side: DoubleSide });
  materials.push(padMaterial, ringMaterial);
  const pad = new Mesh(new CircleGeometry(0.42, 48), padMaterial);
  const ring = new Mesh(new RingGeometry(0.42, 0.44, 64), ringMaterial);
  geometries.push(pad.geometry, ring.geometry);
  for (const m of [pad, ring]) {
    m.rotation.x = -Math.PI / 2;
    scene.add(m);
  }

  const resize = new ResizeObserver(() => {
    const { clientWidth: w, clientHeight: h } = el.parentElement!;
    if (!w || !h) return;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    // A narrow panel still sees the whole figure.
    camera.fov = Math.min(60, camera.aspect < 0.75 ? 30 * (0.75 / camera.aspect) : 30);
    camera.updateProjectionMatrix();
  });
  resize.observe(el.parentElement!);

  let onScreen = true;
  const seen = new IntersectionObserver((entries) => (onScreen = entries.at(-1)!.isIntersecting));
  seen.observe(el);

  let raf = 0;
  let last = 0;
  const step = (now: number) => {
    raf = requestAnimationFrame(step);
    if (!onScreen || now - last < FRAME_MS - 2) return;
    const passed = Math.min(0.1, (now - last) / 1000);
    last = now;
    controls.autoRotate = !still.matches;
    controls.update(passed);
    const ease = 1 - Math.exp(-passed * 5);
    // Injuries throb, about once a second.
    const throb = still.matches ? 0.6 : 0.5 + 0.5 * Math.sin(now / 160);
    for (const p of parts) {
      const hurt = injuryLevel(props.injuries.find((i) => i.part === p.id));
      p.color.lerp(p.target.set(COLORS[props.dead ? "bad" : (hurt ?? props.health)]), ease);
      p.surface.color.copy(p.color);
      p.surface.opacity = props.dead ? 0.18 : hurt ? 0.45 + throb * 0.25 : 0.38;
      p.surface.emissive.copy(p.color).multiplyScalar(hurt && !props.dead ? 0.4 + throb * 0.6 : 0.45);
      p.lines.color.copy(p.color).offsetHSL(0, 0, 0.15);
    }
    renderer.render(scene, camera);
  };
  raf = requestAnimationFrame(step);

  return () => {
    cancelAnimationFrame(raf);
    resize.disconnect();
    seen.disconnect();
    controls.dispose();
    for (const g of geometries) g.dispose();
    for (const m of materials) m.dispose();
    renderer.dispose();
    renderer.forceContextLoss();
  };
}

onMounted(() => {
  try {
    stop = start(canvas.value!);
  } catch (e) {
    console.error("[body]", e);
    failed.value = true;
  }
});
onUnmounted(() => stop?.());
</script>

<template>
  <div class="holo">
    <canvas v-show="!failed" ref="canvas" class="holo__canvas" role="img" :aria-label="dead ? 'Hologram of you: dead' : injuries.length ? `Hologram of you, injured: ${injuries.map((i) => i.part.replace('_', ' ')).join(', ')}` : 'Hologram of you'" />
    <p v-if="failed" class="holo__note">No hologram here: this computer can't draw it.</p>
  </div>
</template>

<style scoped>
.holo { position: relative; width: 100%; height: 100%; overflow: hidden; background: radial-gradient(ellipse at 50% 60%, rgb(66 139 202 / 0.16), transparent 70%); }
.holo__canvas { position: absolute; inset: 0; width: 100%; height: 100%; cursor: grab; }
.holo__canvas:active { cursor: grabbing; }
.holo__note { position: absolute; inset: 0; display: grid; place-content: center; margin: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
</style>
