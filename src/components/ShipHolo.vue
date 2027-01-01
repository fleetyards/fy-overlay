<script setup lang="ts">
// The ship as a hologram, like in the web app's 3D view: one see-through
// surface with its edges on top. The hull's state colours it, and the shields
// glow around it. It shares the graphics card with the game, so it draws at
// most 30 times a second, only while something changes, and not at all while
// nobody can see it.
import { onMounted, onUnmounted, ref, useTemplateRef, watch } from "vue";
import LoadingCubes from "./LoadingCubes.vue";
import { invoke } from "@tauri-apps/api/core";
import {
  AdditiveBlending,
  AmbientLight,
  Box3,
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
  Scene,
  ShaderMaterial,
  SphereGeometry,
  Vector3,
  WebGLRenderer,
  type BufferGeometry,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { BUILD_SECONDS, buildUp, type BuildUp } from "../lib/materialize";
import { pinchZoom } from "../lib/pinch";
import { DRACOLoader } from "three/examples/jsm/loaders/DRACOLoader.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import dracoJs from "three/examples/jsm/libs/draco/gltf/draco_wasm_wrapper.js?url";
import dracoWasm from "three/examples/jsm/libs/draco/gltf/draco_decoder.wasm?url";
import type { View } from "../lib/board";
import { shieldLevel, type Level } from "../lib/ship";
import { paint } from "../lib/theme";

const props = defineProps<{ slug: string; name: string; image: string | null; landed: boolean; hull: Level; shields: number | null; hit: boolean; view: View | null; spin?: boolean }>();

const FRAME_MS = 1000 / 30;
/** Colours and glows this close to where they are going have got there. */
const NEAR = 1 / 512;
/** Edges sharper than this are drawn, in degrees. */
const EDGE_ANGLE = 20;
/** Finding the edges of a larger mesh would hold up the window. */
const EDGE_POINT_LIMIT = 500_000;

/** The ships that were built up already: back on another tab, or picked again, they are just there. */
const built = new Set<string>();

/** Where the camera stands. The nose points to -Z; from above and below it is to the left, as in the pictures. */
const FROM: Record<View, [number, number, number]> = {
  angled: [-1.9, 1.5, -2.2],
  "angled-rear": [-1.9, 1.5, 2.2],
  top: [-0.001, 1, 0],
  bottom: [-0.001, -1, 0],
  side: [-1, 0, 0],
  front: [0, 0, -1],
  rear: [0, 0, 1],
};
const DISTANCE = 3.27;

const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
const state = ref<"loading" | "ready" | "failed">("loading");
let stop: (() => void) | null = null;

function start(el: HTMLCanvasElement) {
  const renderer = new WebGLRenderer({ canvas: el, alpha: true, antialias: true, powerPreference: "low-power" });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 1.5));
  const scene = new Scene();
  const camera = new PerspectiveCamera(32, 1, 0.01, 100);
  const light = new DirectionalLight("#ffffff", 2.2);
  light.position.set(2, 4, 3);
  scene.add(new AmbientLight("#ffffff", 0.7), light);

  const still = window.matchMedia("(prefers-reduced-motion: reduce)");
  const controls = new OrbitControls(camera, el);
  controls.enablePan = false;
  controls.enableDamping = true;
  controls.autoRotateSpeed = 1.2;

  const look = () => {
    // By default from above, in front and to its right, so the nose points to the bottom right.
    camera.position.fromArray(props.view ? FROM[props.view] : [1.9, 1.5, -2.2]).setLength(DISTANCE);
    controls.update();
  };
  look();
  const unpinch = pinchZoom(controls, el);
  const unwatchView = watch(() => props.view, look);

  const color = new Color(paint.value[props.hull]);
  const target = new Color(color);
  // Only the nearest surface shows: its depth goes down first, unseen.
  const depth = new MeshBasicMaterial({ colorWrite: false, side: DoubleSide, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
  const body = new MeshLambertMaterial({ transparent: true, opacity: 0.42, depthWrite: false, side: DoubleSide, forceSinglePass: true });
  const wire = new LineBasicMaterial({ transparent: true, opacity: 0.32, depthWrite: false });
  const bubble = new ShaderMaterial({
    transparent: true,
    depthWrite: false,
    blending: AdditiveBlending,
    uniforms: { color: { value: new Color(paint.value.tint) }, strength: { value: 0 } },
    vertexShader: `varying float rim; void main() {
      vec4 view = modelViewMatrix * vec4(position, 1.0);
      rim = 1.0 - abs(dot(normalize(normalMatrix * normal), normalize(-view.xyz)));
      gl_Position = projectionMatrix * view; }`,
    fragmentShader: `varying float rim; uniform vec3 color; uniform float strength;
      void main() { gl_FragColor = vec4(color, pow(rim, 3.0) * strength); }`,
  });
  const shield = new Mesh(new SphereGeometry(1, 48, 32), bubble);
  shield.renderOrder = 3;
  shield.visible = false;
  scene.add(shield);

  const draco = new DRACOLoader().setWorkerLimit(1);
  draco.setDecoderPath({ js: dracoJs, wasm: dracoWasm });
  const loader = new GLTFLoader().setDRACOLoader(draco);
  let ship: Group | null = null;
  let geometries: BufferGeometry[] = [];
  let request = 0;

  let build: BuildUp | null = null;
  let since = 0;
  function endBuild() {
    build?.finish();
    build = null;
  }

  function clear() {
    endBuild();
    if (ship) scene.remove(ship);
    for (const g of geometries) g.dispose();
    ship = null;
    geometries = [];
    shield.visible = false;
  }

  async function show() {
    const mine = ++request;
    if (!ship) state.value = "loading";
    try {
      const bytes = await invoke<ArrayBuffer>("holo_model", { slug: props.slug, landed: props.landed });
      const { scene: model } = await loader.parseAsync(bytes, "");
      const meshes: Mesh[] = [];
      model.traverse((o) => {
        if (o instanceof Mesh) meshes.push(o);
      });
      if (mine !== request) {
        for (const m of meshes) m.geometry.dispose();
        return;
      }
      clear();
      for (const m of meshes) {
        geometries.push(m.geometry);
        m.material = body;
        m.renderOrder = 1;
        const under = new Mesh(m.geometry, depth);
        m.add(under);
        if (m.geometry.attributes.position.count <= EDGE_POINT_LIMIT) {
          const edges = new EdgesGeometry(m.geometry, EDGE_ANGLE);
          geometries.push(edges);
          const lines = new LineSegments(edges, wire);
          lines.renderOrder = 2;
          m.add(lines);
        }
      }
      // Every ship fills the view, whatever its size.
      const box = new Box3().setFromObject(model);
      const size = box.getSize(new Vector3());
      const scale = 2 / size.length();
      model.position.sub(box.getCenter(new Vector3()));
      ship = new Group().add(model);
      ship.scale.setScalar(scale);
      scene.add(ship);
      shield.scale.copy(size).multiplyScalar(scale * 0.72);
      shield.visible = true;
      if (!built.has(props.slug) && !still.matches) {
        since = 0;
        renderer.localClippingEnabled = true;
        build = buildUp(ship, meshes, paint.value[props.hull], getComputedStyle(el).colorScheme === "light");
        scene.add(build.root);
      }
      built.add(props.slug);
      draw();
      state.value = "ready";
    } catch (e) {
      if (mine !== request) return;
      console.error("[holo]", e);
      clear();
      state.value = "failed";
    }
  }

  const resize = new ResizeObserver(() => {
    const { clientWidth: w, clientHeight: h } = el.parentElement!;
    if (!w || !h) return;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    // A narrow panel sees as much of the ship's length as a wide one.
    camera.fov = Math.min(70, camera.aspect < 1.4 ? 32 * (1.4 / camera.aspect) : 32);
    camera.updateProjectionMatrix();
    // At once: another size empties the canvas.
    if (ship) renderer.render(scene, camera);
  });
  resize.observe(el.parentElement!);

  let onScreen = true;
  const seen = new IntersectionObserver((entries) => {
    onScreen = entries.at(-1)!.isIntersecting;
    draw();
  });
  seen.observe(el);

  let raf = 0;
  let last = 0;
  let moving = false;
  const draw = () => {
    raf ||= requestAnimationFrame(step);
  };
  /** Takes a colour on its way. Says whether it is still going. */
  const go = (from: Color, to: Color, ease: number) => {
    const far = Math.max(Math.abs(to.r - from.r), Math.abs(to.g - from.g), Math.abs(to.b - from.b)) > NEAR;
    if (far) from.lerp(to, ease);
    else from.copy(to);
    return far;
  };
  let glow = 0;
  const bubbleTarget = new Color();
  let flash = 0;
  const step = (now: number) => {
    raf = 0;
    if (!onScreen || !ship) {
      moving = false;
      return;
    }
    if (now - last < FRAME_MS - 2) return draw();
    const passed = moving ? Math.min(0.1, (now - last) / 1000) : FRAME_MS / 1000;
    last = now;
    controls.autoRotate = !!props.spin && !still.matches;
    // Tells when it moved the camera, and so asks for the next frame.
    controls.update(passed);
    const ease = 1 - Math.exp(-passed * 5);
    let more = go(color, target.set(paint.value[props.hull]), ease);
    const low = shieldLevel(props.shields);
    // Weak shields glow less, but still enough to show their colour.
    const shine = props.shields ? Math.max(props.shields * 0.55, low ? 0.35 : 0) : 0;
    if (Math.abs(shine - glow) > NEAR) {
      glow += (shine - glow) * ease;
      more = true;
    } else glow = shine;
    if (props.hit && !still.matches) flash = 1;
    else if (flash > NEAR) {
      flash *= 1 - ease;
      more = true;
    } else flash = 0;
    body.color.copy(color);
    body.emissive.copy(color).multiplyScalar(0.5 + flash * 0.5);
    wire.color.copy(color).offsetHSL(0, 0, 0.15);
    more = go(bubble.uniforms.color.value, bubbleTarget.set(low ? paint.value[low] : paint.value.tint), ease) || more;
    bubble.uniforms.strength.value = glow * (1 + flash);
    if (build) {
      // No more than a frame: the first one of a large ship would swallow the whole run.
      since += Math.min(passed, FRAME_MS / 1000);
      if (since < BUILD_SECONDS) build.update(since / BUILD_SECONDS);
      else endBuild();
      more = true;
    }
    renderer.render(scene, camera);
    if (more) draw();
    moving = !!raf;
  };
  controls.addEventListener("change", draw);
  // Turning by itself goes on once it is let go.
  controls.addEventListener("end", draw);
  still.addEventListener("change", draw);
  // The graphics driver may start anew under a game.
  el.addEventListener("webglcontextrestored", draw);
  const unwatchLooks = watch(() => [props.hull, props.shields, props.hit, props.spin, paint.value], draw);

  const unwatch = watch(() => [props.slug, props.landed] as const, ([slug], [before]) => {
    // Another ship; landing only swaps the model once the new one is there.
    if (slug !== before) clear();
    show();
  });
  show();

  return () => {
    request++;
    unwatch();
    unwatchView();
    unwatchLooks();
    still.removeEventListener("change", draw);
    cancelAnimationFrame(raf);
    resize.disconnect();
    seen.disconnect();
    clear();
    unpinch();
    controls.removeEventListener("change", draw);
    controls.dispose();
    draco.dispose();
    shield.geometry.dispose();
    for (const m of [depth, body, wire, bubble]) m.dispose();
    renderer.dispose();
    renderer.forceContextLoss();
  };
}

onMounted(() => {
  try {
    stop = start(canvas.value!);
  } catch (e) {
    console.error("[holo]", e);
    state.value = "failed";
  }
});
onUnmounted(() => stop?.());
</script>

<template>
  <div class="holo">
    <canvas v-show="state === 'ready'" ref="canvas" class="holo__canvas" role="img" :aria-label="`Hologram of the ${name}`" />
    <img v-if="state === 'failed' && image" :src="image" :alt="name" class="holo__image" />
    <LoadingCubes v-else-if="state === 'loading'">Loading the hologram…</LoadingCubes>
    <p v-else-if="state !== 'ready'" class="holo__note">No hologram of this ship.</p>
  </div>
</template>

<style scoped>
.holo { position: relative; width: 100%; height: 100%; overflow: hidden; background: radial-gradient(ellipse at 50% 55%, color-mix(in srgb, var(--color-primary) 16%, transparent), transparent 70%); }
.holo__canvas { position: absolute; inset: 0; width: 100%; height: 100%; cursor: grab; }
.holo__canvas:active { cursor: grabbing; }
.holo__image { width: 100%; height: 100%; padding: 14px; object-fit: contain; }
.holo__note { position: absolute; inset: 0; display: grid; place-content: center; margin: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
</style>
