<script lang="ts">
import { crews, memberView } from "../lib/squad";

export type HudMember = ReturnType<typeof memberView>;

// In CSS pixels; the styles take them from here, so what fits is known up front.
const HEAD = 17;
const MORE = 18;
const GAP = 4;
const NARROWEST = 138;
const TILE = 50;
const PLACE = 13;

/** Whether anybody shares where they are. Without that, no tile keeps a line for it. */
const placed = (members: HudMember[]) => members.some((m) => m.place || m.jump?.to);
const columnsIn = (width: number) => Math.max(1, Math.floor((width + GAP) / (NARROWEST + GAP)));

/** The members there is room for, crews together. Who needs help always comes before the others. */
export function fitting(members: HudMember[], width: number, height: number): HudMember[] {
  const tile = TILE + (placed(members) ? PLACE : 0) + GAP;
  const room = (space: number) => Math.max(1, Math.floor((space - HEAD + GAP) / tile)) * columnsIn(width);
  // In the usual order: a member only moves when someone comes, goes or changes ships.
  const all = crews(members);
  if (all.length <= room(height)) return all;
  const rank = (m: HudMember) => (m.needsHelp ? 0 : m.quiet ? 2 : 1);
  const chosen = new Set([...all].sort((a, b) => rank(a) - rank(b)).slice(0, room(height - MORE)));
  return all.filter((m) => chosen.has(m));
}
</script>

<script setup lang="ts">
// The squad list of the HUD, as raid frames: a tile for each member who shares
// a status, the same for two of them as for forty. The tile fills with their
// health, so that is what is seen first; the rest is written on and below it.
// The size of the list only says how many tiles there are beside and below
// each other.
import { computed } from "vue";
import { faBurst, faHeartPulse, faLungs, faServer, faShieldHalved, faShuttleSpace } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { level, pulseLevel, shieldLevel, shipLabel, type Level } from "../lib/ship";

const props = defineProps<{ members: HudMember[]; total: number; width: number }>();

const percent = (share: number | null) => (share === null ? "–" : String(Math.round(share * 100)));
const withPlace = computed(() => placed(props.members));

const tiles = computed(() =>
  props.members.map((m) => {
    const share = (key: string, icon: typeof faLungs, value: number | null, level: Level) => ({ key, icon, level, text: percent(value), share: value });
    const going = m.jump ? { name: m.jump.to ?? "Quantum travel", left: m.jump.left } : { name: m.place ?? "", left: "" };
    const ship = { name: m.lastShip ? shipLabel(m.lastShip) : "No ship yet", left: "" };
    const down = m.state.tone === "danger" ? "bad" : "warn";
    return {
      ...m,
      percent: percent(m.health),
      tone: m.needsHelp ? down : m.quiet ? "" : level(m.health),
      state: m.needsHelp || m.quiet ? { name: m.state.text, left: m.downFor } : null,
      // Without a line for places, a jump is still worth more than the ship's name.
      ship: !withPlace.value && m.jump ? going : ship,
      going,
      readings: [
        ...(m.onFoot ? [] : [share("hull", faShuttleSpace, m.hull, level(m.hull)), share("shields", faShieldHalved, m.shields, shieldLevel(m.shields))]),
        share("oxygen", faLungs, m.oxygen, level(m.oxygen)),
        { key: "pulse", icon: faHeartPulse, level: pulseLevel(m.pulse), text: m.pulse ? String(Math.round(m.pulse)) : "–", share: null },
      ],
    };
  }),
);

const sizes = computed(() => ({
  "--columns": columnsIn(props.width),
  "--gap": `${GAP}px`,
  "--head": `${HEAD}px`,
  "--more": `${MORE}px`,
  "--tile": `${TILE + (withPlace.value ? PLACE : 0)}px`,
}));
</script>

<template>
  <div :style="sizes">
    <p class="head caps">Squad {{ total }}</p>
    <div class="tiles">
      <div v-for="m in tiles" :key="m.id" class="mate" :class="[m.tone && `mate--${m.tone}`, { 'mate--quiet': m.quiet, 'mate--help': m.needsHelp, 'mate--fire': m.underFire }]">
        <div class="mate__health">
          <span class="mate__fill" :style="{ width: `${(m.quiet ? 0 : (m.health ?? 0)) * 100}%` }" />
          <div class="mate__line mate__line--name">
            <FaIcon v-if="m.underFire" :icon="faBurst" class="mate__fire" title="Under fire" />
            <span class="mate__text">{{ m.name }}</span>
            <FaIcon v-if="m.sameServer === false" :icon="faServer" class="mate__away" title="On another server" />
            <span class="mate__percent">{{ m.quiet ? "–" : m.percent }}</span>
          </div>
          <div class="mate__line" :class="{ 'mate__line--state': m.state }">
            <span class="mate__text">{{ (m.state ?? m.ship).name }}</span><span>{{ (m.state ?? m.ship).left }}</span>
          </div>
          <div v-if="withPlace" class="mate__line"><span class="mate__text">{{ m.going.name }}</span><span>{{ m.going.left }}</span></div>
        </div>
        <div class="mate__readings">
          <template v-if="!m.quiet">
            <span v-if="m.onFoot" class="mate__foot">On foot</span>
            <span v-for="r in m.readings" :key="r.key" class="reading" :class="r.level && `is-${r.level}`">
              <span><FaIcon :icon="r.icon" /> {{ r.text }}</span>
              <span v-if="r.share !== null" class="reading__bar" :style="{ width: `${r.share * 100}%` }" />
            </span>
          </template>
        </div>
      </div>
    </div>
    <p v-if="total > members.length" class="more">+{{ total - members.length }} more</p>
  </div>
</template>

<style scoped>
.head { height: var(--head); margin: 0; color: var(--hud-dim); }
.more { box-sizing: border-box; height: var(--more); margin: 0; padding-top: 6px; font-size: 12px; font-weight: 400; color: var(--hud-dim); }
.tiles { display: grid; grid-template-columns: repeat(var(--columns), minmax(0, 1fr)); gap: var(--gap); }

/* The fills are dark enough for white text on them. */
.mate { --fill: #2d6a9f; position: relative; display: flex; flex-direction: column; box-sizing: border-box; height: var(--tile); overflow: hidden; background: rgb(8 10 12 / 0.75); border-radius: 4px; }
.mate--warn { --fill: #a3541a; }
.mate--bad { --fill: #a8323f; }
.mate--quiet { --fill: #4a5157; opacity: 0.6; }
/* A frame around whoever needs something, over the fill. */
.mate--help::after,
.mate--fire::after { content: ""; position: absolute; inset: 0; border: 2px solid var(--hud-bad); border-radius: 4px; }
.mate--help.mate--warn::after { border-color: var(--hud-warn); }
.mate--help.mate--warn .mate__health { background: rgb(255 154 74 / 0.22); }
.mate--help.mate--bad .mate__health { background: rgb(240 131 142 / 0.28); }

.mate__health { position: relative; flex: 1; min-height: 0; padding: 2px 6px 0; background: rgb(122 130 136 / 0.24); }
.mate__fill { position: absolute; inset: 0 auto 0 0; background: var(--fill); transition: width 0.25s linear; }
.mate__line { position: relative; display: flex; gap: 5px; align-items: center; justify-content: space-between; height: 13px; font-size: 11px; font-weight: 400; line-height: 13px; white-space: nowrap; }
.mate__line--name { justify-content: flex-start; height: 18px; font-size: 13.5px; font-weight: 700; line-height: 18px; color: #fff; }
.mate__line--state { font-weight: 700; color: #fff; }
.mate__text { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.mate__percent { margin-left: auto; font-family: var(--hud-display); font-size: 13px; font-weight: 600; }
.mate__fire { flex: none; font-size: 11px; animation: hud-blink 0.8s ease-in-out infinite; }
.mate__away { flex: none; font-size: 10px; }

.mate__readings { display: flex; flex: none; justify-content: space-between; height: 16px; padding: 0 5px; font-size: 10.5px; line-height: 14px; white-space: nowrap; }
.mate__foot { font-weight: 400; color: var(--hud-dim); }
.reading { position: relative; }
.reading .fa-icon { font-size: 9px; color: var(--hud-dim); }
.reading.is-warn .fa-icon,
.reading.is-bad .fa-icon { color: inherit; }
.reading__bar { position: absolute; bottom: 0; left: 0; height: 2px; background: var(--hud-bar); }
.is-warn .reading__bar,
.is-bad .reading__bar { background: currentColor; }
</style>
