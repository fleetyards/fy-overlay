<script setup lang="ts">
// The dashboard's list of the contracts accepted in the game: the tracked one
// first, as the telemetry has it, then the others from the game's log.
import { computed } from "vue";
import { faCheck, faFileContract, faLocationCrosshairs, faXmark, type IconDefinition } from "@fortawesome/free-solid-svg-icons";
import DashBar from "./DashBar.vue";
import FaIcon from "./FaIcon.vue";
import { openUrl } from "../lib/open";
import type { Mission, TrackedContract } from "../lib/telemetry";

const props = defineProps<{ missions: Mission[]; tracked: TrackedContract | undefined; timeLeft: string | null; on: (item: string) => boolean }>();

const FINISHED = 5;
const STEPS = 6;
const ENDS = { completed: "Completed", failed: "Failed", withdrawn: "Abandoned" };

// The log has a step only as it starts and as it ends: its "0/25 SCU" stays 0.
const start = (text: string) => text.replace(/\b0\/(?=\d)/, "");
const alike = (a: string, b: string) => a.replace(/[\d\s/.,%]+/g, "") === b.replace(/[\d\s/.,%]+/g, "");

interface Step { text: string; icon: IconDefinition | null; state: string }
/** What was and is to do. The telemetry knows the current step best, but only of the tracked contract. */
function steps(m: Mission | undefined, tracked?: TrackedContract): { steps: Step[]; more: number } {
  const now = tracked?.current_objective?.text;
  let live = false;
  const all: Step[] = (m?.objectives ?? [])
    .filter((o) => o.state !== "withdrawn")
    .map((o) => {
      const isNow = !live && !!now && o.state === "active" && alike(o.text, now);
      live ||= isNow;
      return { text: isNow ? now! : start(o.text), state: o.state, icon: o.state === "completed" ? faCheck : o.state === "failed" ? faXmark : null };
    });
  if (now && !live) all.push({ text: now, state: "active", icon: null });
  // With many, what is over goes first.
  while (all.length > STEPS && all[0].state !== "active") all.shift();
  return { steps: all.slice(0, STEPS), more: Math.max(0, all.length - STEPS) };
}

/** The latest thing to do, "+2" if there is more. */
function next(m: Mission): string | null {
  const open = m.objectives.filter((o) => o.state === "active");
  return open.length ? start(open[open.length - 1].text) + (open.length > 1 ? ` +${open.length - 1}` : "") : null;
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
          !on("Objectives") && on("Current objective") && (tracked ? tracked.current_objective?.text : m && next(m)),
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
    done: tracked?.objectives_total && on("Objectives") ? { of: Math.min(1, tracked.objectives_completed / tracked.objectives_total), text: `${tracked.objectives_completed} of ${tracked.objectives_total}` } : null,
    ...(state === "active" && on("Objectives") ? steps(m, tracked) : { steps: [], more: 0 }),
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
  <TransitionGroup tag="ul" name="list" appear>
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
      <div v-if="r.done || r.steps.length" class="progress">
        <DashBar v-if="r.done" label="Objectives" :value="r.done.of" :text="r.done.text" small />
        <ol v-if="r.steps.length" class="steps">
          <li v-for="(s, i) in r.steps" :key="i" :class="`step--${s.state}`">
            <FaIcon v-if="s.icon" :icon="s.icon" class="step__icon" /><span v-else class="step__icon step__open" />
            <span>{{ s.text }}<span v-if="s.state !== 'active'" class="sr-only"> ({{ s.state }})</span></span>
          </li>
          <li v-if="r.more" class="step--completed"><span class="step__icon" />and {{ r.more }} more</li>
        </ol>
      </div>
    </li>
  </TransitionGroup>
</template>

<style scoped>
ul { margin: -6px 0; padding: 0; list-style: none; }
.progress { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; margin: 0 0 10px 28px; }
.steps { display: grid; gap: 3px; margin: 0; padding: 0; list-style: none; font-size: 0.8125rem; }
.steps li { display: flex; align-items: baseline; gap: 8px; color: var(--color-text); }
.steps .step--completed, .steps .step--failed { color: var(--color-text-dim); }
.step__icon { flex: none; align-self: flex-start; width: 10px; height: 10px; margin-top: 5px; color: var(--color-success); }
.step--failed .step__icon { color: var(--color-danger); }
.step__open { border: 1.5px solid var(--color-primary); border-radius: 50%; }
.sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
ul > li + li { border-top: 1px solid var(--color-edge-faint); }
.job { display: flex; align-items: center; gap: 12px; width: calc(100% + 16px); margin: 0 -8px; padding: 7px 8px; font: inherit; text-align: left; color: inherit; background: none; border: 0; }
button.job { cursor: pointer; }
button.job:hover { background: color-mix(in srgb, var(--color-gray-light) 12%, transparent); }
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
