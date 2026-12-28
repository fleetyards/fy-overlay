<script lang="ts">
import { level, shieldLevel, type Level } from "../lib/ship";
import { byShip, memberView, whereabouts, type SquadStatus } from "../lib/squad";

export type HudMember = ReturnType<typeof memberView> & { values: { key: string; value: number | null; level: Level }[] };
</script>

<script setup lang="ts">
// The squad in the vitals HUD, for members who share a status, by the ship they
// used: one line each with every value in a fixed column, or a grid of small
// cells for a large squad.
import { computed, ref, watch } from "vue";
import { faBurst, faServer } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import HudRaid from "./HudRaid.vue";

const props = defineProps<{ squad: SquadStatus; now: number }>();

// With the player, a team of 10.
const MAX_ROWS = 9;
// More would cover the game. Members who need help always make it in.
const MAX_CELLS = 40;

const others = computed(() =>
  (props.squad.squad?.members ?? [])
    .filter((m) => m.id !== props.squad.me && m.status)
    .map((m) => memberView(m, props.now, props.squad.shard)),
);

// Back to lines only at one below the limit, or one member coming and going
// would switch the HUD back and forth.
const raid = ref(false);
watch(
  () => others.value.length,
  (n) => {
    if (n > MAX_ROWS) raid.value = true;
    else if (n < MAX_ROWS) raid.value = false;
  },
  { immediate: true },
);

const shown = computed<HudMember[]>(() => {
  const rank = (m: (typeof others.value)[number]) => (m.needsHelp ? 0 : m.quiet ? 2 : 1);
  const chosen = new Set([...others.value].sort((a, b) => rank(a) - rank(b)).slice(0, MAX_CELLS));
  // In the usual order: a member only moves when someone comes, goes or changes ships.
  return others.value
    .filter((m) => chosen.has(m))
    .map((m) => ({
      ...m,
      values: [
        { key: "health", value: m.health, level: level(m.health) },
        { key: "hull", value: m.hull, level: level(m.hull) },
        { key: "shield", value: m.shields, level: shieldLevel(m.shields) },
      ],
    }));
});

const groups = computed(() => byShip(shown.value).map((g) => ({ ...g, where: g.key ? whereabouts(g.members) : null })));

const num = (v: number | null) => (v === null ? "–" : Math.round(v * 100));
</script>

<template>
  <div v-if="shown.length" class="mates">
    <HudRaid v-if="raid" :members="shown" :total="others.length" />
    <template v-else>
      <div v-for="(g, i) in groups" :key="g.key" class="crew">
        <div class="crew__head caps">
          <span class="crew__ship" :class="{ 'crew__ship--where': g.where }">
            <span class="crew__name">{{ g.label }}</span>
            <template v-if="g.where"><span class="crew__place">{{ g.where.name }}</span><span v-if="g.where.left" class="crew__left">{{ g.where.left }}</span></template>
          </span>
          <template v-if="i === 0"><span>HP</span><span>Hull</span><span>Shd</span></template>
        </div>
        <div v-for="m in g.members" :key="m.id" class="mate" :class="{ 'mate--quiet': m.quiet }">
          <span class="mate__name" :class="{ 'is-bad': m.underFire && !m.needsHelp }">
            <FaIcon v-if="m.underFire && !m.needsHelp" :icon="faBurst" class="mate__fire" /> {{ m.name }}
            <FaIcon v-if="m.sameServer === false" :icon="faServer" class="mate__away is-warn" title="On another server" />
          </span>
          <span v-if="m.quiet" class="mate__state mate__state--all">{{ m.state.text }}</span>
          <template v-else>
            <span v-for="v in m.needsHelp || m.onFoot ? m.values.slice(0, 1) : m.values" :key="v.key" class="mate__value" :class="v.level && `is-${v.level}`">
              {{ num(v.value) }}
              <span class="mate__bar"><span :style="{ width: `${(v.value ?? 0) * 100}%` }" /></span>
            </span>
            <span v-if="m.needsHelp" class="mate__state" :class="m.state.tone === 'danger' ? 'is-bad' : 'is-warn'">
              {{ m.state.tone === "danger" ? "Dead" : "Down" }} {{ m.downFor }}
            </span>
            <span v-else-if="m.onFoot" class="mate__state">On foot</span>
          </template>
        </div>
      </div>
    </template>
    <p v-if="others.length > shown.length" class="mates__more">+{{ others.length - shown.length }} more</p>
  </div>
</template>

<style scoped>
.mates { display: grid; gap: 9px; }
.mate__away { margin-left: 4px; font-size: 10px; }
.crew { display: grid; gap: 7px; }
.crew__head,
.mate {
  display: grid;
  grid-template-columns: minmax(0, 1fr) repeat(3, 33px);
  column-gap: 6px;
  align-items: center;
  text-align: center;
}
.crew__head { color: var(--hud-dim); }
.crew__head.caps { letter-spacing: 0.06em; }
.crew__ship { display: flex; grid-column: 1; gap: 8px; align-items: baseline; line-height: 13px; text-align: left; white-space: nowrap; }
.crew__name { overflow: hidden; text-overflow: ellipsis; }
.crew__place { flex: 1 1 0; min-width: 45%; overflow: hidden; font-family: "Open Sans", sans-serif; font-size: 12px; letter-spacing: 0; text-align: right; text-overflow: ellipsis; text-transform: none; }
.crew__left { flex: none; font-size: 12px; letter-spacing: 0; color: var(--hud-ink); }
/* Without the columns' names beside it, the ship has the whole line. With a place it needs it, and they go below. */
.crew__ship:last-child,
.crew__ship--where { grid-column: 1 / -1; }
.crew__ship--where + span { grid-column: 2; margin-top: 7px; }
.crew__ship--where ~ span { margin-top: 7px; }

.mate { min-height: 21px; }
.mate--quiet { opacity: 0.65; }
.mate__name { overflow: hidden; font-size: 14px; line-height: 17px; text-align: left; text-overflow: ellipsis; white-space: nowrap; }
.mate__fire { font-size: 10px; animation: hud-blink 0.8s ease-in-out infinite; }
.mate__state { grid-column: 3 / 5; font-size: 12px; font-weight: 400; white-space: nowrap; color: var(--hud-dim); }
.mate__state--all { grid-column: 2 / 5; }
.mate__state.is-warn,
.mate__state.is-bad { font-weight: 600; }

.mate__value { display: grid; gap: 4px; font-family: var(--hud-display); font-size: 13px; }
.mate__bar { display: flex; height: 4px; background: var(--hud-off); }
.mate__bar span { background: var(--hud-bar); transition: width 0.25s linear; }
.is-warn .mate__bar span,
.is-bad .mate__bar span { background: currentColor; }
.mates__more { margin: 0; font-size: 12px; font-weight: 400; color: var(--hud-dim); }
</style>
