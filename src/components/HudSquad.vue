<script setup lang="ts">
// The squad in the vitals HUD: one line per member who shares a status. Every
// value has a fixed column, so it can be read at a glance.
import { computed } from "vue";
import { faBurst } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { level, shieldLevel } from "../lib/ship";
import { memberView, type SquadStatus } from "../lib/squad";

const props = defineProps<{ squad: SquadStatus; now: number }>();

// More would cover the game. Members who need help always make it in.
const MAX_ROWS = 8;

const others = computed(() =>
  (props.squad.squad?.members ?? []).filter((m) => m.id !== props.squad.me && m.status).map((m) => memberView(m, props.now)),
);
const rows = computed(() => {
  const rank = (m: (typeof others.value)[number]) => (m.needsHelp ? 0 : m.quiet ? 2 : 1);
  const chosen = new Set([...others.value].sort((a, b) => rank(a) - rank(b)).slice(0, MAX_ROWS));
  // In the usual order: a line only moves when someone comes or goes.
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
  <div v-if="rows.length" class="mates">
    <div class="mates__head caps"><span>Squad</span><span>HP</span><span>Hull</span><span>Shd</span></div>
    <div
      v-for="m in rows"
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
    <p v-if="others.length > rows.length" class="mates__more">+{{ others.length - rows.length }} more</p>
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
