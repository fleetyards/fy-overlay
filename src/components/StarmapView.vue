<script setup lang="ts">
// The map itself, drawn in 3D on a flat canvas: the game needs the graphics
// card more, and names stay sharp. It only draws when something changed.
//
// Everything is measured from the point the camera looks at, in plain numbers,
// so an outpost next to a planet far from its star doesn't shake.
import { onMounted, onUnmounted, useTemplateRef, watch } from "vue";
import { faLocationDot, type IconDefinition } from "@fortawesome/free-solid-svg-icons";
import { gap, sub, visibility, type Item, type Starmap, type Vec3 } from "../lib/starmap";

export interface Pin {
  id: string;
  pos: Vec3;
  label: string;
  icon: IconDefinition;
  color: string;
  /** Tells an estimated or old position from a certain one. */
  faint?: boolean;
  /** One of possibly many at a place: only the first few are drawn there. */
  crowd?: boolean;
}
export interface Line {
  from: Vec3;
  to: Vec3;
  color: string;
}

const props = defineProps<{ map: Starmap; pins: Pin[]; lines: Line[]; selected: string | null; name: string; /** Pixels on the left something else covers. */ covered: number }>();
const emit = defineEmits<{ select: [item: Item | null]; pin: [id: string] }>();

const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
const FOV = Math.tan((40 * Math.PI) / 360);
const FLIGHT_MS = 700;
const PICK_PIXELS = 14;
/** The least a thing is drawn with, in pixels from its middle. */
const LEAST = { star: 15, planet: 8, moon: 5, place: 2.5 };
const FONT = '"Open Sans", sans-serif';

let target: Vec3 = [0, 0, 0];
let distance = 1;
let yaw = -0.6;
let pitch = 0.9;
type Look = [yaw: number, pitch: number];
let flight: { from: Vec3; to: Vec3; near: number; far: number; look: Look; turn: Look; start: number } | null = null;
let hover: { x: number; y: number } | null = null;
let hits: { x: number; y: number; r: number; item?: Item; pin?: string }[] = [];
let raf = 0;
let middle = 0;
let width = 0;
// Canvas pixels per CSS pixel, as the canvas was last sized.
let dpr = 1;
let height = 0;

const redraw = () => (raf ||= requestAnimationFrame(draw));
const still = window.matchMedia("(prefers-reduced-motion: reduce)");
const overview = () => props.map.extent * 3.4;
const maxDistance = () => props.map.extent * 6;

/** How close to look at an item: a body fills a good part of the view. */
function closeUp(item: Item): number {
  if (item.role === "star") return overview();
  if (item.radius) return item.radius * (item.role === "planet" ? 9 : 7);
  const body = item.body;
  if (!body || body.role === "star") return props.map.extent * 0.05;
  return Math.max(body.radius * 1.2, gap(item.pos, body.pos) * 1.2);
}

/** From above for a place on the ground, else as it is. */
function lookAt(item: Item): Look {
  const d = item.body && item.role === "place" ? sub(item.pos, item.body.pos) : null;
  const far = d && Math.hypot(...d);
  if (!d || !far || item.body!.role === "star" || far > item.body!.radius * 1.1) return [yaw, pitch];
  // Not straight from above, so the horizon shows.
  return [Math.atan2(d[0], -d[1]), Math.min(Math.PI / 2, Math.asin(d[2] / far) + 0.45)];
}

function fly(to: Vec3, far: number, look: Look = [yaw, pitch]) {
  if (still.matches) [target, distance, yaw, pitch, flight] = [to, far, ...look, null];
  else {
    // The short way round.
    const around = Math.atan2(Math.sin(look[0] - yaw), Math.cos(look[0] - yaw));
    flight = { from: target, to, near: distance, far, look: [yaw, pitch], turn: [around, look[1] - pitch], start: performance.now() };
  }
  redraw();
}
const flyTo = (item: Item) => fly(item.pos, closeUp(item), lookAt(item));
const flyToPoint = (pos: Vec3) => fly(pos, Math.min(distance, props.map.extent * 0.4));
const flyHome = () => fly([0, 0, 0], overview());
defineExpose({ flyTo, flyToPoint, flyHome });

// ---- Drawing ----------------------------------------------------------------

/** The camera's axes: right, up and into the picture. */
function axes() {
  const [sy, cy, sp, cp] = [Math.sin(yaw), Math.cos(yaw), Math.sin(pitch), Math.cos(pitch)];
  return { right: [cy, sy, 0] as Vec3, up: [-sy * sp, cy * sp, cp] as Vec3, into: [-sy * cp, cy * cp, -sp] as Vec3 };
}
const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

function draw(now: number) {
  raf = 0;
  const ctx = canvas.value?.getContext("2d");
  if (!ctx || !width || !height) return;
  if (flight) {
    const t = Math.min(1, Math.max(0, now - flight.start) / FLIGHT_MS);
    const ease = t * t * (3 - 2 * t);
    const { from, to, near, far, look, turn } = flight;
    [yaw, pitch] = [look[0] + turn[0] * ease, look[1] + turn[1] * ease];
    target = [0, 1, 2].map((i) => from[i] + (to[i] - from[i]) * ease) as Vec3;
    // Out and in again on the way between two far apart, so it can be followed.
    const hop = Math.min(gap(from, to) * 0.8, overview());
    distance = Math.exp(Math.log(near) * (1 - ease) + Math.log(far) * ease) + Math.max(0, hop - Math.max(near, far)) * Math.sin(Math.PI * ease) ** 2;
    if (t === 1) flight = null;
    else redraw();
  }

  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);
  const { right, up, into } = axes();
  // In a small window the panel would leave too little beside it.
  middle = (width + (width > props.covered * 3 ? props.covered : 0)) / 2;
  const focal = Math.min(height, (middle < width / 2 + 1 ? width : width - props.covered) * 0.95) / 2 / FOV;
  const project = (pos: Vec3) => {
    const d = sub(pos, target);
    const z = dot(d, into) + distance;
    return { x: middle + (dot(d, right) * focal) / z, y: height / 2 - (dot(d, up) * focal) / z, z };
  };
  const camera = [0, 1, 2].map((i) => target[i] - into[i] * distance) as Vec3;
  const nearest = distance * 0.001;
  hits = [];

  // Orbits.
  ctx.lineWidth = 1;
  for (const item of props.map.items) {
    if ((item.role !== "planet" && item.role !== "moon") || !item.body) continue;
    const c = item.body.pos;
    const r = Math.hypot(item.pos[0] - c[0], item.pos[1] - c[1]);
    const size = (r * focal) / Math.max(distance, gap(camera, c));
    const alpha = Math.min(1, (size - 14) / 20) * visibility(item, gap(camera, c)) * 0.28;
    if (alpha <= 0) continue;
    ctx.strokeStyle = `rgb(122 130 136 / ${alpha})`;
    ctx.beginPath();
    let pen = false;
    // It starts at the body, so close by the line still goes through it.
    const start = Math.atan2(item.pos[1] - c[1], item.pos[0] - c[0]);
    for (let i = 0; i <= 180; i++) {
      const a = start + (i / 180) * Math.PI * 2;
      const p = project([c[0] + Math.cos(a) * r, c[1] + Math.sin(a) * r, item.pos[2]]);
      if (p.z < nearest || Math.abs(p.x) > 2e4 || Math.abs(p.y) > 2e4) pen = false;
      else {
        if (pen) ctx.lineTo(p.x, p.y);
        else ctx.moveTo(p.x, p.y);
        pen = true;
      }
    }
    ctx.stroke();
  }

  const seen = props.map.items
    .map((item) => {
      const p = project(item.pos);
      const selected = item.id === props.selected;
      const from = item.body && item.body.role !== "star" ? gap(camera, item.body.pos) : gap(camera, item.pos);
      const real = (item.radius * focal) / Math.max(p.z, nearest);
      return { item, ...p, selected, real, r: Math.max(real, LEAST[item.role]), alpha: selected ? 1 : visibility(item, from) };
    })
    .filter((s) => s.z > nearest && s.alpha > 0.02 && s.x > -s.r && s.y > -s.r && s.x < width + s.r && s.y < height + s.r);
  const bodies = seen.filter((s) => s.item.role !== "place").sort((a, b) => b.z - a.z);

  const sun = props.map.star && project(props.map.star.pos);
  for (const s of bodies) {
    ctx.globalAlpha = s.alpha;
    const { x, y, r } = s;
    if (s.item.role === "star") {
      const glow = ctx.createRadialGradient(x, y, r * 0.4, x, y, r * 2.6);
      glow.addColorStop(0, s.item.color);
      glow.addColorStop(0.25, `color-mix(in srgb, ${s.item.color} 35%, transparent)`);
      glow.addColorStop(1, "transparent");
      ctx.fillStyle = glow;
      disc(ctx, x, y, r * 2.6);
      ctx.fillStyle = s.item.color;
      disc(ctx, x, y, r * 0.75);
    } else {
      ctx.fillStyle = s.item.color;
      disc(ctx, x, y, r);
      // The side away from the star is dark.
      const a = sun && sun.z > 0 ? Math.atan2(sun.y - y, sun.x - x) : -Math.PI / 4;
      const shade = ctx.createRadialGradient(x + Math.cos(a) * r * 0.6, y + Math.sin(a) * r * 0.6, r * 0.2, x, y, r * 1.25);
      shade.addColorStop(0, "rgb(255 255 255 / 0.22)");
      shade.addColorStop(0.45, "rgb(0 0 0 / 0.08)");
      shade.addColorStop(1, "rgb(0 0 0 / 0.78)");
      ctx.fillStyle = shade;
      disc(ctx, x, y, r);
    }
    hits.push({ x, y, r: Math.max(r, PICK_PIXELS), item: s.item });
  }

  /** Behind a planet that is drawn at its true size. */
  const hidden = (s: { x: number; y: number; z: number }, item?: Item) =>
    bodies.some((b) => b.item !== item && b.item.role !== "star" && b.real > 12 && s.z > b.z && Math.hypot(b.x - s.x, b.y - s.y) < b.real);

  for (const s of seen) {
    if (s.item.role !== "place" || (hidden(s) && !s.selected)) continue;
    ctx.globalAlpha = s.alpha * (s.item.rank > 5 ? 0.55 : 0.9);
    ctx.fillStyle = "#92bce0";
    if (s.item.rank <= 4) {
      ctx.fillRect(s.x - 3, s.y - 3, 6, 6);
    } else disc(ctx, s.x, s.y, s.r);
    hits.push({ x: s.x, y: s.y, r: PICK_PIXELS, item: s.item });
  }

  ctx.globalAlpha = 1;
  ctx.setLineDash([6, 5]);
  ctx.lineWidth = 1.5;
  for (const line of props.lines) {
    const [a, b] = [project(line.from), project(line.to)];
    if (a.z < nearest || b.z < nearest) continue;
    ctx.strokeStyle = line.color;
    ctx.beginPath();
    ctx.moveTo(a.x, a.y);
    ctx.lineTo(b.x, b.y);
    ctx.stroke();
  }
  ctx.setLineDash([]);

  const picked = seen.find((s) => s.selected);
  if (picked) {
    ctx.strokeStyle = "#428bca";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(picked.x, picked.y, Math.max(picked.r, 6) + 5, 0, Math.PI * 2);
    ctx.stroke();
  }

  // The names give way to the pins, and the lesser to the more important.
  const boxes: [number, number, number, number][] = [];
  const free = (x: number, y: number, w: number, h: number) => boxes.every(([a, b, c, d]) => x > a + c || a > x + w || y > b + d || b > y + h);
  drawPins(ctx, project, nearest, boxes);

  const under = hover && pick(hover.x, hover.y)?.item;
  const names = [...seen].sort((a, b) => Number(b.selected || b.item === under) - Number(a.selected || a.item === under));
  for (const s of names) {
    const wanted = s.selected || s.item === under;
    if (!wanted && (s.alpha < 0.5 || s.item.rank > 5 || hidden(s, s.item))) continue;
    const big = s.item.role !== "place";
    ctx.font = `${big ? 600 : 400} ${big ? 13 : 12}px ${FONT}`;
    const w = ctx.measureText(s.item.name).width;
    const [x, y] = [s.x - w / 2, s.y + Math.min(s.r, height) + (s.selected ? 9 : 4)];
    if (!wanted && !free(x - 4, y, w + 8, 16)) continue;
    boxes.push([x - 4, y, w + 8, 16]);
    ctx.globalAlpha = wanted ? 1 : s.alpha * (big ? 0.95 : 0.75);
    text(ctx, s.item.name, x, y + 12, "#eee");
  }
  ctx.globalAlpha = 1;
}

function disc(ctx: CanvasRenderingContext2D, x: number, y: number, r: number) {
  ctx.beginPath();
  ctx.arc(x, y, r, 0, Math.PI * 2);
  ctx.fill();
}

function text(ctx: CanvasRenderingContext2D, s: string, x: number, y: number, color: string) {
  ctx.lineWidth = 3;
  ctx.lineJoin = "round";
  ctx.strokeStyle = "rgb(10 12 15 / 0.85)";
  ctx.strokeText(s, x, y);
  ctx.fillStyle = color;
  ctx.fillText(s, x, y);
}

const paths = new Map<IconDefinition, Path2D>();
function glyph(ctx: CanvasRenderingContext2D, icon: IconDefinition, x: number, y: number, size: number) {
  const [w, h, , , d] = icon.icon;
  if (!paths.has(icon)) paths.set(icon, new Path2D(Array.isArray(d) ? d.join(" ") : d));
  const scale = size / Math.max(w, h);
  ctx.save();
  ctx.translate(x - (w * scale) / 2, y - (h * scale) / 2);
  ctx.scale(scale, scale);
  ctx.fill(paths.get(icon)!);
  ctx.restore();
}

const CROWD = 4;
const short = (s: string) => (s.length > 26 ? `${s.slice(0, 25).trimEnd()}…` : s);

/** The first few of a crowd, and how many more there are. */
function fewer(pins: Pin[]): Pin[] {
  const crowd = pins.filter((p) => p.crowd);
  if (crowd.length <= CROWD + 1) return pins;
  const hidden = new Set(crowd.slice(CROWD));
  const [first] = hidden;
  return [...pins.filter((p) => !hidden.has(p)), { ...first, label: `${hidden.size} more`, icon: faLocationDot, color: "#9aa3aa", faint: true }];
}

/** Pins at one spot, or too close, stand over each other. */
function drawPins(ctx: CanvasRenderingContext2D, project: (p: Vec3) => { x: number; y: number; z: number }, nearest: number, boxes: [number, number, number, number][]) {
  const stacks: { x: number; y: number; pins: Pin[] }[] = [];
  for (const pin of props.pins) {
    const p = project(pin.pos);
    if (p.z < nearest || p.x < -50 || p.y < -50 || p.x > width + 50 || p.y > height + 50) continue;
    const stack = stacks.find((s) => Math.hypot(s.x - p.x, s.y - p.y) < 18);
    if (stack) stack.pins.push(pin);
    else stacks.push({ x: p.x, y: p.y, pins: [pin] });
  }
  ctx.font = `600 12px ${FONT}`;
  for (const { x, y, pins: all } of stacks) {
    const pins = fewer(all);
    let top = y - 42;
    for (const pin of pins) {
      const label = short(pin.label);
      const w = ctx.measureText(label).width + 28;
      const left = x - 11;
      const taken = () => boxes.find(([a, b, c, d]) => left < a + c && a < left + w && top < b + d && b < top + 22);
      for (let box = taken(); box; box = taken()) top = box[1] - 25;
      if (pin === pins[0]) {
        ctx.globalAlpha = 1;
        ctx.strokeStyle = pin.color;
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(x, top + 22);
        ctx.stroke();
      }
      ctx.globalAlpha = pin.faint ? 0.75 : 1;
      ctx.fillStyle = "rgb(18 20 23 / 0.92)";
      ctx.strokeStyle = pin.color;
      ctx.lineWidth = 1;
      if (pin.faint) ctx.setLineDash([3, 3]);
      ctx.beginPath();
      ctx.roundRect(left, top, w, 22, 6);
      ctx.fill();
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.fillStyle = pin.color;
      glyph(ctx, pin.icon, left + 11, top + 11, 12);
      ctx.fillStyle = "#eee";
      ctx.fillText(label, left + 21, top + 15);
      boxes.push([left, top, w, 22]);
      hits.push({ x: left + w / 2, y: top + 11, r: w / 2, pin: pin.id });
    }
  }
}

// ---- The mouse, touch and the keyboard --------------------------------------

function pick(x: number, y: number) {
  const pin = hits.find((h) => h.pin && Math.abs(h.x - x) <= h.r && Math.abs(h.y - y) <= 11);
  if (pin) return pin;
  // Of several, the one whose middle is nearest; a place before the body behind it.
  const close = hits.filter((h) => h.item && Math.hypot(h.x - x, h.y - y) <= h.r);
  return close.sort((a, b) => Number(a.item!.role !== "place") - Number(b.item!.role !== "place") || Math.hypot(a.x - x, a.y - y) - Math.hypot(b.x - x, b.y - y))[0];
}

/** The fingers on the map, or the mouse while it is pressed. */
const pointers = new Map<number, { x: number; y: number }>();
/** Where the finger is, or the middle between two and how far they are apart. */
function grip() {
  const [a, b] = [...pointers.values()];
  return b ? { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, apart: Math.hypot(a.x - b.x, a.y - b.y) } : { ...a, apart: 0 };
}
let drag: { x: number; y: number; apart: number; moved: boolean } | null = null;
function down(e: PointerEvent) {
  // A third finger does nothing.
  if (pointers.size > 1) return;
  pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  // Two fingers never pick something.
  drag = { ...grip(), moved: pointers.size > 1 };
  canvas.value!.setPointerCapture(e.pointerId);
}
/** The finger that is left goes on from where it is. */
function lift(e: PointerEvent) {
  if (!pointers.delete(e.pointerId)) return;
  drag = pointers.size ? { ...grip(), moved: true } : null;
}
function turn(dx: number, dy: number) {
  flight = null;
  yaw -= dx * 0.006;
  pitch = Math.min(Math.PI / 2, Math.max(-Math.PI / 2, pitch + dy * 0.006));
  redraw();
}
function move(e: PointerEvent) {
  hover = { x: e.offsetX, y: e.offsetY };
  if (drag) {
    if (!pointers.has(e.pointerId)) return;
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const now = grip();
    const [dx, dy] = [now.x - drag.x, now.y - drag.y];
    if (!drag.moved && Math.hypot(dx, dy) < 4) return;
    if (drag.apart > 0 && now.apart > 0) zoom(drag.apart / now.apart);
    drag = { ...now, moved: true };
    turn(dx, dy);
  } else canvas.value!.style.cursor = pick(e.offsetX, e.offsetY) ? "pointer" : "grab";
  redraw();
}
function release(e: PointerEvent) {
  const click = drag && !drag.moved && pointers.has(e.pointerId);
  lift(e);
  if (!click) return;
  const hit = pick(e.offsetX, e.offsetY);
  if (hit?.pin) emit("pin", hit.pin);
  else emit("select", hit?.item ?? null);
}
function dblclick(e: MouseEvent) {
  const item = pick(e.offsetX, e.offsetY)?.item;
  if (item) flyTo(item);
}
function zoom(by: number) {
  const item = props.map.items.find((i) => gap(i.pos, target) < 1);
  flight = null;
  distance = Math.min(maxDistance(), Math.max(item?.radius ? item.radius * 1.3 : 20_000, distance * by));
  redraw();
}
const wheel = (e: WheelEvent) => zoom(Math.exp(Math.sign(e.deltaY) * Math.min(100, Math.abs(e.deltaY)) * 0.002));
const KEYS: Record<string, () => void> = {
  ArrowLeft: () => turn(-20, 0),
  ArrowRight: () => turn(20, 0),
  ArrowUp: () => turn(0, -20),
  ArrowDown: () => turn(0, 20),
  "+": () => zoom(0.8),
  "-": () => zoom(1.25),
  Home: flyHome,
};
function key(e: KeyboardEvent) {
  if (!KEYS[e.key]) return;
  e.preventDefault();
  KEYS[e.key]();
}

function fit() {
  const el = canvas.value;
  if (!el) return;
  dpr = Math.min(window.devicePixelRatio || 1, 2);
  [width, height] = [el.clientWidth, el.clientHeight];
  [el.width, el.height] = [Math.round(width * dpr), Math.round(height * dpr)];
  redraw();
}
const resize = new ResizeObserver(fit);

// On another screen the size in CSS pixels can stay the same.
let screen: MediaQueryList | null = null;
function watchScreen() {
  screen?.removeEventListener("change", watchScreen);
  screen = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
  screen.addEventListener("change", watchScreen);
  fit();
}

watch(() => props.map, () => {
  flight = null;
  [target, distance] = [[0, 0, 0], overview()];
  redraw();
}, { immediate: true, flush: "sync" });
watch(() => [props.pins, props.lines, props.selected], redraw);
onMounted(() => {
  resize.observe(canvas.value!);
  watchScreen();
  document.fonts.ready.then(redraw);
});
onUnmounted(() => {
  resize.disconnect();
  screen?.removeEventListener("change", watchScreen);
  cancelAnimationFrame(raf);
});
</script>

<template>
  <canvas
    ref="canvas"
    class="starmap"
    tabindex="0"
    role="img"
    :aria-label="`Map of the ${name} system. Turn it with the arrow keys, zoom with plus and minus.`"
    @pointerdown="down"
    @pointermove="move"
    @pointerup="release"
    @pointercancel="lift"
    @pointerleave="(hover = null), redraw()"
    @dblclick="dblclick"
    @wheel.prevent="wheel"
    @keydown="key"
  />
</template>

<style scoped>
.starmap { display: block; width: 100%; height: 100%; cursor: grab; touch-action: none; }
.starmap:focus { outline: none; }
.starmap:focus-visible { outline: 2px solid var(--color-primary); outline-offset: -2px; }
</style>
