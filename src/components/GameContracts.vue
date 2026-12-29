<script setup lang="ts">
// The dashboard's list of the contracts accepted in the game: the tracked one
// first, as the telemetry has it, then the others from the game's log.
import { computed } from "vue";
import { faCheck, faFileContract, faLocationCrosshairs, faXmark } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { openUrl } from "../lib/open";
import type { Mission, TrackedContract } from "../lib/telemetry";

const props = defineProps<{ missions: Mission[]; tracked: TrackedContract | undefined; timeLeft: string | null; on: (item: string) => boolean }>();

const FINISHED = 5;
const ENDS = { completed: "Completed", failed: "Failed", withdrawn: "Abandoned" };

/** The latest thing to do, "+2" if there is more. */
function next(m: Mission): string | null {
  const open = m.objectives.filter((o) => o.state === "active");
  return open.length ? open[open.length - 1].text + (open.length > 1 ? ` +${open.length - 1}` : "") : null;
}
function row(m: Mission | undefined, tracked?: TrackedContract) {
  const { on } = props;
  const state = m?.state ?? "active";
  const reputation = m?.details?.reputation ?? [];
  const blueprints = m?.details?.blueprints ?? [];
  const sub =
    state !== "active"
      ? [ENDS[state]]
      : [
          on("Current objective") && (tracked ? tracked.current_objective?.text : m && next(m)),
          tracked?.objectives_total && on("Objectives") && `${tracked.objectives_completed} of ${tracked.objectives_total} done`,
          tracked && props.timeLeft && on("Time left") && `${props.timeLeft} left`,
        ];
  const rewards = on("Rewards") && state === "active";
  return {
    id: m?.id ?? "tracked",
    title: tracked?.title ?? m?.title,
    url: m?.details?.url,
    tracked: !!tracked,
    state,
    icon: tracked ? faLocationCrosshairs : state === "active" ? faFileContract : state === "completed" ? faCheck : faXmark,
    sub: sub.filter(Boolean).join(" · "),
    // The first is who the contract is for.
    reputation: rewards && reputation.length ? `${reputation[0].amount.toLocaleString("en")} rep` : null,
    reputationWith: reputation.map((r) => `${r.amount.toLocaleString("en")} rep${r.with ? ` with ${r.with}` : ""}`).join("\n"),
    blueprints: rewards && blueprints.length ? (blueprints.length === 1 ? blueprints[0] : `1 of ${blueprints.length} blueprints`) : null,
    blueprintNames: `Can give\n${blueprints.join("\n")}`,
  };
}

const rows = computed(() => {
  const { missions, tracked, on } = props;
  const active = missions.filter((m) => m.state === "active");
  const mine = tracked && (active.find((m) => m.id === tracked.contract_id) ?? active.find((m) => m.title === tracked.title));
  return [
    ...(tracked ? [row(mine, tracked)] : []),
    ...(on("Other contracts") ? active.filter((m) => m !== mine).map((m) => row(m)) : []),
    ...(on("Finished") ? missions.filter((m) => m.state !== "active").slice(0, FINISHED).map((m) => row(m)) : []),
  ];
});
</script>

<template>
  <ul>
    <li v-for="r in rows" :key="r.id">
      <component :is="r.url ? 'button' : 'div'" class="job" :class="[`job--${r.state}`, { 'job--tracked': r.tracked }]" :title="[r.tracked && 'Tracked in the game', r.url && 'Open on Fleetyards'].filter(Boolean).join(' · ') || undefined" @click="r.url && openUrl(r.url)">
        <FaIcon :icon="r.icon" class="job__icon" />
        <span class="job__what">
          <span class="job__title">{{ r.title }}</span>
          <span v-if="r.sub" class="job__sub" :title="r.sub">{{ r.sub }}</span>
        </span>
        <span v-if="r.reputation || r.blueprints" class="job__gain">
          <span v-if="r.reputation" :title="r.reputationWith">{{ r.reputation }}</span>
          <span v-if="r.blueprints" class="job__blueprints" :title="r.blueprintNames">{{ r.blueprints }}</span>
        </span>
      </component>
    </li>
  </ul>
</template>

<style scoped>
ul { margin: -6px 0; padding: 0; list-style: none; }
li + li { border-top: 1px solid var(--color-edge-faint); }
.job { display: flex; align-items: center; gap: 12px; width: calc(100% + 16px); margin: 0 -8px; padding: 7px 8px; font: inherit; text-align: left; color: inherit; background: none; border: 0; }
button.job { cursor: pointer; }
button.job:hover { background: rgb(122 130 136 / 0.12); }
.job:focus-visible { outline: 2px solid var(--color-primary); outline-offset: -2px; }
.job__icon { flex: none; width: 16px; color: var(--color-gray-light); }
.job--tracked .job__icon { color: var(--color-primary); }
.job--completed .job__icon { color: var(--color-success); }
.job__what { display: grid; flex: 1; min-width: 0; }
.job__title, .job__sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.job__title { font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }
.job__sub { font-size: 0.8125rem; color: var(--color-text-dim); }
.job:not(.job--active) .job__title { font-weight: 400; color: var(--color-text-dim); }
.job:not(.job--active) .job__what { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; }
.job:not(.job--active) .job__sub { flex: none; }
.job__gain { display: grid; flex: none; justify-items: end; max-width: 45%; font-size: 0.8125rem; font-variant-numeric: tabular-nums; color: var(--color-gold); }
.job__gain > :first-child { font-weight: 600; }
.job__blueprints { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
