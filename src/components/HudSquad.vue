<script setup lang="ts">
// The squad in the vitals HUD: one card per member who shares a status. Every
// value has a fixed place, so it can be read at a glance.
import { computed } from "vue";
import { faBurst, faHeartPulse, faRocket, faShieldHalved } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { memberView, type SquadStatus } from "../lib/squad";

const props = defineProps<{ squad: SquadStatus; now: number }>();

// More would cover the game. Members who need help always make it in.
const MAX_CARDS = 8;

const others = computed(() =>
  (props.squad.squad?.members ?? []).filter((m) => m.id !== props.squad.me && m.status).map((m) => memberView(m, props.now)),
);
const cards = computed(() => {
  const rank = (m: (typeof others.value)[number]) => (m.needsHelp ? 0 : m.quiet ? 2 : 1);
  const chosen = new Set([...others.value].sort((a, b) => rank(a) - rank(b)).slice(0, MAX_CARDS));
  // In the usual order: a card only moves when someone comes or goes.
  return others.value.filter((m) => chosen.has(m));
});

const num = (v: number | null) => (v === null ? "–" : Math.round(v * 100));
const tone = (v: number | null) => (v === null ? "" : v > 0.6 ? "" : v > 0.3 ? "warn" : "bad");
</script>

<template>
  <div v-if="cards.length" class="mates">
    <div v-for="m in cards" :key="m.id" class="mate" :class="[`mate--${m.state.tone}`, { 'mate--quiet': m.quiet }]">
      <span class="mate__name">{{ m.name }}</span>
      <span class="mate__state">{{ m.needsHelp && m.downFor ? `${m.state.text} ${m.downFor}` : m.state.text }}</span>

      <span class="mate__value" :class="tone(m.health)"><FaIcon :icon="faHeartPulse" /> <b>{{ num(m.health) }}</b></span>
      <span class="mate__ship" :class="{ 'mate__ship--fire': m.underFire }">
        <FaIcon :icon="m.underFire ? faBurst : faRocket" :class="{ off: m.onFoot }" /> <span class="mate__ship-name">{{ m.ship }}</span>
      </span>
      <span class="mate__value" :class="tone(m.hull)"><span class="mate__key">Hull</span> <b>{{ num(m.hull) }}</b></span>
      <span class="mate__value mate__value--shield"><FaIcon :icon="faShieldHalved" /> <b>{{ num(m.shields) }}</b></span>
    </div>
    <p v-if="others.length > cards.length" class="mates__more">+{{ others.length - cards.length }} more</p>
  </div>
</template>

<style scoped>
.mates {
  display: grid;
  gap: 4px;
  font-size: 12px;
  line-height: 1.3;
  color: var(--color-text);
}
.mate {
  --tone: var(--color-gray-light);
  display: grid;
  grid-template-columns: 37px minmax(0, 1fr) 45px 37px;
  align-items: center;
  gap: 2px 8px;
  padding: 5px 10px 6px;
  background: rgb(0 0 0 / 0.72);
  border: 1px solid var(--color-edge);
  border-left: 3px solid var(--tone);
  border-radius: 8px;
}
.mate--success { --tone: var(--color-success); }
.mate--warning { --tone: var(--color-warning); border-color: rgb(250 104 0 / 0.7); }
.mate--danger { --tone: var(--color-danger); border-color: rgb(220 53 69 / 0.7); }
.mate--quiet { opacity: 0.65; }

/* First line: the name over the first two columns, the state over the rest. */
.mate__name {
  grid-column: 1 / 3;
  overflow: hidden;
  font-weight: 600;
  color: var(--color-lifted);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mate__state {
  grid-column: 3 / 5;
  font-family: var(--orbitron);
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-align: right;
  text-transform: uppercase;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
  color: var(--tone);
}
.mate--neutral .mate__state { color: var(--color-text-dim); }

.mate__value {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 4px;
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.mate__value b { font-weight: 600; color: var(--color-lifted); }
.mate__value .fa-icon { font-size: 10px; color: var(--color-gray-light); }
.mate__value--shield .fa-icon { color: var(--color-primary); }
.warn b, .warn .fa-icon { color: var(--color-warning); }
.bad b, .bad .fa-icon { color: #f0838e; }
.mate__key { font-size: 10.5px; color: var(--color-text-dim); }

.mate__ship {
  display: flex;
  align-items: baseline;
  gap: 5px;
  min-width: 0;
  font-size: 11.5px;
}
.mate__ship-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.mate__ship .fa-icon { flex: none; width: 12px; font-size: 10px; color: var(--color-gray-light); }
.mate__ship .off { visibility: hidden; }
.mate__ship--fire, .mate__ship--fire .fa-icon { color: #f0838e; font-weight: 600; }
.mate__ship--fire .fa-icon { animation: fire 0.8s ease-in-out infinite; }
@keyframes fire { 50% { opacity: 0.35; } }
@media (prefers-reduced-motion: reduce) { .mate__ship--fire .fa-icon { animation: none; } }

.mates__more { margin: 0; padding-left: 10px; font-size: 11px; color: var(--color-text); text-shadow: 0 0 3px #000; }
</style>
