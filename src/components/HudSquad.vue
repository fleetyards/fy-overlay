<script setup lang="ts">
// The squad list of the HUD, as raid frames: a tile for each member who shares
// a status, in a box with the ship they are in or were in last. The tile fills
// with their health; the ship has its own at the top of the box. It is the same for two
// members as for forty: the size of the list only says how many tiles fit.
import { computed } from "vue";
import { faBurst, faHeartPulse, faLungs, faServer, faShieldHalved, faShuttleSpace } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { level, pulseLevel, shieldLevel } from "../lib/ship";
import { byShip, type memberView } from "../lib/squad";

type Member = ReturnType<typeof memberView>;
type Group = ReturnType<typeof byShip<Member>>[number];

const props = defineProps<{ members: Member[]; width: number; height: number }>();

// In CSS pixels; the styles take them from here, so what fits is known up front.
const HEAD = 17;
const MORE = 18;
const GAP = 3;
const BETWEEN = 8;
const NARROWEST = 142;
const SHIP = 37;
const NO_SHIP = 20;
/** Under the last tile of a box, with its borders. */
const FOOT = GAP + 2;
const TILE = 37;
const PLACE = 13;

/** Whether anybody shares where they are. Without that, no tile keeps a line for it. */
const withPlace = computed(() => props.members.some((m) => m.place || m.jump?.to));
const tile = computed(() => TILE + (withPlace.value ? PLACE : 0));
const count = computed(() => Math.max(1, Math.floor((props.width + BETWEEN) / (NARROWEST + BETWEEN))));

/**
 * The groups in columns of at most this height, or null when they need more. A
 * crew only goes on in the next column, under its ship again, when it is too
 * long for one.
 */
function columns(groups: Group[], height: number): Group[][] | null {
  const result: Group[][] = [[]];
  let used = 0;
  for (const g of groups) {
    const head = g.key ? SHIP : NO_SHIP;
    const fits = (space: number) => Math.floor((space - head - FOOT) / (tile.value + GAP));
    let rest = g.members;
    while (rest.length) {
      const start = used ? used + BETWEEN : 0;
      const room = fits(height - start);
      if (used && (room < 1 || (room < rest.length && fits(height) >= rest.length))) {
        if (result.length === count.value) return null;
        result.push([]);
        used = 0;
        continue;
      }
      if (room < 1) return null;
      const part = rest.slice(0, room);
      result[result.length - 1].push({ ...g, members: part });
      used = start + head + part.length * (tile.value + GAP) + FOOT;
      rest = rest.slice(part.length);
    }
  }
  return result;
}

/** Who there is room for. Who needs help always comes before the others. */
const shown = computed(() => {
  const all = byShip(props.members);
  const space = props.height - HEAD;
  const rank = (m: Member) => (m.needsHelp ? 0 : m.quiet ? 2 : 1);
  const order = all.flatMap((g) => g.members).sort((a, b) => rank(a) - rank(b));
  for (let n = order.length; n > 0; n--) {
    const chosen = new Set(order.slice(0, n));
    // In the usual order: a member only moves when someone comes, goes or changes ships.
    const groups = all.map((g) => ({ ...g, members: g.members.filter((m) => chosen.has(m)) })).filter((g) => g.members.length);
    const most = n < order.length ? space - MORE : space;
    if (!columns(groups, most) && n > 1) continue;
    // Columns of about the same length rather than a full one beside an empty one.
    for (let height = SHIP + tile.value + GAP + FOOT; height < most; height += GAP) {
      const even = columns(groups, height);
      if (even) return { columns: even, left: order.length - n };
    }
    return { columns: columns(groups, most) ?? [groups], left: order.length - n };
  }
  return { columns: [], left: 0 };
});

const percent = (share: number | null) => (share === null ? "–" : String(Math.round(share * 100)));

/** Each ship by its type, as those aboard report it. Of two of a type, the worse values count. */
const ships = computed(() => {
  const lowest = (values: (number | null)[]) => values.reduce((a, b) => (a === null ? b : b === null ? a : Math.min(a, b)), null);
  return new Map(
    byShip(props.members).map((g) => {
      const aboard = g.members.filter((m) => !m.onFoot && !m.quiet);
      const hull = lowest(aboard.map((m) => m.hull));
      const shields = lowest(aboard.map((m) => m.shields));
      return [
        g.key,
        {
          empty: !aboard.length,
          underFire: aboard.some((m) => m.underFire),
          gauges: [
            { key: "hull", icon: faShuttleSpace, share: hull, level: level(hull) },
            { key: "shields", icon: faShieldHalved, share: shields, level: shieldLevel(shields) },
          ],
        },
      ];
    }),
  );
});

function view(m: Member) {
  const down = m.state.tone === "danger" ? "bad" : "warn";
  return {
    tone: m.needsHelp ? down : m.quiet ? "" : level(m.health),
    // Without a line for places, a jump goes where the state would be.
    state: m.needsHelp ? `${down === "bad" ? "Dead" : "Down"} ${m.downFor}` : m.quiet ? m.state.text : m.onFoot ? "On foot" : m.jump && !withPlace.value ? `Jump ${m.jump.left}` : "",
    going: m.jump ? { name: m.jump.to ?? "Quantum travel", left: m.jump.left } : { name: m.place ?? "", left: "" },
  };
}
const shownColumns = computed(() =>
  shown.value.columns.map((c) => c.map((g) => ({ ...g, ship: g.key ? ships.value.get(g.key) : null, members: g.members.map((m) => ({ ...m, ...view(m) })) }))),
);

const sizes = computed(() => ({
  "--columns": count.value,
  "--gap": `${GAP}px`,
  "--between": `${BETWEEN}px`,
  "--head": `${HEAD}px`,
  "--more": `${MORE}px`,
  "--ship": `${SHIP}px`,
  "--no-ship": `${NO_SHIP}px`,
  "--tile": `${tile.value}px`,
}));
</script>

<template>
  <div :style="sizes">
    <p class="head caps">Squad {{ members.length }}</p>
    <div class="columns">
      <div v-for="(column, i) in shownColumns" :key="i" class="column">
        <section v-for="g in column" :key="g.key" class="crew">
          <div v-if="g.ship" class="ship" :class="{ 'ship--fire': g.ship.underFire }">
            <div class="ship__name">
              <span class="cut">{{ g.label }}</span>
              <FaIcon v-if="g.ship.underFire" :icon="faBurst" class="ship__burst is-bad" title="Under fire" />
            </div>
            <div v-if="g.ship.empty" class="ship__nobody">Nobody aboard</div>
            <div v-else class="ship__gauges">
              <span v-for="v in g.ship.gauges" :key="v.key" class="gauge" :class="v.level && `is-${v.level}`">
                <FaIcon :icon="v.icon" /><span class="gauge__value">{{ percent(v.share) }}</span>
                <span class="gauge__bar"><span :style="{ width: `${(v.share ?? 0) * 100}%` }" /></span>
              </span>
            </div>
          </div>
          <div v-else class="no-ship">{{ g.label }}</div>

          <div v-for="m in g.members" :key="m.id" class="mate" :class="[m.tone && `mate--${m.tone}`, { 'mate--quiet': m.quiet, 'mate--help': m.needsHelp }]">
            <div class="mate__health">
              <span class="mate__fill" :style="{ width: `${(m.quiet ? 0 : (m.health ?? 0)) * 100}%` }" />
              <div class="mate__name">
                <span class="cut">{{ m.name }}</span>
                <FaIcon v-if="m.sameServer === false" :icon="faServer" class="mate__away" title="On another server" />
                <span class="mate__percent">{{ m.quiet ? "–" : percent(m.health) }}</span>
              </div>
              <div v-if="withPlace" class="mate__place"><span class="cut">{{ m.going.name }}</span><span>{{ m.going.left }}</span></div>
            </div>
            <div class="mate__readings">
              <span class="mate__state cut" :class="m.needsHelp && `is-${m.tone}`">{{ m.state }}</span>
              <template v-if="!m.quiet">
                <span :class="level(m.oxygen) && `is-${level(m.oxygen)}`"><FaIcon :icon="faLungs" /> {{ percent(m.oxygen) }}</span>
                <span v-if="!m.needsHelp" class="mate__pulse" :class="pulseLevel(m.pulse) && `is-${pulseLevel(m.pulse)}`"><FaIcon :icon="faHeartPulse" /> {{ m.pulse ? Math.round(m.pulse) : "–" }}</span>
              </template>
            </div>
          </div>
        </section>
      </div>
    </div>
    <p v-if="shown.left" class="more">+{{ shown.left }} more</p>
  </div>
</template>

<style scoped>
.head { height: var(--head); margin: 0; color: var(--hud-dim); }
.more { box-sizing: border-box; height: var(--more); margin: 0; padding-top: 6px; font-size: 12px; font-weight: 400; color: var(--hud-dim); }
.columns { display: grid; grid-template-columns: repeat(var(--columns), minmax(0, 1fr)); gap: var(--between); align-items: start; }
.column { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--between); }
/* One box around a ship and its crew: who belongs where has to be seen, not read. */
.crew { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--gap); padding-bottom: var(--gap); overflow: hidden; background: rgb(122 130 136 / 0.14); border: 1px solid rgb(122 130 136 / 0.7); border-radius: 6px; }
.cut { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.fa-icon { flex: none; font-size: 9px; color: var(--hud-dim); }
.is-warn .fa-icon,
.is-bad .fa-icon,
.fa-icon.is-bad { color: inherit; }

.ship { box-sizing: border-box; height: var(--ship); padding: 3px 8px 0; background: var(--hud-ship); }
.ship--fire { box-shadow: inset 0 0 0 2px var(--hud-bad); border-radius: 5px 5px 0 0; }
.ship .fa-icon,
.ship .ship__nobody { color: color-mix(in srgb, var(--hud-ink) 80%, var(--hud-ship)); }
.ship .is-warn .fa-icon,
.ship .is-bad .fa-icon { color: inherit; }
.ship__name { display: flex; gap: 6px; align-items: center; justify-content: space-between; height: 15px; font-size: 12px; line-height: 15px; }
.ship .ship__burst { font-size: 11px; color: var(--hud-bad); animation: hud-blink 0.8s ease-in-out infinite; }
.ship__nobody { font-size: 11px; font-weight: 400; line-height: 14px; color: var(--hud-dim); }
.ship__gauges { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.gauge { display: flex; gap: 3px; align-items: center; min-width: 0; height: 14px; font-size: 11px; }
.gauge__value { flex: none; width: 21px; }
.gauge__bar { flex: 1; height: 5px; background: rgb(8 10 12 / 0.55); }
.gauge__bar span { display: block; height: 100%; background: var(--hud-ship-bar); transition: width 0.25s linear; }
.is-warn .gauge__bar span,
.is-bad .gauge__bar span { background: currentColor; }
.no-ship { height: var(--no-ship); padding: 0 8px; font-size: 12px; line-height: 20px; background: rgb(122 130 136 / 0.3); }

/* The fills are dark enough for white text on them. */
.mate { --fill: var(--hud-mate); position: relative; display: flex; flex-direction: column; box-sizing: border-box; height: var(--tile); margin: 0 3px; overflow: hidden; background: rgb(8 10 12 / 0.75); border-radius: 4px; }
.mate--warn { --fill: #a3541a; }
.mate--bad { --fill: #a8323f; }
.mate--quiet { opacity: 0.6; }
/* A frame around whoever needs help, over the fill. */
.mate--help::after { content: ""; position: absolute; inset: 0; border: 2px solid var(--hud-bad); border-radius: 4px; }
.mate--help.mate--warn::after { border-color: var(--hud-warn); }
.mate--help.mate--warn .mate__health { background: rgb(255 154 74 / 0.22); }
.mate--help.mate--bad .mate__health { background: rgb(240 131 142 / 0.28); }

.mate__health { position: relative; flex: 1; min-height: 0; padding: 2px 6px 0; background: rgb(122 130 136 / 0.24); }
.mate__fill { position: absolute; inset: 0 auto 0 0; background: var(--fill); transition: width 0.25s linear; }
.mate__name { position: relative; display: flex; gap: 5px; align-items: center; height: 18px; font-size: 13.5px; font-weight: 700; line-height: 18px; color: #fff; }
.mate__percent { margin-left: auto; font-family: var(--display); font-size: 13px; font-weight: 600; }
.mate__name .mate__away { font-size: 10px; color: inherit; }
.mate__place { position: relative; display: flex; gap: 5px; justify-content: space-between; height: 13px; font-size: 11px; font-weight: 400; line-height: 13px; }

.mate__readings { display: flex; flex: none; gap: 6px; height: 16px; padding: 0 6px; font-size: 10.5px; line-height: 15px; white-space: nowrap; }
.mate__state { flex: 1; font-weight: 400; color: var(--hud-dim); }
.mate--help .mate__state { font-weight: 700; }
.mate__pulse { min-width: 30px; text-align: right; }
</style>
