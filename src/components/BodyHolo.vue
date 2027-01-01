<script setup lang="ts">
// The player as a hologram: the dressing room's body from Fleetyards in the
// armour the player wears, standing as it does there, drawn like the ship's
// hologram. Health colours it, and an
// injured part glows in the colour of its injury. Like the ship it draws at
// most 30 times a second, less often while it only stands there, and not at all
// while nobody can see it.
import { onMounted, onUnmounted, ref, useTemplateRef, watch } from "vue";
import LoadingCubes from "./LoadingCubes.vue";
import { invoke } from "@tauri-apps/api/core";
import {
  AmbientLight,
  AnimationMixer,
  Box3,
  BufferGeometry,
  CircleGeometry,
  Color,
  DirectionalLight,
  DoubleSide,
  Group,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  PerspectiveCamera,
  RingGeometry,
  Scene,
  Skeleton,
  Vector3,
  WebGLRenderer,
  type AnimationClip,
  type Bone,
  type Object3D,
  type SkinnedMesh,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { pinchZoom } from "../lib/pinch";
import { DRACOLoader } from "three/examples/jsm/loaders/DRACOLoader.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import dracoJs from "three/examples/jsm/libs/draco/gltf/draco_wasm_wrapper.js?url";
import dracoWasm from "three/examples/jsm/libs/draco/gltf/draco_decoder.wasm?url";
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";
import { clone as cloneSkinned } from "three/examples/jsm/utils/SkeletonUtils.js";
import type { Level } from "../lib/ship";
import { paint } from "../lib/theme";
import type { BodyPart, Injury, OutfitPiece } from "../lib/telemetry";

const props = defineProps<{ health: Level; dead: boolean; injuries: Injury[]; outfit: OutfitPiece[]; spin?: boolean }>();

const FRAME_MS = 1000 / 30;
/** While it only stands there, swaying a little. It shares the graphics card with the game. */
const CALM_MS = 1000 / 12;
/** Turning less than this from one frame to the next can't be seen, in radians. */
const SLOW = 0.002;
/** A colour this close to the one it turns into has got there. */
const NEAR = 1 / 512;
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

/** The part a bone moves; one that says nothing about it, such as a pouch's, goes with the bone it hangs from. */
function partOfBone(bone: Object3D | null): BodyPart {
  for (let b = bone; b; b = b.parent) {
    if (/^(Head|HelmetMount|Neck1)/.test(b.name)) return "head";
    if (/^Spine|^Hips$/.test(b.name)) return "torso";
    const side = b.name.startsWith("Left") ? "left" : b.name.startsWith("Right") ? "right" : null;
    if (side && /Leg|Foot|Toe|Heel|Thigh|Calf|Knee|Ankle|Achillies/.test(b.name)) return `${side}_leg`;
    if (side && /Arm|Hand|Finger|Thumb|Elbow|Delt/.test(b.name)) return `${side}_arm`;
  }
  return "torso";
}

/** The slots that belong to one part whatever bones they hang from. */
const SLOT_PARTS: Partial<Record<OutfitPiece["slot"], BodyPart>> = { helmet: "head", torso: "torso", backpack: "torso" };
/** From the inside out: what is worn over something may hang from it. */
const SLOTS: OutfitPiece["slot"][] = ["undersuit", "torso", "arms", "legs", "helmet", "backpack"];

/**
 * Sorts the triangles of a worn mesh by the part of the body they are on, one
 * group each, so an injury shows through the armour. The parts are left in
 * `userData.parts`, in the order of the groups.
 */
function splitByPart(mesh: SkinnedMesh, only: BodyPart | undefined) {
  const source = mesh.geometry;
  const { skinIndex, skinWeight, position } = source.attributes;
  const boneParts = mesh.skeleton.bones.map((b) => only ?? partOfBone(b));
  const partAt = (vertex: number) => {
    let most = 0;
    for (let i = 1; i < 4; i++) if (skinWeight.getComponent(vertex, i) > skinWeight.getComponent(vertex, most)) most = i;
    return boneParts[skinIndex.getComponent(vertex, most)];
  };
  const corners = new Map<BodyPart, number[]>();
  const count = source.index?.count ?? position.count;
  const vertex = (i: number) => source.index?.getX(i) ?? i;
  for (let i = 0; i + 2 < count; i += 3) {
    const triangle = [vertex(i), vertex(i + 1), vertex(i + 2)];
    const part = partAt(triangle[0]);
    if (!corners.has(part)) corners.set(part, []);
    corners.get(part)!.push(...triangle);
  }
  const geometry = new BufferGeometry();
  for (const [name, attribute] of Object.entries(source.attributes)) geometry.setAttribute(name, attribute);
  geometry.setIndex([...corners.values()].flat());
  let start = 0;
  [...corners.values()].forEach((list, i) => {
    geometry.addGroup(start, list.length, i);
    start += list.length;
  });
  mesh.geometry = geometry;
  mesh.userData.parts = [...corners.keys()];
}

function skinnedMeshes(root: Object3D) {
  const meshes: SkinnedMesh[] = [];
  root.traverse((o) => {
    if ((o as SkinnedMesh).isSkinnedMesh) meshes.push(o as SkinnedMesh);
  });
  return meshes;
}

/**
 * Binds a piece's meshes to the body's bones in place of its own copies, so one
 * pose moves both. Bones only the piece has, such as a pouch's, move over to the
 * body's bone they hang from, and are given back to be removed with the piece.
 */
function bindToBody(piece: Object3D, bones: Map<string, Bone>) {
  const grafted: Bone[] = [];
  const own = new Map<string, Bone>();
  const resolve = (bone: Bone): Bone | null => {
    const known = bones.get(bone.name) ?? own.get(bone.name);
    if (known) return known;
    const anchor = (bone.parent as Bone | null)?.isBone ? resolve(bone.parent as Bone) : null;
    if (!anchor) return null;
    anchor.add(bone);
    grafted.push(bone);
    bone.traverse((b) => own.set(b.name, b as Bone));
    return bone;
  };
  const meshes = skinnedMeshes(piece).filter((mesh) => {
    const mapped = mesh.skeleton.bones.map(resolve);
    if (mapped.includes(null)) return false;
    mesh.bind(new Skeleton(mapped as Bone[], mesh.skeleton.boneInverses), mesh.bindMatrix);
    // Posed, it isn't where its bounds say.
    mesh.frustumCulled = false;
    return true;
  });
  return { meshes, grafted };
}

// Downloaded and parsed once, for every time the panel opens. The body is
// Draco-compressed, like the ships.
const draco = new DRACOLoader().setWorkerLimit(1);
draco.setDecoderPath({ js: dracoJs, wasm: dracoWasm });
// The armour is compressed with meshopt.
const loader = new GLTFLoader().setDRACOLoader(draco).setMeshoptDecoder(MeshoptDecoder);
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

const pieces = new Map<string, Promise<Object3D>>();
function loadPiece(slug: string, slot: OutfitPiece["slot"]) {
  let piece = pieces.get(slug);
  if (!piece) {
    piece = invoke<ArrayBuffer>("holo_piece", { slug })
      .then((b) => loader.parseAsync(b, ""))
      .then((g) => {
        for (const mesh of skinnedMeshes(g.scene)) splitByPart(mesh, SLOT_PARTS[slot]);
        return g.scene;
      });
    piece.catch(() => pieces.delete(slug));
    pieces.set(slug, piece);
  }
  return piece;
}

/** The models of what is worn. What Fleetyards doesn't have is left out. */
async function loadOutfit(outfit: OutfitPiece[]) {
  if (!outfit.length) return [];
  const worn = [...outfit].sort((a, b) => SLOTS.indexOf(a.slot) - SLOTS.indexOf(b.slot));
  const slugs = await invoke<(string | null)[]>("holo_outfit", { classNames: worn.map((p) => p.className) });
  const loaded = await Promise.all(
    worn.map(async ({ slot, className }, i) => {
      try {
        if (!slugs[i]) throw new Error("not in the item data");
        return { slot, scene: await loadPiece(slugs[i], slot) };
      } catch (e) {
        console.warn("[body] no hologram of", className, e);
        return null;
      }
    }),
  );
  return loaded.filter((p) => p !== null);
}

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
  let unpinch = () => {};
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
      l = { surface, wire, color: new Color(paint.value[""]), target: new Color() };
      looks.set(part, l);
    }
    return l;
  };

  // The pad it stands on.
  const pad = new Mesh(new CircleGeometry(0.42, 48), new MeshBasicMaterial({ transparent: true, opacity: 0.12, depthWrite: false }));
  const ring = new Mesh(new RingGeometry(0.42, 0.44, 64), new MeshBasicMaterial({ transparent: true, opacity: 0.45, depthWrite: false, side: DoubleSide }));
  for (const m of [pad, ring]) {
    m.rotation.x = -Math.PI / 2;
    disposables.push(m.geometry, m.material as MeshBasicMaterial);
    scene.add(m);
  }

  let mixer: AnimationMixer | null = null;
  let cancelled = false;

  // Copies on the same bones: only the nearest surface shows, and the wire on top.
  const layers = (m: SkinnedMesh, surface: Mesh["material"], wire: Mesh["material"]) => {
    m.material = surface;
    m.renderOrder = 1;
    return ([[depth, 0], [wire, 2]] as const).map(([material, order]) => {
      const layer = m.clone();
      layer.material = material;
      layer.renderOrder = order;
      return layer;
    });
  };

  // The body, once it is there, and what it wears.
  let figure: { model: Object3D; bones: Map<string, Bone>; skin: { mesh: Mesh; part: BodyPart }[] } | null = null;
  let undress = () => {};
  let dressing = 0;
  const dress = async () => {
    const turn = ++dressing;
    if (!figure) return;
    const worn = await loadOutfit(props.outfit).catch((e) => {
      console.warn("[body] no armour", e);
      return [];
    });
    // Changed again in the meantime.
    if (cancelled || turn !== dressing) return;
    undress();
    const { model, bones, skin } = figure;
    const armour = new Group();
    const grafts: Bone[] = [];
    const skeletons: Skeleton[] = [];
    let suited = false;
    for (const { slot, scene: source } of worn) {
      const { meshes, grafted } = bindToBody(cloneSkinned(source), bones);
      grafts.push(...grafted);
      if (slot === "undersuit") suited = meshes.length > 0;
      for (const m of meshes) {
        const parts = (m.userData.parts as BodyPart[]).map(look);
        skeletons.push(m.skeleton);
        armour.add(m, ...layers(m, parts.map((l) => l.surface), parts.map((l) => l.wire)));
      }
    }
    model.add(armour);
    // An undersuit covers all but the head, and would let the skin poke through.
    for (const { mesh, part } of skin) mesh.visible = !suited || part === "head";
    undress = () => {
      armour.removeFromParent();
      for (const bone of grafts) bone.removeFromParent();
      for (const skeleton of skeletons) skeleton.dispose();
    };
  };
  const stopWatching = watch(() => props.outfit.map((p) => `${p.slot}:${p.className}`).join(), dress);

  loadBody()
    .then(([source, clips]) => {
      if (cancelled) return;
      // A copy with its own bones; the geometry stays shared with the cached body.
      const model = cloneSkinned(source);
      const bones = new Map<string, Bone>();
      model.traverse((o) => {
        if ((o as Bone).isBone) bones.set(o.name, o as Bone);
      });
      const skin: { mesh: Mesh; part: BodyPart }[] = [];
      for (const m of skinnedMeshes(model)) {
        const part = partOf(m);
        const l = look(part);
        const copies = layers(m, l.surface, l.wire);
        m.parent!.add(...copies);
        skin.push(...[m, ...copies].map((mesh) => ({ mesh, part })));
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
      unpinch = pinchZoom(controls, el);
      figure = { model, bones, skin };
      // Shown in its armour at once, or without when that can't be loaded.
      return dress().then(() => {
        if (!cancelled) state.value = "ready";
      });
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
    // At once: another size empties the canvas.
    if (state.value === "ready") renderer.render(scene, camera);
  });
  resize.observe(el.parentElement!);

  let onScreen = true;
  const seen = new IntersectionObserver((entries) => (onScreen = entries.at(-1)!.isIntersecting));
  seen.observe(el);

  let raf = 0;
  let last = 0;
  /** Something moves besides the figure itself: it is turned, throbs or changes colour. */
  let busy = true;
  const from = new Vector3();
  controls.addEventListener("change", () => (busy = true));
  const step = (now: number) => {
    raf = requestAnimationFrame(step);
    if (!onScreen || state.value !== "ready" || now - last < (busy ? FRAME_MS : CALM_MS) - 2) return;
    const passed = Math.min(0.1, (now - last) / 1000);
    last = now;
    controls.autoRotate = !!props.spin && !still.matches;
    from.copy(camera.position);
    controls.update(passed);
    // Let go, it swings on for seconds, ever slower.
    busy = from.distanceTo(camera.position) > SLOW * controls.getDistance();
    mixer?.update(passed);
    const ease = 1 - Math.exp(-passed * 5);
    // Injuries throb, about once a second.
    pad.material.color.set(paint.value[""]);
    ring.material.color.set(paint.value.tint);
    const throb = still.matches ? 0.6 : 0.5 + 0.5 * Math.sin(now / 160);
    for (const [part, l] of looks) {
      const hurt = injuryLevel(props.injuries.find((i) => i.part === part));
      const { r, g, b } = l.target.set(paint.value[props.dead ? "bad" : (hurt ?? props.health)]);
      if (Math.max(Math.abs(r - l.color.r), Math.abs(g - l.color.g), Math.abs(b - l.color.b)) > NEAR) {
        l.color.lerp(l.target, ease);
        busy = true;
      } else l.color.copy(l.target);
      if (hurt && !props.dead && !still.matches) busy = true;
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
    stopWatching();
    undress();
    cancelAnimationFrame(raf);
    resize.disconnect();
    seen.disconnect();
    mixer?.stopAllAction();
    unpinch();
    controls.dispose();
    // The geometry of the body and the armour stays with the cached copies, for the next time.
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
    <LoadingCubes v-if="state === 'loading'">Loading the hologram…</LoadingCubes>
    <p v-else-if="state !== 'ready'" class="holo__note">No hologram: Fleetyards can't be reached.</p>
  </div>
</template>

<style scoped>
.holo { position: relative; width: 100%; height: 100%; overflow: hidden; background: radial-gradient(ellipse at 50% 60%, color-mix(in srgb, var(--color-primary) 16%, transparent), transparent 70%); }
.holo__canvas { position: absolute; inset: 0; width: 100%; height: 100%; cursor: grab; }
.holo__canvas:active { cursor: grabbing; }
.holo__note { position: absolute; inset: 0; display: grid; place-content: center; margin: 0; font-size: 0.8125rem; color: var(--color-text-dim); }
</style>
