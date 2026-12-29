<script setup lang="ts">
// The dashboard's panel with the contracts accepted in the game: the tracked one
// first, as the telemetry has it, then the others from the game's log.
import { computed } from "vue";
import { faCheck, faXmark } from "@fortawesome/free-solid-svg-icons";
import DashBar from "./DashBar.vue";
import FaIcon from "./FaIcon.vue";
import { openUrl } from "../lib/open";
import type { Mission, TrackedContract } from "../lib/telemetry";

const props = defineProps<{ missions: Mission[]; tracked: TrackedContract | undefined; timeLeft: string | null; on: (item: string) => boolean }>();

const isTracked = (m: Mission) => m.id === props.tracked?.contract_id || m.title === props.tracked?.title;
const mine = computed(() => props.missions.find((m) => m.state === "active" && isTracked(m)));
const others = computed(() => props.missions.filter((m) => m.state === "active" && m !== mine.value));
const finished = computed(() => props.missions.filter((m) => m.state !== "active"));
const ENDS = { completed: "Completed", failed: "Failed", withdrawn: "Abandoned" } as const;

/** The latest thing to do, "+2" if there is more. */
function next(m: Mission): string | null {
  const open = m.objectives.filter((o) => o.state === "active");
  return open.length ? open[open.length - 1].text + (open.length > 1 ? ` +${open.length - 1}` : "") : null;
}
const reputation = (m: Mission) => m.details?.reputation.map((r) => `${r.amount.toLocaleString("en")} rep${r.with ? ` ${r.with}` : ""}`).join(" · ");
function blueprints(m: Mission): string | null {
  const all = m.details?.blueprints ?? [];
  if (!all.length) return null;
  return all.length > 2 ? `${all.slice(0, 2).join(", ")} or ${all.length - 2} more` : all.join(" or ");
}
</script>

<template>
  <div class="contracts">
    <div v-if="tracked" class="contract">
      <div>
        <button v-if="mine?.details" class="contract__title lead" title="Open on Fleetyards" @click="openUrl(mine.details.url)">{{ tracked.title }}</button>
        <p v-else class="lead">{{ tracked.title }}</p>
        <p v-if="tracked.current_objective && on('Current objective')" class="sub">{{ tracked.current_objective.text }}</p>
      </div>
      <DashBar v-if="tracked.objectives_total && on('Objectives')" label="Objectives" :value="Math.min(1, tracked.objectives_completed / tracked.objectives_total)" :text="`${tracked.objectives_completed} of ${tracked.objectives_total}`" />
      <div v-if="timeLeft && on('Time left')" class="row"><span class="row__label">Time left</span><span class="row__value">{{ timeLeft }}</span></div>
      <template v-if="mine && on('Rewards')">
        <div v-if="reputation(mine)" class="reward"><span class="row__label">Reputation</span><span>{{ reputation(mine) }}</span></div>
        <div v-if="blueprints(mine)" class="reward" :title="mine.details?.blueprints.join('\n')"><span class="row__label">Can give</span><span>{{ blueprints(mine) }}</span></div>
      </template>
    </div>

    <section v-if="others.length && on('Other contracts')">
      <div class="row__label">{{ tracked ? "Also accepted" : "Accepted" }}</div>
      <ul>
        <li v-for="m in others" :key="m.id">
          <button v-if="m.details" class="contract__title" title="Open on Fleetyards" @click="openUrl(m.details.url)">{{ m.title }}</button>
          <span v-else class="contract__title">{{ m.title }}</span>
          <span v-if="next(m) && on('Current objective')" class="sub">{{ next(m) }}</span>
          <template v-if="on('Rewards')">
            <span v-if="reputation(m)" class="gain">{{ reputation(m) }}</span>
            <span v-if="blueprints(m)" class="gain" :title="m.details?.blueprints.join('\n')">Can give {{ blueprints(m) }}</span>
          </template>
        </li>
      </ul>
    </section>

    <section v-if="finished.length && on('Finished')">
      <div class="row__label">Finished since the game started</div>
      <ul class="finished">
        <li v-for="m in finished.slice(0, 5)" :key="m.id" :class="{ bad: m.state !== 'completed' }">
          <FaIcon :icon="m.state === 'completed' ? faCheck : faXmark" /><span class="finished__title">{{ m.title }}</span><span class="sub">{{ ENDS[m.state as keyof typeof ENDS] }}</span>
        </li>
      </ul>
      <p v-if="finished.length > 5" class="sub">and {{ finished.length - 5 }} more</p>
    </section>
  </div>
</template>

<style scoped>
.contracts, .contract { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; }
.contract { gap: 10px; }
p { margin: 0; }
.lead { font-size: 1rem; font-weight: 600; color: var(--color-lifted); }
ul { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; margin: 6px 0 0; padding: 0; list-style: none; }
li { display: grid; grid-template-columns: minmax(0, 1fr); }
.contract__title { padding: 0; font: inherit; font-weight: 600; text-align: left; color: var(--color-lifted); background: none; border: 0; }
.contract__title:not(.lead) { font-size: 0.875rem; }
.contract__title.lead { font-size: 1rem; }
button.contract__title { cursor: pointer; }
button.contract__title:hover { text-decoration: underline; }
button.contract__title:focus-visible { outline: 2px solid var(--color-primary); outline-offset: 2px; border-radius: 2px; }
.reward { display: flex; justify-content: space-between; gap: 16px; font-size: 0.8125rem; color: var(--color-gold); }
.reward > :last-child { text-align: right; }
.reward .row__label { flex: none; line-height: 1.6; }
.gain { font-size: 0.8125rem; color: var(--color-gold); }
.finished { gap: 4px; }
.finished li { display: flex; align-items: center; gap: 10px; font-size: 0.875rem; color: var(--color-success); }
.finished li.bad { color: var(--color-text-dim); }
.finished__title { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--color-text); }
</style>
