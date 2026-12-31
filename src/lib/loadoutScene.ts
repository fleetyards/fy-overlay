// Draws a ship with its loadout, in the look of the holograms on fleetyards.net (GPLv3,
// fleetyards/fleetyards): the hull as a see-through mesh, the parts in it in the colours of
// what they are. It shares the graphics card with the game, so it only draws when something changed.
import { invoke } from "@tauri-apps/api/core";
import {
  ACESFilmicToneMapping,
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
  Raycaster,
  Scene,
  Triangle,
  Vector2,
  Vector3,
  WebGLRenderer,
  type BufferGeometry,
  type Material,
  type Object3D,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import dracoJs from "three/examples/jsm/libs/draco/gltf/draco_wasm_wrapper.js?url";
import dracoWasm from "three/examples/jsm/libs/draco/gltf/draco_decoder.wasm?url";
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";
import { DRACOLoader } from "three/examples/jsm/loaders/DRACOLoader.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import type { Mount } from "./loadoutHolo";
import { BUILD_SECONDS, buildUp, type BuildUp } from "./materialize";
import { pinchZoom } from "./pinch";

// ---- The files ------------------------------------------------------------------
/** Kept while the Ship page is open: the same part sits in many slots, and in the next loadout too. */
const models = new Map<string, Promise<Group>>();
let loader: GLTFLoader | null = null;

function load(url: string): Promise<Group> {
  const known = models.get(url);
  if (known) return known;
  loader ??= new GLTFLoader().setDRACOLoader(new DRACOLoader().setWorkerLimit(2).setDecoderPath({ js: dracoJs, wasm: dracoWasm })).setMeshoptDecoder(MeshoptDecoder);
  const reader = loader;
  const found = invoke<ArrayBuffer>("holo_part", { url })
    .then((bytes) => reader.parseAsync(bytes, ""))
    .then((g) => g.scene);
  models.set(url, found);
  // Asked for again, it may work.
  found.catch(() => models.delete(url));
  return found;
}
/** The hull that was built up last: it is not again when the editor opens or closes. */
let built: string | null = null;
export function dropModels() {
  for (const model of models.values()) {
    model.then((m) => meshesIn(m).forEach(({ geometry }) => (geometry.userData.edges?.dispose(), geometry.dispose())), () => {});
  }
  models.clear();
  built = null;
}

const meshesIn = (o: Object3D) => {
  const found: Mesh[] = [];
  o.traverse((m) => m instanceof Mesh && found.push(m));
  return found;
};

/** Edges sharper than this are drawn, in degrees. */
const EDGE_ANGLE = 20;
/** Finding the edges of a larger mesh would hold up the window. */
const EDGE_POINT_LIMIT = 500_000;
function edgesOf(g: BufferGeometry): EdgesGeometry | null {
  if (g.attributes.position.count > EDGE_POINT_LIMIT) return null;
  return (g.userData.edges ??= new EdgesGeometry(g, EDGE_ANGLE));
}

/** How many surfaces lie behind one another on average. The more there are, the fainter each is drawn. */
function layersOf(meshes: Mesh[]): number {
  const box = new Box3();
  const t = new Triangle();
  let area = 0;
  for (const m of meshes) {
    m.updateWorldMatrix(true, false);
    box.expandByObject(m);
    const at = m.geometry.attributes.position;
    const index = m.geometry.index;
    const corner = (i: number) => (index ? index.getX(i) : i);
    const count = Math.floor((index?.count ?? at.count) / 3);
    const step = Math.max(1, Math.ceil(count / 100_000));
    let some = 0;
    let seen = 0;
    for (let i = 0; i < count; i += step, seen++) {
      t.setFromAttributeAndIndices(at, corner(i * 3), corner(i * 3 + 1), corner(i * 3 + 2));
      some += t.getArea();
    }
    const scale = new Vector3().setFromMatrixScale(m.matrixWorld);
    if (seen) area += ((some * count) / seen) * Math.abs(scale.x * scale.y);
  }
  const { x, y, z } = box.getSize(new Vector3());
  return Math.max(1, area / (2 * (x * y + y * z + z * x) || 1));
}

// ---- The scene --------------------------------------------------------------------
/** Where the mouse is on a part, in pixels of the stage. */
export interface Spot { path: string; x: number; y: number }
export interface LoadoutScene {
  hull(url: string): Promise<void>;
  /** Puts the parts in. False: another loadout came in between. */
  fit(mounts: Mount[]): Promise<boolean>;
  light(path: string | null): void;
  tint(colour: string): void;
  lookFromStart(): void;
  dispose(): void;
}

const MOST_PIXELS = 3_000_000;
const FRAME_MS = 1000 / 30;
const FADES_PER_SECOND = 4;
const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const AZIMUTH = (-135 * Math.PI) / 180;
const ELEVATION = (35 * Math.PI) / 180;
/** Small parts are hard to hit: this near to one counts too, in pixels. */
const NEAR = 16;
const NEAR_TOUCH = 28;

export function loadoutScene(canvas: HTMLCanvasElement, hovered: (spot: Spot | null) => void, picked: (path: string) => void): LoadoutScene {
  const stage = canvas.parentElement!;
  // Not premultiplied, as on the website: what is see-through turns out darker, so the lines stand out from the hull.
  const renderer = new WebGLRenderer({ canvas, alpha: true, premultipliedAlpha: false, antialias: true, powerPreference: "low-power" });
  renderer.toneMapping = ACESFilmicToneMapping;
  const scene = new Scene();
  const camera = new PerspectiveCamera(35, 1, 0.01, 100);
  const light = new DirectionalLight("#ffffff", 2);
  scene.add(new AmbientLight("#ffffff", 0.5), light);
  const controls = new OrbitControls(camera, canvas);
  controls.enablePan = false;
  controls.enableDamping = true;

  let gone = false;
  let frame = 0;
  let last = 0;
  const step = (now: number) => {
    frame = 0;
    if (now - last < FRAME_MS - 2) return draw();
    // No more than a frame: the first one after a pause, or of a large ship, would swallow the whole run.
    const seconds = Math.min(now - last, FRAME_MS) / 1000;
    last = now;
    const building = stepBuild(seconds);
    if (fade(seconds) || building) draw();
    // While it still swings, the next frame follows by itself: the controls say so.
    controls.update();
    light.position.copy(camera.position);
    renderer.render(scene, camera);
  };
  const draw = () => {
    if (!gone) frame ||= requestAnimationFrame(step);
  };
  controls.addEventListener("change", draw);

  // ---- Building it up ----
  let build: BuildUp | null = null;
  let since = 0;
  function endBuild() {
    build?.finish();
    build = null;
  }
  function stepBuild(seconds: number): boolean {
    if (!build) return false;
    since += seconds;
    if (since < BUILD_SECONDS) build.update(since / BUILD_SECONDS);
    else endBuild();
    return true;
  }

  // ---- The hull ----
  const see = { transparent: true, depthWrite: false, side: DoubleSide } as const;
  // Only the nearest surface shows in full: its depth goes down first, unseen.
  const depth = new MeshBasicMaterial({ colorWrite: false, side: DoubleSide, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
  const body = new MeshLambertMaterial({ ...see, opacity: 0.4, forceSinglePass: true });
  const inner = new MeshLambertMaterial({ ...see, opacity: 0.25, depthTest: false, forceSinglePass: true });
  const wire = new LineBasicMaterial({ transparent: true, opacity: 0.3, depthWrite: false });
  const glass = new MeshLambertMaterial({ ...see, color: "#1d3d59", opacity: 0.8, forceSinglePass: true });
  const materials: Material[] = [depth, body, inner, wire, glass];
  const over = (m: Mesh, material: Material, order: number) => {
    const copy = new Mesh(m.geometry, material);
    copy.renderOrder = order;
    m.add(copy);
  };
  const outline = (m: Mesh, material: Material, order: number) => {
    const edges = edgesOf(m.geometry);
    if (!edges) return;
    const lines = new LineSegments(edges, material);
    lines.renderOrder = order;
    m.add(lines);
  };
  function dressHull(o: Object3D) {
    const solid: Mesh[] = [];
    for (const m of meshesIn(o)) {
      if (/window|glass/i.test(m.name)) {
        m.material = glass;
        m.renderOrder = -1;
        continue;
      }
      solid.push(m);
      m.material = body;
      m.renderOrder = 0;
      over(m, inner, -0.5);
      over(m, depth, 0);
      outline(m, wire, 1);
    }
    return solid;
  }

  // ---- The parts ----
  /** A part's own materials, eased between its colour and the light one it has when picked out. */
  interface Look { base: Color; lit: Color; glow: number; target: number; body: MeshLambertMaterial; wire: LineBasicMaterial; shine: MeshBasicMaterial }
  /** By slot and colour. */
  const looks = new Map<string, Look>();
  function lookOf(path: string, colour: string): Look {
    const key = `${path} ${colour}`;
    let look = looks.get(key);
    if (!look) {
      const base = new Color(colour);
      look = {
        base,
        lit: base.clone().lerp(new Color("#ffffff"), 0.55),
        glow: 0,
        target: 0,
        body: new MeshLambertMaterial({ ...see, opacity: 0.8, depthTest: false, forceSinglePass: true }),
        wire: new LineBasicMaterial({ transparent: true, depthTest: false, depthWrite: false }),
        shine: new MeshBasicMaterial({ ...see, depthTest: false }),
      };
      look.shine.color.copy(look.lit);
      shade(look);
      looks.set(key, look);
    }
    return look;
  }
  function shade({ base, lit, glow, body, wire, shine }: Look) {
    const eased = glow * glow * (3 - 2 * glow);
    body.color.copy(base).lerp(lit, eased);
    body.emissive.copy(body.color).multiplyScalar(0.15);
    wire.color.copy(body.color);
    wire.opacity = 0.25 + 0.45 * eased;
    shine.opacity = 0.45 * eased;
    shine.visible = eased > 0;
  }
  const dropLook = ({ body, wire, shine }: Look) => [body, wire, shine].forEach((m) => m.dispose());
  /** Whether there is more to come. */
  function fade(seconds: number): boolean {
    let more = false;
    for (const look of looks.values()) {
      if (look.glow === look.target) continue;
      const by = seconds * FADES_PER_SECOND;
      look.glow = look.target > look.glow ? Math.min(1, look.glow + by) : Math.max(0, look.glow - by);
      shade(look);
      more ||= look.glow !== look.target;
    }
    return more;
  }
  interface Piece { mesh: Mesh; path: string; look: Look }
  let pieces: Piece[] = [];
  /** The middle of each slot's part, for those who miss it by a little. */
  let middles: { path: string; at: Vector3 }[] = [];
  let open: string | null = null;
  let under: string | null = null;
  function dressPart(o: Object3D, path: string, colour: string): Piece[] {
    const look = lookOf(path, colour);
    return meshesIn(o).map((mesh) => {
      mesh.material = look.body;
      mesh.renderOrder = 2;
      outline(mesh, look.wire, 3);
      over(mesh, look.shine, 4);
      return { mesh, path, look };
    });
  }
  const within = (path: string, slot: string | null) => !!slot && (path === slot || path.startsWith(`${slot}/`));
  function relight(atOnce = still()) {
    for (const { path, look } of pieces) {
      look.target = within(path, open) || within(path, under) ? 1 : 0;
      if (!atOnce || look.glow === look.target) continue;
      look.glow = look.target;
      shade(look);
    }
    draw();
  }

  const ship = new Group();
  scene.add(ship);
  let shell: Group | null = null;
  let fitted: Group | null = null;
  let asked = 0;

  // ---- The camera ----
  const box = new Box3();
  /** Points all over the hull, to see how much room it takes. */
  let outer: Vector3[] = [];
  let moved = false;
  let far = 0;
  function measure(meshes: Mesh[]) {
    outer = [];
    const step = Math.ceil(meshes.reduce((n, m) => n + m.geometry.attributes.position.count, 0) / 6000);
    for (const m of meshes) {
      const at = m.geometry.attributes.position;
      for (let i = 0; i < at.count; i += step) outer.push(new Vector3().fromBufferAttribute(at, i).applyMatrix4(m.matrixWorld));
    }
  }
  /** As near as the whole ship fits, from the angle of the website. */
  function frameShip() {
    if (box.isEmpty()) return;
    const middle = box.getCenter(new Vector3());
    const from = new Vector3(Math.sin(AZIMUTH) * Math.cos(ELEVATION), Math.sin(ELEVATION), Math.cos(AZIMUTH) * Math.cos(ELEVATION));
    const right = new Vector3().crossVectors(new Vector3(0, 1, 0), from).normalize();
    const up = new Vector3().crossVectors(from, right);
    const tall = Math.tan((camera.fov * Math.PI) / 360);
    far = 0;
    for (const p of outer) {
      const at = p.clone().sub(middle);
      far = Math.max(far, at.dot(from) + Math.max(Math.abs(at.dot(right)) / (tall * camera.aspect), Math.abs(at.dot(up)) / tall));
    }
    far *= 1.04;
    controls.maxDistance = Infinity;
    controls.minDistance = 0;
    controls.target.copy(middle);
    camera.position.copy(from).multiplyScalar(far).add(middle);
    camera.near = far / 100;
    camera.far = far * 10;
    camera.updateProjectionMatrix();
    controls.update();
    controls.maxDistance = far * 1.05;
    controls.minDistance = far * 0.25;
    light.target.position.copy(middle);
    light.target.updateMatrixWorld();
    draw();
  }
  controls.addEventListener("start", () => (moved = true));
  const unpinch = pinchZoom(controls, canvas);

  const resize = new ResizeObserver(() => {
    const { clientWidth: w, clientHeight: h } = stage;
    if (!w || !h) return;
    // Lines are one pixel of the canvas wide: drawn finer than the screen, they fade and the hull looks solid.
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 1.5, Math.max(1, Math.sqrt(MOST_PIXELS / (w * h)))));
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    if (!moved) frameShip();
    draw();
  });
  resize.observe(stage);

  // ---- Pointing at parts ----
  const ray = new Raycaster();
  function partAt(x: number, y: number, near: number): string | null {
    const { clientWidth: w, clientHeight: h } = stage;
    ray.setFromCamera(new Vector2((x / w) * 2 - 1, 1 - (y / h) * 2), camera);
    // The parts shine through the hull, so it is not in the way.
    const [hit] = ray.intersectObjects(pieces.map((p) => p.mesh), false);
    if (hit) return pieces.find((p) => p.mesh === hit.object)!.path;
    let best: string | null = null;
    let least = near;
    for (const m of middles) {
      const at = m.at.clone().project(camera);
      const away = Math.hypot(((at.x + 1) / 2) * w - x, ((1 - at.y) / 2) * h - y);
      if (away < least) [best, least] = [m.path, away];
    }
    return best;
  }
  const placeOf = (e: PointerEvent) => {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  let looking = 0;
  let down: { x: number; y: number } | null = null;
  function hover(path: string | null, at?: { x: number; y: number }) {
    hovered(path && at ? { path, ...at } : null);
    canvas.style.cursor = path ? "pointer" : "";
    if (path === under) return;
    under = path;
    relight();
  }
  const onMove = (e: PointerEvent) => {
    if (e.pointerType !== "mouse" || e.buttons) return hover(null);
    const at = placeOf(e);
    cancelAnimationFrame(looking);
    looking = requestAnimationFrame(() => hover(partAt(at.x, at.y, NEAR), at));
  };
  const onLeave = () => {
    cancelAnimationFrame(looking);
    down = null;
    hover(null);
  };
  const onDown = (e: PointerEvent) => (down = e.isPrimary && e.button === 0 ? placeOf(e) : null);
  const onUp = (e: PointerEvent) => {
    const at = placeOf(e);
    // One that turned the ship is no click.
    if (!down || !e.isPrimary || Math.hypot(at.x - down.x, at.y - down.y) > 6) return;
    down = null;
    const path = partAt(at.x, at.y, e.pointerType === "mouse" ? NEAR : NEAR_TOUCH);
    if (path) picked(path);
  };
  canvas.addEventListener("pointermove", onMove);
  canvas.addEventListener("pointerleave", onLeave);
  canvas.addEventListener("pointerdown", onDown);
  canvas.addEventListener("pointerup", onUp);

  return {
    async hull(url) {
      const model = (await load(url)).clone(true);
      if (gone) return;
      if (shell) ship.remove(shell);
      shell = model;
      ship.add(shell);
      const solid = dressHull(shell);
      inner.opacity = 0.25 / layersOf(solid);
      box.setFromObject(shell);
      measure(solid);
      moved = false;
      if (built !== url && !still()) {
        endBuild();
        since = 0;
        renderer.localClippingEnabled = true;
        build = buildUp(ship, solid, `#${body.color.getHexString()}`, getComputedStyle(canvas).colorScheme === "light");
        scene.add(build.root);
      }
      built = url;
      frameShip();
    },
    async fit(mounts) {
      const mine = ++asked;
      const root = new Group();
      const found: Piece[] = [];
      const waits: Promise<void>[] = [];
      const put = (parent: Group, list: Mount[], above: string) => {
        for (const m of list) {
          const at = new Group();
          at.position.fromArray(m.position);
          at.quaternion.fromArray(m.rotation);
          parent.add(at);
          const path = m.path ?? above;
          if (m.url)
            waits.push(
              load(m.url).then(
                (model) => {
                  const own = model.clone(true);
                  at.add(own);
                  if (m.hull) dressHull(own);
                  else found.push(...dressPart(own, path, m.colour ?? "#5aa8f0"));
                },
                // The others are still worth showing.
                (e) => console.error("[loadout holo]", m.path, e),
              ),
            );
          put(at, m.mounts, path);
        }
      };
      put(root, mounts, "");
      await Promise.all(waits);
      if (gone || mine !== asked) return false;
      if (fitted) ship.remove(fitted);
      fitted = root;
      ship.add(root);
      ship.updateMatrixWorld(true);
      pieces = found;
      const used = new Set(found.map((p) => p.look));
      for (const [key, look] of looks) {
        if (used.has(look)) continue;
        dropLook(look);
        looks.delete(key);
      }
      const spots = new Map<string, Box3>();
      for (const p of pieces) spots.set(p.path, (spots.get(p.path) ?? new Box3()).expandByObject(p.mesh));
      middles = [...spots].map(([path, b]) => ({ path, at: b.getCenter(new Vector3()) }));
      relight(true);
      return true;
    },
    light(path) {
      if (path === open) return;
      open = path;
      relight();
    },
    tint(colour) {
      for (const m of [body, inner, wire]) m.color.set(colour);
      body.emissive.set(colour).multiplyScalar(0.6);
      draw();
    },
    lookFromStart() {
      moved = false;
      frameShip();
    },
    dispose() {
      gone = true;
      cancelAnimationFrame(frame);
      cancelAnimationFrame(looking);
      resize.disconnect();
      canvas.removeEventListener("pointermove", onMove);
      canvas.removeEventListener("pointerleave", onLeave);
      canvas.removeEventListener("pointerdown", onDown);
      canvas.removeEventListener("pointerup", onUp);
      unpinch();
      controls.dispose();
      endBuild();
      looks.forEach(dropLook);
      for (const m of materials) m.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
    },
  };
}
