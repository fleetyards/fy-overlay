// Draws the crates: all that look the same at once, each with an outline in the colour of its
// goods. As on fleetyards.net (GPLv3, fleetyards/fleetyards), one that drops in fades in.
import { BoxGeometry, BufferGeometry, Color, DynamicDrawUsage, EdgesGeometry, Float32BufferAttribute, Group, InstancedBufferAttribute, InstancedMesh, LineBasicMaterial, LineSegments, Matrix4, MeshLambertMaterial, Quaternion, Vector3, type Material, type Texture } from "three";
import type { Stand } from "./glide";
import { fit, type Model } from "./models";
import type { Hold } from "./pack";

const SOLID = 0.88;
/** Between two boxes that touch, in metres. */
const GAP = 0.06;

/** Each of its instances has an opacity of its own. */
function fading(material: Material): Material {
  const copy = material.clone();
  copy.transparent = true;
  copy.onBeforeCompile = (shader) => {
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", "#include <common>\nattribute float seen;\nvarying float vSeen;")
      .replace("#include <begin_vertex>", "#include <begin_vertex>\nvSeen = seen;");
    shader.fragmentShader = shader.fragmentShader
      .replace("#include <common>", "#include <common>\nvarying float vSeen;")
      .replace("#include <opaque_fragment>", "diffuseColor.a *= vSeen;\n#include <opaque_fragment>");
  };
  copy.customProgramCacheKey = () => "seen";
  return copy;
}

const unit = new BoxGeometry(1, 1, 1);
const edges = new EdgesGeometry(unit);
const CORNERS = edges.getAttribute("position").array;
edges.dispose();
const POINTS = CORNERS.length / 3;

export interface Batches {
  group: Group;
  /** Puts every crate where it is now. */
  place(): void;
  dispose(): void;
}

export function batches(stands: Stand[], holds: Hold[], colours: string[], modelOf: (s: Stand) => Model | null, environment: () => Texture): Batches {
  const group = new Group();
  const trash: { dispose(): void }[] = [];
  const turns = holds.map((h) => new Matrix4().compose(new Vector3(...h.centre), new Quaternion(...h.rotation), new Vector3(1, 1, 1)));

  const kinds = new Map<Model | null, number[]>();
  stands.forEach((s, i) => {
    const model = modelOf(s);
    kinds.set(model, [...(kinds.get(model) ?? []), i]);
  });

  const local = new Matrix4();
  const numbers = (count: number, size: number) => new InstancedBufferAttribute(new Float32Array(count * size), size).setUsage(DynamicDrawUsage);
  const draws = [...kinds].map(([model, members]) => {
    const [solid, faint, seen] = [numbers(members.length, 16), numbers(members.length, 16), numbers(members.length, 1)];
    const make = (geometry: BufferGeometry, material: Material, at: InstancedBufferAttribute) => {
      const mesh = new InstancedMesh(geometry, material, members.length);
      mesh.instanceMatrix = at;
      // On their way they leave the space they were measured in.
      mesh.frustumCulled = false;
      trash.push(mesh);
      group.add(mesh);
      return mesh;
    };
    const still: InstancedMesh[] = [];
    const arriving: InstancedMesh[] = [];
    if (model) {
      for (const { geometry, material } of model.parts) {
        // Its metal would be black without a room to reflect.
        Object.assign(material, { envMap: environment() });
        // The same points, with the instances of this drawing.
        const mine = new BufferGeometry();
        mine.index = geometry.index;
        Object.assign(mine.attributes, geometry.attributes);
        mine.setAttribute("seen", seen);
        const soft = fading(material);
        trash.push(mine, soft);
        still.push(make(geometry, material, solid));
        arriving.push(make(mine, soft, faint));
      }
    } else {
      const box = unit.clone().setAttribute("seen", seen);
      const plain = new MeshLambertMaterial({ transparent: true, opacity: SOLID, toneMapped: false });
      const soft = fading(plain);
      trash.push(box, plain, soft);
      for (const [meshes, geometry, material, at] of [[still, unit, plain, solid], [arriving, box, soft, faint]] as const) {
        const mesh = make(geometry, material, at);
        mesh.instanceColor = numbers(members.length, 3);
        meshes.push(mesh);
      }
    }
    return { model, members, solid, faint, seen, still, arriving };
  });

  // ---- The outlines ----
  const points = new Float32BufferAttribute(stands.length * POINTS * 3, 3).setUsage(DynamicDrawUsage);
  const tints = new Float32BufferAttribute(stands.length * POINTS * 4, 4).setUsage(DynamicDrawUsage);
  const lines = new LineSegments(new BufferGeometry().setAttribute("position", points).setAttribute("color", tints), new LineBasicMaterial({ vertexColors: true, transparent: true, toneMapped: false }));
  lines.frustumCulled = false;
  trash.push(lines.geometry, lines.material);
  group.add(lines);
  const paints = stands.map((s) => new Color(colours[s.crate.goods]));
  const corner = new Vector3();
  const UP = new Vector3(0, 1, 0);
  function trace(i: number, model: Model | null) {
    const { now, hold, seen } = stands[i];
    const { r, g, b } = paints[i];
    for (let p = 0; p < POINTS; p++) {
      corner.fromArray(CORNERS, p * 3).multiply(now.size).applyAxisAngle(UP, now.yaw).add(now.centre).applyMatrix4(turns[hold]);
      points.setXYZ(i * POINTS + p, corner.x, corner.y, corner.z);
      if (model) tints.setXYZW(i * POINTS + p, r, g, b, 0.9 * seen);
      else tints.setXYZW(i * POINTS + p, 0, 0, 0, 0.55 * seen);
    }
  }

  function place() {
    for (const { model, members, solid, faint, seen, still, arriving } of draws) {
      let [there, coming] = [0, 0];
      for (const i of members) {
        const s = stands[i];
        trace(i, model);
        if (!s.seen) continue;
        if (model) fit(model, s.now, local);
        else {
          const { x, y, z } = s.now.size;
          local.makeRotationAxis(UP, s.now.yaw).scale(corner.set(Math.max(0.001, x - GAP), Math.max(0.001, y - GAP), Math.max(0.001, z - GAP))).setPosition(s.now.centre);
        }
        local.premultiply(turns[s.hold]);
        const full = s.seen === 1;
        const [at, nth] = full ? [solid, there++] : [faint, coming++];
        local.toArray(at.array, nth * 16);
        if (!full) seen.array[nth] = s.seen;
        if (!model) paints[i].toArray((full ? still : arriving)[0].instanceColor!.array, nth * 3);
      }
      for (const a of [solid, faint, seen]) a.needsUpdate = true;
      for (const [meshes, count] of [[still, there], [arriving, coming]] as const) {
        for (const mesh of meshes) {
          mesh.count = count;
          mesh.visible = count > 0;
          if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
        }
      }
    }
    points.needsUpdate = tints.needsUpdate = true;
  }
  place();

  return { group, place, dispose: () => trash.forEach((t) => t.dispose()) };
}
