<script lang="ts">
import { crews, memberView } from "../lib/squad";

export type HudMember = ReturnType<typeof memberView>;

// In CSS pixels; the styles take them from here, so what fits is known up front.
const HEAD = 18;
const CREW = 23;
const ROW = 25;
const MORE = 19;

/** How many members the list has room for, and which. Who needs help always comes before the others. */
export function fitting(members: HudMember[], height: number): HudMember[] {
  const rank = (m: HudMember) => (m.needsHelp ? 0 : m.quiet ? 2 : 1);
  const order = [...members].sort((a, b) => rank(a) - rank(b));
  for (let n = members.length; n > 1; n--) {
    const chosen = new Set(order.slice(0, n));
    // In the usual order: a member only moves when someone comes, goes or changes ships.
    const shown = members.filter((m) => chosen.has(m));
    const groups = crews(shown);
    const heads = groups.length > 1 || groups[0]?.key ? groups.length : 0;
    if (HEAD + heads * CREW + n * ROW + (n < members.length ? MORE : 0) <= height) return shown;
  }
  return order.slice(0, 1);
}
</script>

<script setup lang="ts">
// The squad list of the HUD: one line for each member who shares a status, the
// same for two of them as for forty. How wide the list is says how much each
// line tells, health always first; how tall, how many lines there are.
import { computed } from "vue";
import { faBurst, faServer } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { level, pulseLevel, shieldLevel, shipLabel, type Level } from "../lib/ship";
import { whereabouts } from "../lib/squad";

const props = defineProps<{ members: HudMember[]; total: number; width: number }>();

// From this width on, the list has room for them.
const SHIP = 260;
const OXYGEN = 380;
const PULSE = 430;
const PLACE = 520;

const wide = computed(() => ({ ship: props.width >= SHIP, oxygen: props.width >= OXYGEN, pulse: props.width >= PULSE, place: props.width >= PLACE }));
/** The columns with numbers after the health. */
const extra = computed(() => (wide.value.ship ? 2 : 0) + Number(wide.value.oxygen) + Number(wide.value.pulse));
const columns = computed(() => {
  const numbers = extra.value ? ` repeat(${extra.value}, 33px)` : "";
  return `minmax(0, 1fr) 46px${numbers}${wide.value.place ? " minmax(0, 1fr)" : ""}`;
});

interface Value { key: string; text: string; share: number | null; level: Level }
const percent = (key: string, share: number | null, level: Level): Value => ({ key, share, level, text: share === null ? "–" : String(Math.round(share * 100)) });

const groups = computed(() => {
  const all = crews(props.members);
  const heads = all.length > 1 || !!all[0]?.key;
  return all.map((g) => ({
    key: g.key,
    label: heads ? g.label : null,
    // With a column for the places, each line has its own.
    where: g.key && !wide.value.place ? whereabouts(g.members) : null,
    members: g.members.map((m) => ({
      ...m,
      health: percent("health", m.health, level(m.health)),
      ship: m.onFoot ? [] : [percent("hull", m.hull, level(m.hull)), percent("shield", m.shields, shieldLevel(m.shields))],
      body: [
        ...(wide.value.oxygen ? [percent("oxygen", m.oxygen, level(m.oxygen))] : []),
        ...(wide.value.pulse ? [{ key: "pulse", share: null, level: pulseLevel(m.pulse), text: m.pulse ? String(Math.round(m.pulse)) : "–" }] : []),
      ],
      down: m.needsHelp ? `${m.state.tone === "danger" ? "Dead" : "Down"} ${m.downFor}` : "",
      tone: m.state.tone === "danger" ? "bad" : "warn",
      // A crew's ship is said above it.
      aboard: !g.key && m.lastShip ? shipLabel(m.lastShip) : null,
      going: m.jump ? `${m.jump.to ?? "Quantum travel"} ${m.jump.left}` : m.place,
    })),
  }));
});
</script>

<template>
  <div class="list" :style="{ '--columns': columns, '--head': `${HEAD}px`, '--crew': `${CREW}px`, '--row': `${ROW}px`, '--more': `${MORE}px` }">
    <div class="line line--head caps">
      <span class="line__title">Squad {{ total }}</span>
      <span class="line__hp">HP</span>
      <template v-if="wide.ship"><span>Hull</span><span>Shd</span></template>
      <span v-if="wide.oxygen">O₂</span>
      <span v-if="wide.pulse">BPM</span>
      <span v-if="wide.place" class="line__place">Place</span>
    </div>
    <template v-for="g in groups" :key="g.key">
      <div v-if="g.label" class="crew caps">
        <span class="crew__name">{{ g.label }}</span>
        <template v-if="g.where"><span class="crew__place">{{ g.where.name }}</span><span v-if="g.where.left" class="crew__left">{{ g.where.left }}</span></template>
      </div>
      <div v-for="m in g.members" :key="m.id" class="line" :class="{ 'line--quiet': m.quiet, [`line--${m.tone}`]: m.needsHelp }">
        <span class="line__who">
          <span class="line__name" :class="{ 'is-bad': m.underFire && !m.needsHelp }">
            <FaIcon v-if="m.underFire && !m.needsHelp" :icon="faBurst" class="line__fire" title="Under fire" /> {{ m.name }}
            <FaIcon v-if="m.sameServer === false" :icon="faServer" class="line__away is-warn" title="On another server" />
          </span>
          <span v-if="m.aboard" class="line__ship">{{ m.aboard }}</span>
        </span>
        <span v-if="m.quiet" class="line__state" :style="{ gridColumn: `span ${1 + extra}` }">{{ extra ? m.state.text : "–" }}</span>
        <template v-else>
          <span v-if="m.needsHelp && !extra" class="line__state" :class="`is-${m.tone}`">{{ m.downFor || m.down }}</span>
          <span v-else class="value value--main" :class="m.health.level && `is-${m.health.level}`">
            {{ m.health.text }}<span class="value__bar"><span :style="{ width: `${(m.health.share ?? 0) * 100}%` }" /></span>
          </span>
          <span v-if="m.needsHelp && extra" class="line__state" :class="`is-${m.tone}`" :style="{ gridColumn: `span ${extra}` }">{{ m.down }}</span>
          <template v-else-if="extra">
            <span v-if="m.onFoot" class="line__state" style="grid-column: span 2">On foot</span>
            <span v-for="v in [...m.ship, ...m.body]" :key="v.key" class="value" :class="v.level && `is-${v.level}`">
              {{ v.text }}<span v-if="v.key !== 'pulse'" class="value__bar"><span :style="{ width: `${(v.share ?? 0) * 100}%` }" /></span>
            </span>
          </template>
        </template>
        <span v-if="wide.place" class="line__place">{{ m.going }}</span>
      </div>
    </template>
    <p v-if="total > members.length" class="more">+{{ total - members.length }} more</p>
  </div>
</template>

<style scoped>
.line {
  display: grid;
  grid-template-columns: var(--columns);
  column-gap: 6px;
  align-items: center;
  box-sizing: border-box;
  height: var(--row);
  text-align: center;
  white-space: nowrap;
}
.line--head { height: var(--head); align-items: start; color: var(--hud-dim); }
.line--head.caps { letter-spacing: 0.06em; }
.line__title { text-align: left; }
.line__hp { color: var(--hud-ink); }
.line--quiet { opacity: 0.6; }
/* Whoever needs help stands out of a long list. */
.line--warn,
.line--bad { margin: 0 -8px; padding: 0 8px; background: rgb(255 154 74 / 0.2); border-radius: 4px; }
.line--bad { background: rgb(240 131 142 / 0.22); }

/* The ship goes to a second line that doesn't show when the name needs the room. */
.line__who { display: flex; flex-wrap: wrap; column-gap: 7px; align-items: baseline; height: 19px; overflow: hidden; text-align: left; }
.line__name { max-width: 100%; overflow: hidden; font-size: 14px; line-height: 19px; text-overflow: ellipsis; }
.line__ship { flex: 1 1 52px; min-width: 0; overflow: hidden; font-size: 11px; font-weight: 400; line-height: 19px; text-overflow: ellipsis; color: var(--hud-dim); }
.line__fire { font-size: 10px; animation: hud-blink 0.8s ease-in-out infinite; }
.line__away { margin-left: 4px; font-size: 10px; }
.line__state { font-size: 12px; font-weight: 400; color: var(--hud-dim); }
.line__state.is-warn,
.line__state.is-bad { font-weight: 700; }
.line__place { overflow: hidden; padding-left: 6px; font-weight: 400; text-align: left; text-overflow: ellipsis; color: var(--hud-dim); }

.value { display: grid; gap: 3px; font-family: var(--hud-display); font-size: 11px; font-weight: 400; }
.value__bar { display: flex; height: 3px; background: var(--hud-off); }
.value__bar span { background: var(--hud-bar); transition: width 0.25s linear; }
.value--main { font-size: 14px; font-weight: 600; }
.value--main .value__bar { height: 5px; }
.is-warn .value__bar span,
.is-bad .value__bar span { background: currentColor; }

.crew { display: flex; gap: 8px; align-items: flex-end; box-sizing: border-box; height: var(--crew); padding-bottom: 3px; line-height: 13px; white-space: nowrap; color: var(--hud-dim); }
.crew__name { overflow: hidden; text-overflow: ellipsis; }
.crew__place { flex: 1 1 0; min-width: 45%; overflow: hidden; font-family: "Open Sans", sans-serif; font-size: 12px; letter-spacing: 0; text-align: right; text-overflow: ellipsis; text-transform: none; }
.crew__left { flex: none; font-size: 12px; letter-spacing: 0; color: var(--hud-ink); }
.more { box-sizing: border-box; height: var(--more); margin: 0; padding-top: 6px; font-size: 12px; font-weight: 400; color: var(--hud-dim); }
</style>
