// Draws a packed ship and lets the player move its crates. It shares the graphics card with
// the game, so it only draws when something changed.
import {
  ACESFilmicToneMapping,
  AmbientLight,
  Box3,
  BoxGeometry,
  BufferGeometry,
  Color,
  DirectionalLight,
  EdgesGeometry,
  Float32BufferAttribute,
  Group,
  LineBasicMaterial,
  LineSegments,
  Mesh,
  MeshBasicMaterial,
  PerspectiveCamera,
  Plane,
  PMREMGenerator,
  Raycaster,
  Scene,
  Vector2,
  Vector3,
  WebGLRenderer,
  type Ray,
  type Texture,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import { batches, type Batches } from "./batches";
import { SCU_UNIT } from "./containers";
import { boxOf, glide, kindOf, stand, type Stand } from "./glide";
import type { Model } from "./models";
import { aim, canLift, lift, spotBox, type Crate, type Hold, type Lifted, type Packed, type Target } from "./pack";

export interface GridScene {
  /** `modelOf`: what a crate looks like, or null for a plain box. Without it the crates still wait for that. */
  show(packed: Packed, colours: string[], line: string, modelOf: ((crate: Crate) => Model | null) | null): void;
  arrange(on: boolean): void;
  /** Turns the crate in the air; false if there is none. */
  turn(): boolean;
  lookFromStart(): void;
  dispose(): void;
}

/** `moved`: a crate was let go where it fits. */
export function gridScene(canvas: HTMLCanvasElement, moved: (lifted: Lifted, target: Target) => void): GridScene {
  const box = canvas.parentElement!;
  const renderer = new WebGLRenderer({ canvas, alpha: true, antialias: true, powerPreference: "low-power" });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 1.5));
  // For the crates' models only: everything else has its colours from the page.
  renderer.toneMapping = ACESFilmicToneMapping;
  const scene = new Scene();
  const camera = new PerspectiveCamera(32, 1, 0.1, 2000);
  const light = new DirectionalLight("#ffffff", 1.8);
  light.position.set(-3, 6, 4);
  const around = new AmbientLight("#ffffff", 1.3);
  scene.add(around, light);
  let room: Texture | null = null;
  function environment() {
    if (room) return room;
    const generator = new PMREMGenerator(renderer);
    const from = new RoomEnvironment();
    room = generator.fromScene(from, 0.04).texture;
    from.dispose();
    generator.dispose();
    return room;
  }
  const controls = new OrbitControls(camera, canvas);

  let frame = 0;
  let last = 0;
  const draw = () => {
    frame ||= requestAnimationFrame((now) => {
      frame = 0;
      // No more than a slow frame: the first one after a pause would swallow the whole way.
      const seconds = Math.min(now - last, 1000 / 30) / 1000;
      last = now;
      if (stands.some((s) => s.from)) {
        time += seconds;
        for (const s of stands) glide(s, time);
        cargo?.place();
        draw();
      }
      renderer.render(scene, camera);
    });
  };
  controls.addEventListener("change", draw);

  // ---- Crates on their way to another place ----
  const still = window.matchMedia("(prefers-reduced-motion: reduce)");
  let stands: Stand[] = [];
  let colours: string[] = [];
  let cargo: Batches | null = null;
  /** Of the crates, in seconds: it only goes on while they move. */
  let time = 0;

  let packed: Packed = { holds: [], left: [] };
  let groups: Group[] = [];
  let trash: { dispose(): void }[] = [];
  let shape = "";
  let arranging = false;
  let lifted: Lifted | null = null;
  let target: Target | null = null;
  let over: { hold: number; cell: { x: number; y: number } } | null = null;

  const unit = new BoxGeometry(1, 1, 1);
  const ghost = new Mesh(unit, new MeshBasicMaterial({ transparent: true, opacity: 0.5, depthWrite: false, toneMapped: false }));
  ghost.renderOrder = 2;
  const FITS = new Color("#4caf50");
  const BLOCKED = new Color("#f44336");
  const HOVER = new Color("#92bce0");

  function clear() {
    ghost.removeFromParent();
    for (const g of groups) scene.remove(g);
    for (const t of trash) t.dispose();
    cargo?.group.removeFromParent();
    cargo?.dispose();
    cargo = null;
    groups = [];
    trash = [];
  }

  const edges = new EdgesGeometry(unit);
  const corners = edges.getAttribute("position").array;
  edges.dispose();

  function outline(boxes: { centre: number[]; size: number[] }[], material: LineBasicMaterial) {
    const points = new Float32Array(corners.length * boxes.length);
    boxes.forEach(({ centre, size }, n) => corners.forEach((v, i) => (points[n * corners.length + i] = v * size[i % 3] + centre[i % 3])));
    const geometry = new BufferGeometry().setAttribute("position", new Float32BufferAttribute(points, 3));
    trash.push(geometry, material);
    return new LineSegments(geometry, material);
  }

  function drawHold(hold: Hold, line: string): Group {
    const group = new Group();
    group.position.fromArray(hold.centre);
    group.quaternion.fromArray(hold.rotation);
    const { x, y, z } = hold.dimensions;
    group.add(outline([{ centre: [0, 0, 0], size: [x, z, y] }], new LineBasicMaterial({ color: line, toneMapped: false })));
    const floor: { centre: number[]; size: number[] }[] = [];
    for (let i = 0; i < hold.grid.gridX; i++) for (let j = 0; j < hold.grid.gridY; j++) floor.push(spotFloor(hold, i, j));
    group.add(outline(floor, new LineBasicMaterial({ color: line, transparent: true, opacity: 0.25, toneMapped: false })));
    return group;
  }
  const spotFloor = (hold: Hold, i: number, j: number) => {
    const { centre, size } = spotBox({ x: i, y: j, z: 0, cx: 1, cy: 1, cz: 1 }, hold.dimensions);
    return { centre: [centre[0], centre[1] - size[1] / 2, centre[2]], size: [size[0], 0, size[2]] };
  };

  function lookFromStart() {
    const bounds = new Box3();
    for (const g of groups) bounds.expandByObject(g);
    if (bounds.isEmpty()) return;
    const middle = bounds.getCenter(new Vector3());
    const reach = bounds.getSize(new Vector3()).length();
    const narrow = Math.max(1, 1.2 / camera.aspect);
    controls.target.copy(middle);
    controls.minDistance = reach * 0.3;
    controls.maxDistance = reach * 4 * narrow;
    camera.position.copy(middle).add(new Vector3(-0.55, 0.5, 0.7).setLength(Math.max(reach * 1.3, 5) * narrow));
    controls.update();
    draw();
  }

  // ---- Moving crates ---------------------------------------------------------
  const caster = new Raycaster();
  function rayAt(e: PointerEvent): Ray {
    const r = canvas.getBoundingClientRect();
    caster.setFromCamera(new Vector2(((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2), camera);
    return caster.ray;
  }
  const inHold = (ray: Ray, i: number) => {
    groups[i].updateWorldMatrix(true, false);
    return ray.clone().applyMatrix4(groups[i].matrixWorld.clone().invert());
  };
  const distance = (ray: Ray, i: number, at: Vector3) => at.clone().applyMatrix4(groups[i].matrixWorld).distanceTo(ray.origin);

  /** The nearest crate, if it can be picked up: not one behind it. */
  function crateAt(ray: Ray): { hold: number; crate: Crate } | null {
    let nearest: { hold: number; crate: Crate; far: number } | null = null;
    packed.holds.forEach((hold, i) => {
      const local = inHold(ray, i);
      for (const crate of hold.crates) {
        const { centre, size } = spotBox(crate.spot, hold.dimensions);
        const hit = local.intersectBox(new Box3().setFromCenterAndSize(new Vector3(...centre), new Vector3(...size)), new Vector3());
        if (!hit) continue;
        const far = distance(ray, i, hit);
        if (!nearest || far < nearest.far) nearest = { hold: i, crate, far };
      }
    });
    const found = nearest as { hold: number; crate: Crate; far: number } | null;
    return found && canLift(packed.holds[found.hold], found.crate) ? found : null;
  }

  function columnHeight({ grid: { gridX, gridY, gridZ, occupied } }: Hold, x: number, y: number) {
    for (let z = gridZ - 1; z >= 0; z--) if (occupied[x + y * gridX + z * gridX * gridY]) return z + 1;
    return 0;
  }

  /** Where the pointer meets the top of what stands in a hold, in cells. */
  function cellAt(ray: Ray, i: number): { cell: { x: number; y: number }; far: number } | null {
    const hold = packed.holds[i];
    const local = inHold(ray, i);
    const { x: length, y: width, z: height } = hold.dimensions;
    for (let level = hold.grid.gridZ; level >= 0; level--) {
      const hit = local.intersectPlane(new Plane(new Vector3(0, 1, 0), height / 2 - level * SCU_UNIT), new Vector3());
      if (!hit) continue;
      const cell = { x: (hit.x + length / 2) / SCU_UNIT, y: (hit.z + width / 2) / SCU_UNIT };
      const inside = cell.x >= 0 && cell.y >= 0 && cell.x < hold.grid.gridX && cell.y < hold.grid.gridY;
      if (level === 0 || (inside && columnHeight(hold, Math.floor(cell.x), Math.floor(cell.y)) === level)) return { cell, far: distance(ray, i, hit) };
    }
    return null;
  }

  function mark(hold: number, spot: Crate["spot"], colour: Color) {
    const { centre, size } = spotBox(spot, packed.holds[hold].dimensions);
    ghost.position.fromArray(centre);
    ghost.scale.set(size[0] + 0.04, size[1] + 0.04, size[2] + 0.04);
    ghost.material.color.copy(colour);
    groups[hold].add(ghost);
    draw();
  }
  function unmark() {
    if (!ghost.parent) return;
    ghost.removeFromParent();
    draw();
  }

  function takeAim() {
    if (!lifted || !over) return;
    target = aim(packed, lifted, over.hold, over.cell);
    mark(target.hold, target.spot, target.fits ? FITS : BLOCKED);
  }
  function letGo() {
    lifted = target = over = null;
    controls.enabled = true;
    unmark();
  }

  const onDown = (e: PointerEvent) => {
    if (!arranging || lifted || e.button > 0) return;
    const found = crateAt(rayAt(e));
    if (!found) return;
    // Ahead of the controls, which would turn the view instead.
    e.stopImmediatePropagation();
    controls.enabled = false;
    lifted = lift(found.hold, found.crate);
    canvas.setPointerCapture(e.pointerId);
    onMove(e);
  };
  const onMove = (e: PointerEvent) => {
    if (!arranging) return;
    const ray = rayAt(e);
    if (!lifted) {
      const found = e.buttons ? null : crateAt(ray);
      canvas.style.cursor = found ? "grab" : "";
      if (found) mark(found.hold, found.crate.spot, HOVER);
      else unmark();
      return;
    }
    let best: { hold: number; cell: { x: number; y: number }; far: number } | null = null;
    packed.holds.forEach((hold, i) => {
      const found = cellAt(ray, i);
      if (!found || found.cell.x < 0 || found.cell.y < 0 || found.cell.x > hold.grid.gridX || found.cell.y > hold.grid.gridY) return;
      if (!best || found.far < best.far) best = { hold: i, ...found };
    });
    // Beside every hold, the crate stays at the edge of the last one.
    const last = over?.hold ?? lifted.from;
    const at = (best as { hold: number; cell: { x: number; y: number } } | null) ?? (() => {
      const found = cellAt(ray, last);
      return found && { hold: last, cell: found.cell };
    })();
    if (at) {
      over = at;
      takeAim();
    }
  };
  const onUp = () => {
    if (!lifted) return;
    const [what, where] = [lifted, target];
    letGo();
    if (!where?.fits) return;
    // It is let go there: only the others have a way to go.
    const from = boxOf(packed.holds[what.from], what.crate.spot);
    const kind = kindOf(what.crate, colours);
    const it = stands.find((s) => s.hold === what.from && s.kind === kind && s.to.centre.distanceTo(from.centre) < 0.01);
    if (it) {
      const to = boxOf(packed.holds[where.hold], where.spot);
      Object.assign(it, { hold: where.hold, to, now: boxOf(packed.holds[where.hold], where.spot), from: null, seen: 1 });
    }
    moved(what, where);
  };
  canvas.addEventListener("pointerdown", onDown, { capture: true });
  canvas.addEventListener("pointermove", onMove);
  canvas.addEventListener("pointerup", onUp);
  canvas.addEventListener("pointercancel", letGo);
  canvas.addEventListener("pointerleave", () => lifted || unmark());

  const resize = new ResizeObserver(() => {
    const { clientWidth: w, clientHeight: h } = box;
    if (!w || !h) return;
    const first = !canvas.style.width;
    renderer.setSize(w, h);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    if (first) lookFromStart();
    draw();
  });
  resize.observe(box);

  return {
    show(next, paints, line, modelOf) {
      letGo();
      clear();
      packed = next;
      colours = paints;
      const now = next.holds.map((h) => h.grid.key).join("\n");
      groups = next.holds.map((h) => drawHold(h, line));
      if (groups.length) scene.add(...groups);
      stands = modelOf ? stand(next, colours, now === shape ? stands : [], !still.matches, time) : [];
      if (stands.length) {
        cargo = batches(stands, next.holds, colours, (s) => modelOf!(s.crate), environment);
        // The models have the light of their room as well.
        const some = stands.some((s) => modelOf!(s.crate));
        around.intensity = some ? 0.4 : 1.3;
        light.intensity = some ? 0.8 : 1.8;
        scene.add(cargo.group);
      }
      // The view stays while only the cargo changes.
      if (now !== shape) {
        shape = now;
        lookFromStart();
      }
      draw();
    },
    arrange(on) {
      arranging = on;
      canvas.style.cursor = "";
      letGo();
    },
    turn() {
      if (!lifted) return false;
      lifted.rotated = !lifted.rotated;
      takeAim();
      return true;
    },
    lookFromStart,
    dispose() {
      cancelAnimationFrame(frame);
      resize.disconnect();
      clear();
      controls.dispose();
      unit.dispose();
      ghost.material.dispose();
      room?.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
    },
  };
}
