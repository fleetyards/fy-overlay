<script setup lang="ts">
// The dashboard's panel with the contracts of the player's fleets. A click opens
// one on the website, where they are taken.
import DashBar from "./DashBar.vue";
import FaIcon from "./FaIcon.vue";
import { delivered, kindOf, left, pays, type Contract, type FleetContracts } from "../lib/contracts";
import { openUrl } from "../lib/open";

const props = defineProps<{ fleets: FleetContracts[]; mine: boolean; open: boolean; problem: string | null; now: number }>();

const STATES: Record<string, string> = { fulfilled: "Done, not paid out yet", expired: "Expired, waiting for a delivery" };
const groups = (f: FleetContracts) =>
  [
    { title: "Yours", mine: true, items: props.mine ? f.mine : [] },
    { title: "Open", mine: false, items: props.open ? f.open : [] },
  ].filter((g) => g.items.length);
const details = (c: Contract, mine: boolean) =>
  [mine ? STATES[c.state] : null, kindOf(c.kind).title, left(c.state === "open" || c.state === "in_progress" ? c.deadline : null, props.now)].filter(Boolean).join(" · ");
</script>

<template>
  <div class="fleets">
    <section v-for="f in fleets.filter((f) => groups(f).length)" :key="f.slug" :aria-label="f.name">
      <h3 v-if="fleets.length > 1">{{ f.name }}</h3>
      <template v-for="g in groups(f)" :key="g.title">
        <div class="row__label">{{ g.title }}</div>
        <TransitionGroup tag="ul" name="list" appear>
          <li v-for="c in g.items" :key="c.id">
            <button class="job" title="Open on Fleetyards" @click="openUrl(c.url)">
              <FaIcon :icon="kindOf(c.kind).icon" class="job__icon" />
              <span class="job__what">
                <span class="job__title">{{ c.title }}</span>
                <span class="sub">{{ details(c, g.mine) }}</span>
              </span>
              <span v-if="pays(c)" class="job__pay">{{ pays(c) }}</span>
            </button>
            <DashBar v-if="g.mine && c.state === 'in_progress' && c.kind !== 'mission'" label="Delivered" :value="c.progress.fraction" :text="delivered(c)" />
          </li>
        </TransitionGroup>
      </template>
    </section>
    <p v-if="problem" class="sub" role="status">{{ fleets.length ? "This may be out of date" : "Couldn't load the contracts of your fleets" }}: {{ problem }}</p>
  </div>
</template>

<style scoped>
.fleets { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; }
h3 { margin: 0 0 8px; font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }
ul { display: grid; grid-template-columns: minmax(0, 1fr); gap: 4px; margin: 2px 0 0; padding: 0; list-style: none; }
ul + .row__label { margin-top: 12px; }
.job { display: flex; align-items: center; gap: 12px; width: calc(100% + 16px); margin: 0 -8px; padding: 6px 8px; font: inherit; text-align: left; color: inherit; background: none; border: 0; border-radius: 6px; cursor: pointer; }
.job:hover { background: color-mix(in srgb, var(--color-gray-light) 12%, transparent); }
.job:focus-visible { outline: 2px solid var(--color-primary); outline-offset: -2px; }
.job__icon { flex: none; width: 16px; color: var(--color-gray-light); }
.job__what { display: grid; flex: 1; min-width: 0; }
.job__title { overflow: hidden; font-size: 0.875rem; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; color: var(--color-lifted); }
.job__pay { flex: none; font-size: 0.8125rem; font-weight: 600; font-variant-numeric: tabular-nums; color: var(--color-gold); }
li > :not(.job) { margin: 2px 0 8px 28px; }
p { margin: 0; }
</style>
