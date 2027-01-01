// The crates as they look in the game, as on fleetyards.net (GPLv3, fleetyards/fleetyards).
import { invoke } from "@tauri-apps/api/core";
import { Box3, Matrix4, Mesh, Vector3, type BufferGeometry, type Material, type MeshStandardMaterial, type Object3D } from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { gltf } from "../gltf";
import type { Box } from "./glide";

/** Where a crate's model is. */
export interface Look {
  url: string;
  /** What it is hauled in. */
  frame?: string;
  /** A thing keeps its shape; a container fills its place. */
  thing?: boolean;
}

/** Centred on the origin, its length along X. */
export interface Model {
  parts: { geometry: BufferGeometry; material: Material }[];
  size: Vector3;
  thing?: boolean;
}

interface Container { key: string; size: number; default: boolean; commodities: string[]; model: string }

let containers: Promise<Container[]> | null = null;
/** What a commodity is hauled in, or what most are in that size. */
export async function containerLooks(): Promise<(size: number, commodity?: string) => Look | undefined> {
  containers ??= invoke<Container[]>("cargo_containers");
  // Asked for again, it may work.
  containers.catch(() => (containers = null));
  const plain = new Map<number, Look>();
  const own = new Map<string, Look>();
  for (const c of await containers) {
    const look = { url: c.model };
    if (c.default || !plain.has(c.size)) plain.set(c.size, look);
    for (const slug of c.commodities) own.set(`${c.size} ${slug}`, look);
  }
  return (size, commodity) => own.get(`${size} ${commodity}`) ?? plain.get(size);
}

function prepare(scene: Object3D): Omit<Model, "thing"> {
  scene.updateMatrixWorld(true);
  const byMaterial = new Map<Material, BufferGeometry[]>();
  scene.traverse((o) => {
    if (!(o instanceof Mesh)) return;
    const geometry = o.geometry.clone().applyMatrix4(o.matrixWorld);
    byMaterial.set(o.material, [...(byMaterial.get(o.material) ?? []), geometry]);
  });
  const bounds = new Box3().setFromObject(scene);
  const centre = bounds.getCenter(new Vector3());
  const size = bounds.getSize(new Vector3());
  const turned = size.z > size.x;
  if (turned) [size.x, size.z] = [size.z, size.x];
  const parts = [...byMaterial].map(([material, all]) => {
    const geometry = (all.length > 1 && mergeGeometries(all)) || all[0];
    geometry.translate(-centre.x, -centre.y, -centre.z);
    if (turned) geometry.rotateY(Math.PI / 2);
    // A label on a crate neither hides what is behind it nor fights with the side it is on.
    if (material.transparent) Object.assign(material, { depthWrite: false, polygonOffset: true, polygonOffsetFactor: -1 });
    return { geometry, material };
  });
  return { parts, size };
}

async function read(url: string): Promise<Object3D> {
  const bytes = await invoke<ArrayBuffer>("holo_part", { url });
  return (await gltf().parseAsync(bytes, "")).scene;
}

/** Kept while the Ship page is open. One that can't be loaded is null, and drawn as a plain box. */
const models = new Map<string, Model | null>();
const loading = new Map<string, Promise<void>>();

/** Undefined until it is known. */
export const modelOf = (look: Look) => models.get(look.url);

export function loadModel(look: Look): Promise<void> {
  const known = loading.get(look.url);
  if (known) return known;
  const found = Promise.all([read(look.url), look.frame ? read(look.frame).catch(() => null) : null])
    .then(([scene, frame]) => {
      if (frame) scene.add(frame);
      return { ...prepare(scene), thing: look.thing };
    })
    .catch((e) => (console.error("[crate]", e), null))
    .then((model) => {
      if (loading.get(look.url) === found) models.set(look.url, model);
      else if (model) discard(model);
    });
  loading.set(look.url, found);
  return found;
}

function discard({ parts }: Model) {
  for (const { geometry, material } of parts) {
    geometry.dispose();
    for (const value of Object.values(material as MeshStandardMaterial)) if (value?.isTexture) value.dispose();
    material.dispose();
  }
}

export function dropCrateModels() {
  for (const model of models.values()) if (model) discard(model);
  models.clear();
  loading.clear();
}

/** A hair smaller than its place, so that neighbours read apart. */
const FIT = 0.985;
const UP = new Vector3(0, 1, 0);

/** Where a model is in its hold when its crate fills this box. */
export function fit({ size, thing }: Model, box: Box, into: Matrix4): Matrix4 {
  const scale = box.size.clone().divide(size);
  const at = box.centre.clone();
  // As large as it is, unless its place is too small for it, and on the floor.
  if (thing) {
    const s = Math.min(1, scale.x, scale.y, scale.z);
    scale.setScalar(s);
    at.y += (size.y * s - box.size.y) / 2;
  }
  return into.makeRotationAxis(UP, box.yaw).scale(scale.multiplyScalar(FIT)).setPosition(at);
}
