// Builds a hologram up as fleetyards.net does (GPLv3, fleetyards/fleetyards: HoloViewer/materialize.ts):
// a scan passes from nose to tail and leaves a mesh of light, which the ship then fills.
import {
  AdditiveBlending,
  Box3,
  BufferGeometry,
  Color,
  DoubleSide,
  Group,
  LineBasicMaterial,
  LineLoop,
  Mesh,
  NormalBlending,
  Plane,
  ShaderMaterial,
  SRGBColorSpace,
  Vector3,
  type Material,
  type Object3D,
} from "three";

export const BUILD_SECONDS = 2.2;
/** The part of the run the scan takes, and where the ship sets out after it. */
const SCAN_END = 0.74;
const FILL_START = 0.28;
/** How far past either end of the ship a plane starts and stops, as a share of its length. */
const OVERSHOOT = 0.03;

const VERTEX = `
varying vec3 vWorld;
varying vec3 vView;
void main() {
  vec4 world = modelMatrix * vec4(position, 1.0);
  vec4 view = viewMatrix * world;
  vWorld = world.xyz;
  vView = view.xyz;
  gl_Position = projectionMatrix * view;
}`;
const FRAGMENT = `
uniform float scan;
uniform float fill;
uniform float reach;
uniform vec3 center;
uniform vec3 tint;
uniform bool ink;
varying vec3 vWorld;
varying vec3 vView;
float line(float value) {
  return 1.0 - smoothstep(0.0, 1.3, abs(fract(value - 0.5) - 0.5) / fwidth(value));
}
void main() {
  vec3 at = (vWorld - center) / reach * 36.0;
  float lines = max(line(at.z), max(line(at.y), line(at.x)) * 0.6);
  vec3 normal = normalize(cross(dFdx(vView), dFdy(vView)));
  float rim = pow(1.0 - abs(dot(normal, normalize(-vView))), 2.0);
  if (vWorld.z > scan || vWorld.z <= fill) discard;
  float glow = exp(-(scan - vWorld.z) / reach * 34.0);
  float strength = lines * 0.14 + rim * 0.1 + glow * 0.28;
  if (ink) {
    gl_FragColor = vec4(tint, strength);
    return;
  }
  vec3 color = mix(tint, mix(tint, vec3(1.0), 0.85), glow);
  gl_FragColor = vec4(color * strength, 1.0);
}`;

const ease = (value: number) => {
  const x = Math.max(0, Math.min(1, value));
  return x < 0.5 ? 2 * x * x : 1 - (2 - 2 * x) ** 2 / 2;
};

export interface BuildUp {
  /** Goes beside the ship. */
  root: Group;
  /** From 0 to 1. */
  update(time: number): void;
  finish(): void;
}

/**
 * `hull` gets the mesh of light, all of `ship` is held back: parts may land in it while this runs.
 * Light doesn't show on a light page: there it is `ink`.
 */
export function buildUp(ship: Object3D, hull: Mesh[], colour: string, ink: boolean): BuildUp {
  ship.updateMatrixWorld(true);
  const bounds = new Box3().setFromObject(ship);
  const { min, max } = bounds;
  const length = max.z - min.z;
  const placed = (share: number) => min.z - length * OVERSHOOT + share * length * (1 + 2 * OVERSHOOT);

  const scan = { value: placed(0) };
  const fill = { value: placed(0) };
  const color = new Color(colour);
  const { r, g, b } = color.getRGB({ r: 0, g: 0, b: 0 } as Color, SRGBColorSpace);
  const light = new ShaderMaterial({
    side: DoubleSide,
    forceSinglePass: true,
    transparent: true,
    depthWrite: false,
    blending: ink ? NormalBlending : AdditiveBlending,
    uniforms: { ink: { value: ink }, scan, fill, tint: { value: new Vector3(r, g, b) }, center: { value: bounds.getCenter(new Vector3()) }, reach: { value: length / 2 || 1 } },
    vertexShader: VERTEX,
    fragmentShader: FRAGMENT,
  });
  const frame = new LineLoop(
    new BufferGeometry().setFromPoints([new Vector3(min.x, min.y, 0), new Vector3(max.x, min.y, 0), new Vector3(max.x, max.y, 0), new Vector3(min.x, max.y, 0)]),
    new LineBasicMaterial({ color: ink ? color : color.lerp(new Color("#ffffff"), 0.15), transparent: true, depthWrite: false, blending: ink ? NormalBlending : AdditiveBlending }),
  );
  const root = new Group();
  root.add(frame);
  for (const mesh of hull) {
    const ghost = new Mesh(mesh.geometry, light);
    ghost.matrixAutoUpdate = false;
    ghost.matrix.copy(mesh.matrixWorld);
    root.add(ghost);
  }

  const plane = new Plane(new Vector3(0, 0, -1), fill.value);
  const planes = [plane];
  const held = new Set<Material>();
  const update = (time: number) => {
    const scanned = ease(time / SCAN_END);
    scan.value = placed(scanned);
    plane.constant = fill.value = placed(ease((time - FILL_START) / (1 - FILL_START)));
    frame.position.z = scan.value;
    frame.visible = scanned > 0 && scanned < 1;
    // Each time: parts land while it runs.
    ship.traverse((o) => {
      const material = (o as Mesh).material as Material | undefined;
      if (!material || material.clippingPlanes === planes) return;
      material.clippingPlanes = planes;
      held.add(material);
    });
  };
  update(0);
  return {
    root,
    update,
    finish() {
      for (const material of held) material.clippingPlanes = null;
      root.removeFromParent();
      light.dispose();
      frame.geometry.dispose();
      frame.material.dispose();
    },
  };
}
