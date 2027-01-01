// Stars rushing past a ship in a quantum jump, from its nose to its tail.
import { BufferAttribute, BufferGeometry, Color, DynamicDrawUsage, LineBasicMaterial, LineSegments } from "three";

const COUNT = 320;
/** They come and go this far ahead of and behind the ship, which is about 2 long. */
const REACH = 5;
/** Around its axis: not through the hull, and not further than can be seen. */
const INNER = 0.55;
const OUTER = 3.2;
/** Per second. */
const SPEED = 7;
const TRAIL = 0.55;

export interface Rush {
  lines: LineSegments;
  /** `strength` from 0 to 1. */
  update(seconds: number, strength: number, strong: string, tint: string): void;
  dispose(): void;
}

/** The nose points to -Z, so they fly to +Z. */
export function starRush(): Rush {
  const stars = Array.from({ length: COUNT }, () => {
    const around = Math.random() * 2 * Math.PI;
    // Spread evenly over the ring.
    const out = Math.sqrt(INNER ** 2 + Math.random() * (OUTER ** 2 - INNER ** 2));
    return { x: Math.cos(around) * out, y: Math.sin(around) * out, z: (Math.random() * 2 - 1) * REACH, tint: Math.random() < 0.35 };
  });
  const position = new BufferAttribute(new Float32Array(COUNT * 6), 3).setUsage(DynamicDrawUsage);
  const color = new BufferAttribute(new Float32Array(COUNT * 8), 4).setUsage(DynamicDrawUsage);
  const geometry = new BufferGeometry().setAttribute("position", position).setAttribute("color", color);
  const material = new LineBasicMaterial({ vertexColors: true, transparent: true, depthWrite: false });
  const lines = new LineSegments(geometry, material);
  lines.frustumCulled = false;
  const light = new Color();
  const tinted = new Color();
  return {
    lines,
    update(seconds, strength, strong, tint) {
      light.set(strong);
      tinted.set(tint);
      stars.forEach((s, i) => {
        s.z += SPEED * seconds;
        if (s.z > REACH) s.z -= 2 * REACH;
        const c = s.tint ? tinted : light;
        position.setXYZ(i * 2, s.x, s.y, s.z);
        position.setXYZ(i * 2 + 1, s.x, s.y, s.z - TRAIL * strength);
        // Nothing pops up or vanishes at either end.
        const shown = strength * 0.8 * (1 - (s.z / REACH) ** 2);
        color.setXYZW(i * 2, c.r, c.g, c.b, 0);
        color.setXYZW(i * 2 + 1, c.r, c.g, c.b, shown);
      });
      position.needsUpdate = true;
      color.needsUpdate = true;
    },
    dispose() {
      geometry.dispose();
      material.dispose();
    },
  };
}
