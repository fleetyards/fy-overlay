<script lang="ts">
import { level, shieldLevel, type Level } from "../lib/ship";
import { memberView, type SquadStatus } from "../lib/squad";

export type HudMember = ReturnType<typeof memberView> & { values: { key: string; value: number | null; level: Level }[] };
</script>

<script setup lang="ts">
// The squad in the vitals HUD, for members who share a status: one line each
// with every value in a fixed column, or a grid of small cells for a large squad.
import { computed, ref, watch } from "vue";
import { faBurst } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import HudRaid from "./HudRaid.vue";

const props = defineProps<{ squad: SquadStatus; now: number }>();

// With the player, a team of 10.
const MAX_ROWS = 9;
// More would cover the game. Members who need help always make it in.
const MAX_CELLS = 40;

const others = computed(() =>
  (props.squad.squad?.members ?? []).filter((m) => m.id !== props.squad.me && m.status).map((m) => memberView(m, props.now)),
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
  // In the usual order: a member only moves when someone comes or goes.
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

const num = (v: number | null) => (v === null ? "–" : Math.round(v * 100));
</script>

<template>
  <div v-if="shown.length" class="mates">
    <HudRaid v-if="raid" :members="shown" :total="others.length" />
    <template v-else>
      <div class="mates__head caps"><span>Squad</span><span>HP</span><span>Hull</span><span>Shd</span></div>
      <div
        v-for="m in shown"
        :key="m.id"
        class="mate"
        :class="{ 'mate--quiet': m.quiet }"
      >
        <span class="mate__name">{{ m.name }}</span>
        <span
          v-if="m.needsHelp || m.quiet"
          class="mate__line"
          :class="{ 'is-warn': m.state.tone === 'warning', 'is-bad': m.state.tone === 'danger' }"
        >{{ m.state.text }} {{ m.downFor }}</span>
        <span v-else class="mate__line" :class="{ 'is-bad': m.underFire }">
          <FaIcon v-if="m.underFire" :icon="faBurst" class="mate__fire" /> {{ m.ship }}
        </span>
        <span v-for="v in m.values" :key="v.key" class="mate__value" :class="v.level && `is-${v.level}`">
          {{ num(v.value) }}
          <span class="mate__bar"><span :style="{ width: `${(v.value ?? 0) * 100}%` }" /></span>
        </span>
      </div>
    </template>
    <p v-if="others.length > shown.length" class="mates__more">+{{ others.length - shown.length }} more</p>
  </div>
</template>

<style scoped>
.mates { display: grid; gap: 9px; }
.mates__head,
.mate {
  display: grid;
  grid-template-columns: minmax(0, 1fr) repeat(3, 33px);
  column-gap: 6px;
  text-align: center;
}
.mates__head { color: var(--hud-dim); }
.mates__head.caps { letter-spacing: 0.06em; }
.mates__head span:first-child { text-align: left; }

.mate { grid-template-rows: 17px 15px; align-items: center; }
.mate--quiet { opacity: 0.65; }
.mate__name,
.mate__line { grid-column: 1; overflow: hidden; text-align: left; text-overflow: ellipsis; white-space: nowrap; }
.mate__name { grid-row: 1; font-size: 14px; line-height: 17px; }
.mate__line { grid-row: 2; font-size: 12px; font-weight: 400; line-height: 15px; color: var(--hud-dim); }
.mate__line.is-warn,
.mate__line.is-bad { font-weight: 600; }
.mate__fire { font-size: 10px; animation: hud-blink 0.8s ease-in-out infinite; }

.mate__value { grid-row: 1 / 3; display: grid; gap: 4px; font-family: var(--hud-display); font-size: 13px; }
.mate__bar { display: flex; height: 4px; background: var(--hud-off); }
.mate__bar span { background: var(--hud-bar); transition: width 0.25s linear; }
.is-warn .mate__bar span,
.is-bad .mate__bar span { background: currentColor; }
.mates__more { margin: 0; font-size: 12px; font-weight: 400; color: var(--hud-dim); }
</style>
