<script setup lang="ts">
// The flight instruments: a compass between a scale for the speed and one for
// the height, as in a cockpit. With less room it is a strip of the compass with
// the figures around it.
import { computed, onMounted, onUnmounted, ref, shallowRef, useId, useTemplateRef, watch } from "vue";
import { compassPoint, compassTicks, type Height } from "../lib/flight";
import type { Level } from "../lib/ship";
import { distance } from "../lib/telemetry";

const props = defineProps<{
  heading: number;
  speed: number;
  height: Height;
  /** Up is positive, in m/s. */
  climb: number;
  g: number | null;
  /** 0–1; null: the ship has none. */
  boost: number | null;
  boostLow?: boolean;
  /** The master mode. */
  mode?: string | null;
  /** The address of a picture of the ship from above, with its nose to the left. */
  picture?: string;
  /** Whether to show it: src/lib/board.ts has the names. */
  on: (item: string) => boolean;
}>();

const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const w = ref(0);
const h = ref(0);
const watcher = new ResizeObserver(([e]) => ([w.value, h.value] = [Math.floor(e.contentRect.width), Math.floor(e.contentRect.height)]));
onMounted(() => watcher.observe(root.value!));
onUnmounted(() => watcher.disconnect());

const G_MAX = 10;
const CLIMB_MAX = 60;
const whole = (v: number) => Math.round(v).toLocaleString("en-US");
const heading = computed(() => ((Math.round(props.heading) % 360) + 360) % 360);
const gLevel = computed<Level>(() => (Math.abs(props.g ?? 0) > 8 ? "bad" : Math.abs(props.g ?? 0) > 6 ? "warn" : ""));
const boostLevel = computed<Level>(() => (props.boostLow ? "bad" : ""));
const climb = computed(() => { const v = Math.round(props.climb); return v > 0 ? `+${whole(v)}` : whole(v); });

/** The ground counts most, if the radar finds it. */
const up = computed(() => {
  const { ground, altitude } = props.height;
  if (ground !== null) return { name: "Ground", value: ground, step: 10, every: 5, ppu: 1.3 };
  return { name: "Altitude", value: altitude, step: 50, every: 4, ppu: 0.32 };
});
const altitudeToo = computed(() => {
  if (props.height.ground === null || props.height.altitude === null) return null;
  const d = distance(props.height.altitude)!;
  return `Altitude ${d.unit === "m" ? whole(props.height.altitude) : d.value} ${d.unit}`;
});

const full = computed(() => w.value >= 520 && h.value >= 290);
const box = computed(() => {
  const tape = w.value > 700 ? 122 : 98;
  const cx = w.value / 2;
  const R = Math.max(60, Math.min((h.value - 126) / 2, cx - tape - 62));
  const top = Math.max(0, (h.value - 126 - 2 * R) / 2);
  // Between the readout and the scale of the g-force.
  return { tape, cx, R, cy: 78 + top + R, top, tapeTop: 34, tapeH: h.value - 34 - 50 };
});

const point = (R: number, deg: number) => {
  const a = ((deg - 90) * Math.PI) / 180;
  return { x: box.value.cx + R * Math.cos(a), y: box.value.cy + R * Math.sin(a) };
};
/** The ship's picture once it is there. Until then, and without one, a plain craft stands in. */
const ship = shallowRef<{ url: string; width: number; height: number } | null>(null);
watch(
  () => props.picture,
  (url) => {
    // With the gear out it is another picture, so the last one stays until that is there.
    if (!url) return void (ship.value = null);
    const image = new Image();
    image.onload = () => {
      if (props.picture === url) ship.value = { url, width: image.naturalWidth, height: image.naturalHeight };
    };
    image.src = url;
  },
  { immediate: true },
);
/** As large as fits between the numbers, whatever the ship's shape. */
const craft = computed(() => {
  if (!ship.value) return null;
  const { url, width, height } = ship.value;
  const scale = (2 * (box.value.R - (roomy.value ? 54 : 46))) / Math.hypot(width, height);
  return { url, width: width * scale, height: height * scale };
});

/** Room for every number on the compass. */
const roomy = computed(() => box.value.R >= 125);
const rose = computed(() =>
  compassTicks(props.heading).map((tick) => {
    // Too small for every number, the compass keeps its letters.
    const t = { ...tick, label: roomy.value || tick.cardinal ? tick.label : null };
    const a = point(box.value.R - 3, t.at), b = point(box.value.R - (t.label ? 17 : 11), t.at), l = point(box.value.R - (roomy.value ? 38 : 32), t.at);
    return { ...t, x1: a.x, y1: a.y, x2: b.x, y2: b.y, lx: l.x, ly: l.y };
  }),
);

/** The marks of a scale that runs behind its readout, from `least` up. A label under the readout or cut off at an end is left out. */
function marks(value: number | null, step: number, every: number, ppu: number, height: number, least = -Infinity) {
  if (value === null) return [];
  const out: { y: number; label: string | null }[] = [];
  const reach = height / 2 / ppu;
  for (let n = Math.ceil(Math.max(least, value - reach) / step); n * step <= value + reach; n++) {
    const y = height / 2 - (n * step - value) * ppu;
    const major = n % every === 0;
    out.push({ y, label: major && Math.abs(y - height / 2) > 34 && y > 12 && y < height - 12 ? whole(n * step) : null });
  }
  return out;
}
const speedMarks = computed(() => marks(props.speed, 5, 4, 3.6, box.value.tapeH, 0));
const upMarks = computed(() => marks(up.value.value, up.value.step, up.value.every, up.value.ppu, box.value.tapeH, up.value.name === "Ground" ? 0 : undefined));
const climbBar = computed(() => {
  const half = box.value.tapeH / 2;
  const len = Math.min(1, Math.abs(props.climb) / CLIMB_MAX) * half;
  return { y: props.climb > 0 ? half - len : half, height: len };
});

const STRIP = { w: 320, reach: 80 };
const strip = computed(() => compassTicks(props.heading, STRIP.reach).map((t) => ({ ...t, x: STRIP.w / 2 + (t.at / STRIP.reach) * (STRIP.w / 2) })));

const spoken = computed(() =>
  [
    `Heading ${heading.value} degrees`,
    `speed ${whole(props.speed)} metres a second`,
    up.value.value === null ? "no ground below" : `${whole(up.value.value)} metres ${up.value.name === "Ground" ? "over the ground" : "altitude"}`,
  ].join(", "),
);
const figures = computed(() =>
  [
    { label: "Speed", value: whole(props.speed), unit: "m/s", level: "" as Level },
    { label: up.value.name, item: "Height", value: up.value.value === null ? "–" : whole(up.value.value), unit: "m", level: "" as Level },
    { label: "Vertical", value: climb.value, unit: "m/s", level: "" as Level },
    { label: "G-force", value: props.g === null ? "–" : props.g.toFixed(1), unit: "g", level: gLevel.value },
    { label: "Boost", value: props.boost === null ? "–" : String(Math.round(props.boost * 100)), unit: "%", level: boostLevel.value },
  ].filter((f) => props.on(f.item ?? f.label)),
);
</script>

<template>
  <div ref="root" class="deck" role="img" :aria-label="spoken">
    <svg v-if="full" :width="w" :height="h" :viewBox="`0 0 ${w} ${h}`" aria-hidden="true">
      <defs>
        <!-- As on the web app's ship page: the painted picture, its colours laid over with the look's. -->
        <filter :id="`${id}-tint`" x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB">
          <feColorMatrix type="saturate" values="0" result="grey" />
          <feFlood class="tint" />
          <!-- Multiplies the two. feBlend would leave a pale rim around the ship. -->
          <feComposite in2="grey" operator="arithmetic" k1="1" />
          <feComponentTransfer><feFuncR type="linear" slope="2.56" /><feFuncG type="linear" slope="2.56" /><feFuncB type="linear" slope="2.56" /></feComponentTransfer>
        </filter>
        <clipPath :id="`${id}-tape`"><rect :width="box.tape" :height="box.tapeH" rx="7" /></clipPath>
      </defs>

      <template v-if="on('Heading')">
        <circle class="face" :cx="box.cx" :cy="box.cy" :r="box.R" />
        <g v-for="t in rose" :key="t.at">
          <line :class="t.label ? 'mark mark--major' : 'mark'" :x1="t.x1" :y1="t.y1" :x2="t.x2" :y2="t.y2" />
          <text v-if="t.label" :class="['num', { 'num--cardinal': t.cardinal, 'num--north': t.north }]" :x="t.lx" :y="t.ly">{{ t.label }}</text>
        </g>
        <image v-if="craft" class="ship" :filter="`url(#${id}-tint)`" :href="craft.url" :x="-craft.width / 2" :y="-craft.height / 2" :width="craft.width" :height="craft.height" :transform="`translate(${box.cx} ${box.cy}) rotate(90)`" />
        <path v-else class="craft" :transform="`translate(${box.cx} ${box.cy}) scale(${roomy ? 1 : 0.75})`" d="M0-24 7 4 22 14v5L7 15 5 22H-5L-7 15-22 19v-5L-7 4Z" />
        <text v-if="roomy" class="note note--start" :x="box.cx + 68" :y="box.top + 31">{{ compassPoint(props.heading) }}</text>
        <text v-if="roomy && mode" class="note note--end" :x="box.cx - 68" :y="box.top + 31">{{ mode.replace(" mode", "") }}</text>
        <path class="pointer" :transform="`translate(${box.cx} ${box.cy - box.R + 3})`" d="M0 0-10-15H10Z" />
        <rect class="readout" :x="box.cx - 58" :y="box.top + 8" width="116" height="44" rx="6" />
        <text class="value" :x="box.cx" :y="box.top + 31">{{ heading }}°</text>
      </template>

      <g v-if="on('Speed')" :transform="`translate(6 ${box.tapeTop})`">
        <text class="name" :x="box.tape / 2" y="-15">Speed</text>
        <rect class="face" :width="box.tape" :height="box.tapeH" rx="7" />
        <g :clip-path="`url(#${id}-tape)`">
          <g v-for="m in speedMarks" :key="m.y"><line :class="m.label ? 'mark mark--major' : 'mark'" :x1="box.tape" :x2="box.tape - (m.label ? 16 : 9)" :y1="m.y" :y2="m.y" /><text v-if="m.label" class="num num--end" :x="box.tape - 24" :y="m.y">{{ m.label }}</text></g>
        </g>
        <rect class="readout" x="-4" :y="box.tapeH / 2 - 24" :width="box.tape + 8" height="48" rx="6" />
        <text class="value" :x="box.tape / 2" :y="box.tapeH / 2 + 1">{{ whole(props.speed) }}</text>
        <text class="note" :x="box.tape / 2" :y="box.tapeH + 17">m/s</text>
      </g>
      <g v-if="on('Boost') && props.boost !== null" :class="boostLevel && `lvl--${boostLevel}`" :transform="`translate(${box.tape + 24} ${box.tapeTop})`">
        <text class="name" x="6" y="-15">Boost</text>
        <rect class="track" width="12" :height="box.tapeH" rx="4" />
        <rect class="fill" width="12" :y="box.tapeH * (1 - props.boost)" :height="box.tapeH * props.boost" rx="4" />
        <text class="small" x="6" :y="box.tapeH + 17">{{ Math.round(props.boost * 100) }}</text>
      </g>

      <g v-if="on('Height')" :transform="`translate(${w - box.tape - 6} ${box.tapeTop})`">
        <text class="name" :x="box.tape / 2" y="-15">{{ up.name }}</text>
        <rect class="face" :width="box.tape" :height="box.tapeH" rx="7" />
        <g :clip-path="`url(#${id}-tape)`">
          <rect v-if="up.name === 'Ground'" class="earth" :y="box.tapeH / 2 + (up.value ?? 0) * up.ppu" :width="box.tape" :height="box.tapeH" />
          <g v-for="m in upMarks" :key="m.y"><line :class="m.label ? 'mark mark--major' : 'mark'" x1="0" :x2="m.label ? 16 : 9" :y1="m.y" :y2="m.y" /><text v-if="m.label" class="num num--start" x="24" :y="m.y">{{ m.label }}</text></g>
        </g>
        <rect class="readout" x="-4" :y="box.tapeH / 2 - 24" :width="box.tape + 8" height="48" rx="6" />
        <text class="value" :x="box.tape / 2" :y="box.tapeH / 2 + 1">{{ up.value === null ? "–" : whole(up.value) }}</text>
        <text class="note" :x="box.tape / 2" :y="box.tapeH + 17">m</text>
        <text v-if="altitudeToo" class="small small--end" :x="box.tape" :y="box.tapeH + 38">{{ altitudeToo }}</text>
      </g>
      <g v-if="on('Vertical')" :transform="`translate(${w - box.tape - 36} ${box.tapeTop})`">
        <text class="name" x="6" y="-15">V/S</text>
        <rect class="track" width="12" :height="box.tapeH" rx="4" />
        <rect class="fill" width="12" :y="climbBar.y" :height="climbBar.height" />
        <line class="mark mark--major" x1="-6" x2="18" :y1="box.tapeH / 2" :y2="box.tapeH / 2" />
        <text class="small" x="6" :y="box.tapeH + 17">{{ climb }}</text>
      </g>

      <g v-if="on('G-force') && props.g !== null" :class="gLevel && `lvl--${gLevel}`" :transform="`translate(${box.cx} ${h - 17})`">
        <text class="note" :x="-box.R * 0.8" y="0">G</text>
        <rect class="track" :x="-box.R * 0.8 + 16" y="-5" :width="box.R * 1.6 - 60" height="10" rx="4" />
        <rect class="fill" :x="-box.R * 0.8 + 16" y="-5" :width="(box.R * 1.6 - 60) * Math.min(1, Math.abs(props.g) / G_MAX)" height="10" rx="4" />
        <text class="value value--g" :x="box.R * 0.8 - 14" y="1">{{ props.g.toFixed(1) }}</text>
      </g>
    </svg>

    <div v-else-if="w" class="small-deck" :class="{ 'small-deck--row': h < 170 && w > 620 }" aria-hidden="true">
      <div v-if="on('Heading')" class="strip">
        <span class="strip__value">{{ heading }}°</span>
        <span v-if="mode" class="strip__mode">{{ mode }}</span>
        <svg class="strip__scale" :viewBox="`0 0 ${STRIP.w} 46`">
          <path class="pointer" :transform="`translate(${STRIP.w / 2} 9)`" d="M0 0-6-9H6Z" />
          <g v-for="t in strip" :key="t.at">
            <line :class="t.label ? 'mark mark--major' : 'mark'" :x1="t.x" :x2="t.x" y1="12" :y2="t.label ? 24 : 19" />
            <text v-if="t.label && t.x > 14 && t.x < STRIP.w - 14" :class="['num', { 'num--cardinal': t.cardinal, 'num--north': t.north }]" :x="t.x" y="37">{{ t.label }}</text>
          </g>
        </svg>
      </div>
      <div class="figures">
        <div v-for="f in figures" :key="f.label" class="figure" :class="f.level && `lvl--${f.level}`">
          <span class="figure__label">{{ f.label }}</span>
          <span class="figure__value">{{ f.value }}<small>{{ f.unit }}</small></span>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.deck { flex: 1 1 340px; min-width: 0; min-height: 0; overflow: hidden; --tone: var(--gauge); --ink: var(--color-lifted); }
.lvl--warn { --tone: var(--color-warning); --ink: var(--color-warning-text); }
.lvl--bad { --tone: var(--color-danger); --ink: var(--color-danger-text); }
svg { display: block; overflow: visible; }
.face { fill: var(--color-gray-black); stroke: var(--color-edge); stroke-width: 1.5; }
.earth { fill: color-mix(in srgb, var(--color-warning) 28%, transparent); }
.mark { stroke: var(--color-text-dim); stroke-width: 1.4; }
.mark--major { stroke: var(--color-lifted); stroke-width: 2.4; }
.track { fill: var(--color-edge-faint); }
.fill { fill: var(--tone); }
.pointer { fill: var(--color-primary); }
.craft { fill: none; stroke: var(--color-primary-tint); stroke-width: 2; stroke-linejoin: round; }
/* The look's colour, a little lighter and as bright in every look. At most 1 fits in a colour, so the filter brings it up. */
.tint {
  --hue: color-mix(in srgb, var(--color-primary) 85%, white);
  --even: calc(var(--craft, 0.5) / (0.2126 * r + 0.7152 * g + 0.0722 * b));
  flood-color: color(from var(--hue) srgb calc(r * var(--even)) calc(g * var(--even)) calc(b * var(--even)));
}
.ship { opacity: 0.9; }
.readout { fill: var(--color-background); stroke: var(--color-primary); stroke-width: 2; }
text { fill: var(--color-text); font-size: 16px; font-variant-numeric: tabular-nums; text-anchor: middle; dominant-baseline: central; }
.num { font-weight: 600; }
.num--end { text-anchor: end; }
.num--start { text-anchor: start; }
.num--cardinal { font-size: 23px; font-weight: 700; fill: var(--color-lifted); }
.num--north { fill: var(--color-primary-tint); }
.note { font-size: 15px; fill: var(--color-text-dim); }
.note--start { text-anchor: start; }
.note--end { text-anchor: end; }
.name { font-family: var(--display); font-size: 12px; letter-spacing: 0.06em; }
.small { font-size: 15px; font-weight: 700; fill: var(--ink); }
.small--end { font-weight: 600; text-anchor: end; fill: var(--color-text); }
.value { font-size: 28px; font-weight: 700; fill: var(--color-strong); }
.value--g { font-size: 20px; fill: var(--ink); }

.small-deck { display: flex; flex-direction: column; justify-content: space-evenly; gap: 8px; height: 100%; }
.small-deck--row { flex-direction: row; align-items: center; gap: 24px; }
.small-deck--row > * { flex: 1 1 0; }
.strip__mode { position: absolute; top: 8px; right: 0; font-size: 12px; color: var(--color-text-dim); }
.strip { position: relative; display: grid; justify-items: center; min-width: 0; }
.strip__value { padding: 0 14px; font-size: 22px; font-weight: 700; line-height: 32px; font-variant-numeric: tabular-nums; color: var(--color-strong); background: var(--color-background); border: 2px solid var(--color-primary); border-radius: 6px; }
.strip__scale { width: 100%; max-width: 420px; max-height: 64px; }
.strip__scale text { font-size: 12px; }
.strip__scale .num--cardinal { font-size: 15px; }
.figures { display: grid; grid-template-columns: repeat(auto-fit, minmax(56px, 1fr)); gap: 6px 8px; }
.figure { display: grid; min-width: 0; }
.figure__label { overflow: hidden; font-size: 12px; text-overflow: ellipsis; white-space: nowrap; color: var(--color-text-dim); }
.figure__value { font-size: 18px; font-weight: 700; line-height: 1.25; font-variant-numeric: tabular-nums; white-space: nowrap; color: var(--ink); }
.figure__value small { margin-left: 2px; font-size: 11px; font-weight: 400; color: var(--color-text-dim); }
</style>
