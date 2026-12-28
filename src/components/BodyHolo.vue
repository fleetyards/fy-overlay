<script setup lang="ts">
// The player as a hologram: the dressing room's body from Fleetyards, standing
// as it does there, drawn like the ship's hologram. Health colours it, and an
// injured part glows in the colour of its injury. Like the ship it draws at
// most 30 times a second, and not at all while nobody can see it.
import { onMounted, onUnmounted, ref, useTemplateRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import {
  AmbientLight,
  AnimationMixer,
  Box3,
  CircleGeometry,
  Color,
  DirectionalLight,
  DoubleSide,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  PerspectiveCamera,
  RingGeometry,
  Scene,
  Vector3,
  WebGLRenderer,
  type AnimationClip,
  type Object3D,
  type SkinnedMesh,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { DRACOLoader } from "three/examples/jsm/loaders/DRACOLoader.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import dracoJs from "three/examples/jsm/libs/draco/gltf/draco_wasm_wrapper.js?url";
import dracoWasm from "three/examples/jsm/libs/draco/gltf/draco_decoder.wasm?url";
import { clone as cloneSkinned } from "three/examples/jsm/utils/SkeletonUtils.js";
import type { Level } from "../lib/ship";
import type { BodyPart, Injury } from "../lib/telemetry";

const props = defineProps<{ health: Level; dead: boolean; injuries: Injury[]; spin?: boolean }>();

const COLORS: Record<Level, string> = { "": "#428bca", warn: "#fa6800", bad: "#dc3545" };
const FRAME_MS = 1000 / 30;
/** How the dressing room has the body stand by default. */
const POSE = "idle_stand";

/** A severe injury is red, any other orange. */
const injuryLevel = (i: Injury | undefined): Level | null => (!i ? null : i.severity === "severe" ? "bad" : "warn");

/**
 * The part a piece of the body belongs to, from where it is in the body's bind
 * pose: the game's axes, Z up and Y forward, so +X is the figure's right.
 */
function partOf(mesh: Mesh): BodyPart {
  if (/head|eyes|teeth/i.test(mesh.name)) return "head";
  mesh.geometry.computeBoundingBox();
  const c = mesh.geometry.boundingBox!.getCenter(new Vector3());
  const side = c.x > 0 ? "right" : "left";
  if (c.z > 1.4 && Math.abs(c.x) < 0.06) return "head";
  if (c.z > 1 && Math.abs(c.x) > 0.17) return `${side}_arm`;
  if (c.z < 0.9 && Math.abs(c.x) > 0.03) return `${side}_leg`;
  return "torso";
}

// Downloaded and parsed once, for every time the panel opens. The body is
// Draco-compressed, like the ships.
const draco = new DRACOLoader().setWorkerLimit(1);
draco.setDecoderPath({ js: dracoJs, wasm: dracoWasm });
const loader = new GLTFLoader().setDRACOLoader(draco);
let body: Promise<[Object3D, AnimationClip[]]> | null = null;
const loadBody = () =>
  (body ??= Promise.all([
    invoke<ArrayBuffer>("holo_body", { key: "male", file: "model" }).then((b) => loader.parseAsync(b, "")),
    // Without its poses the body stands as it was modelled.
    invoke<ArrayBuffer>("holo_body", { key: "male", file: "poses" })
      .then((b) => loader.parseAsync(b, ""))
      .then((g) => g.animations)
      .catch(() => [] as AnimationClip[]),
  ]).then(([g, clips]): [Object3D, AnimationClip[]] => [g.scene, clips]));

const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
const state = ref<"loading" | "ready" | "failed">("loading");
let stop: (() => void) | null = null;

function start(el: HTMLCanvasElement) {
  const renderer = new WebGLRenderer({ canvas: el, alpha: true, antialias: true, powerPreference: "low-power" });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 1.5));
  const scene = new Scene();
  const camera = new PerspectiveCamera(30, 1, 0.01, 100);
  const light = new DirectionalLight("#ffffff", 2.2);
  light.position.set(2, 4, 3);
  scene.add(new AmbientLight("#ffffff", 0.7), light);

  const still = window.matchMedia("(prefers-reduced-motion: reduce)");
  const controls = new OrbitControls(camera, el);
  controls.enableZoom = false;
  controls.enablePan = false;
  controls.enableDamping = true;
  controls.minPolarAngle = Math.PI * 0.3;
  controls.maxPolarAngle = Math.PI * 0.62;
  controls.autoRotateSpeed = 1.6;

  const disposables: { dispose(): void }[] = [];
  const depth = new MeshBasicMaterial({ colorWrite: false, side: DoubleSide, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
  disposables.push(depth);

  type Look = { surface: MeshLambertMaterial; wire: MeshBasicMaterial; color: Color; target: Color };
  const looks = new Map<BodyPart, Look>();
  const look = (part: BodyPart) => {
    let l = looks.get(part);
    if (!l) {
      const surface = new MeshLambertMaterial({ transparent: true, opacity: 0.38, depthWrite: false, side: DoubleSide, forceSinglePass: true });
      const wire = new MeshBasicMaterial({ wireframe: true, transparent: true, opacity: 0.1, depthWrite: false });
      disposables.push(surface, wire);
      l = { surface, wire, color: new Color(COLORS[""]), target: new Color() };
      looks.set(part, l);
    }
    return l;
  };

  // The pad it stands on.
  const pad = new Mesh(new CircleGeometry(0.42, 48), new MeshBasicMaterial({ color: "#428bca", transparent: true, opacity: 0.12, depthWrite: false }));
  const ring = new Mesh(new RingGeometry(0.42, 0.44, 64), new MeshBasicMaterial({ color: "#92bce0", transparent: true, opacity: 0.45, depthWrite: false, side: DoubleSide }));
  for (const m of [pad, ring]) {
    m.rotation.x = -Math.PI / 2;
    disposables.push(m.geometry, m.material as MeshBasicMaterial);
    scene.add(m);
  }

  let mixer: AnimationMixer | null = null;
  let cancelled = false;
  loadBody()
    .then(([source, clips]) => {
      if (cancelled) return;
      // A copy with its own bones; the geometry stays shared with the cached body.
      const model = cloneSkinned(source);
      const meshes: SkinnedMesh[] = [];
      model.traverse((o) => {
        if ((o as SkinnedMesh).isSkinnedMesh) meshes.push(o as SkinnedMesh);
      });
      for (const m of meshes) {
        const l = look(partOf(m));
        m.material = l.surface;
        m.renderOrder = 1;
        // Only the nearest surface shows, and the wire on top: copies on the same bones.
        for (const [material, order] of [[depth, 0], [l.wire, 2]] as const) {
          const layer = m.clone();
          layer.material = material;
          layer.renderOrder = order;
          m.parent!.add(layer);
        }
      }
      const clip = clips.find((c) => c.name === POSE);
      if (clip) {
        mixer = new AnimationMixer(model);
        mixer.clipAction(clip).play();
        mixer.update(0);
      }
      scene.add(model);
      model.updateMatrixWorld(true);

      // On the pad, feet at 0, and in view whatever its size.
      const box = new Box3().setFromObject(model, true);
      const size = box.getSize(new Vector3());
      const centre = box.getCenter(new Vector3());
      model.position.sub(new Vector3(centre.x, box.min.y, centre.z));
      controls.target.set(0, size.y * 0.5, 0);
      // From above, in front and to its right, so it looks to the bottom right.
      // The body faces -Z, and +X is its right.
      camera.position.set(size.y * 1.2, size.y * 1.55, -size.y * 2.2);
      controls.update();
      state.value = "ready";
    })
    .catch((e) => {
      if (cancelled) return;
      console.error("[body]", e);
      body = null;
      state.value = "failed";
    });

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
    if (!onScreen || state.value !== "ready" || now - last < FRAME_MS - 2) return;
    const passed = Math.min(0.1, (now - last) / 1000);
    last = now;
    controls.autoRotate = !!props.spin && !still.matches;
    controls.update(passed);
    mixer?.update(passed);
    const ease = 1 - Math.exp(-passed * 5);
    // Injuries throb, about once a second.
    const throb = still.matches ? 0.6 : 0.5 + 0.5 * Math.sin(now / 160);
    for (const [part, l] of looks) {
      const hurt = injuryLevel(props.injuries.find((i) => i.part === part));
      l.color.lerp(l.target.set(COLORS[props.dead ? "bad" : (hurt ?? props.health)]), ease);
      l.surface.color.copy(l.color);
      l.surface.opacity = props.dead ? 0.18 : hurt ? 0.45 + throb * 0.25 : 0.38;
      l.surface.emissive.copy(l.color).multiplyScalar(hurt && !props.dead ? 0.4 + throb * 0.6 : 0.45);
      l.wire.color.copy(l.color).offsetHSL(0, 0, 0.2);
    }
    renderer.render(scene, camera);
  };
  raf = requestAnimationFrame(step);

  return () => {
    cancelled = true;
    cancelAnimationFrame(raf);
    resize.disconnect();
    seen.disconnect();
    mixer?.stopAllAction();
    controls.dispose();
    // The body's geometry stays with the cached copy, for the next time.
    for (const d of disposables) d.dispose();
    renderer.dispose();
    renderer.forceContextLoss();
  };
}

onMounted(() => {
  try {
    stop = start(canvas.value!);
  } catch (e) {
    console.error("[body]", e);
    state.value = "failed";
  }
});
onUnmounted(() => stop?.());
</script>

<template>
  <div class="holo">
    <canvas
      v-show="state === 'ready'"
      ref="canvas"
      class="holo__canvas"
      role="img"
      :aria-label="dead ? 'Hologram of you: dead' : injuries.length ? `Hologram of you, injured: ${injuries.map((i) => i.part.replace('_', ' ')).join(', ')}` : 'Hologram of you'"
    />
    <p v-if="state !== 'ready'" class="holo__note">{{ state === "loading" ? "Loading the hologram…" : "No hologram: Fleetyards can't be reached." }}</p>
  </div>
</template>

<style scoped>
.holo { position: relative; width: 100%; height: 100%; overflow: hidden; background: radial-gradient(ellipse at 50% 60%, rgb(66 139 202 / 0.16), transparent 70%); }
.holo__canvas { position: absolute; inset: 0; width: 100%; height: 100%; cursor: grab; }
.holo__canvas:active { cursor: grabbing; }
.holo__note { position: absolute; inset: 0; display: grid; place-content: center; margin: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
</style>
