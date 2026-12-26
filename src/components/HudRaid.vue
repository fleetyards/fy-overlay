<script setup lang="ts">
// A large squad in the vitals HUD: one small cell per member, the biggest crews
// by themselves. Whoever is down
// is also named in full above the grid, where the list can come and go without
// moving a cell.
import { computed } from "vue";
import type { HudMember } from "./HudSquad.vue";
import { crews, whereabouts } from "../lib/squad";

const props = defineProps<{ members: HudMember[]; total: number }>();

const MAX_NAMED = 3;

const down = computed(() => props.members.filter((m) => m.needsHelp).slice(0, MAX_NAMED));
const groups = computed(() =>
  crews(props.members).map((g) => ({ ...g, left: (g.key && whereabouts(g.members)?.left) || "" })),
);
</script>

<template>
  <div class="raid">
    <div v-if="down.length" class="raid__down">
      <div v-for="m in down" :key="m.id" class="raid__named">
        <span class="raid__full">{{ m.name }}</span>
        <span :class="m.state.tone === 'danger' ? 'is-bad' : 'is-warn'">{{ m.state.text }} {{ m.downFor }}</span>
      </div>
    </div>
    <div v-for="(g, i) in groups" :key="g.key" class="raid__crew">
      <div class="raid__head caps"><span class="raid__ship">{{ g.label }}</span><span v-if="g.left" class="raid__left" title="Quantum travel">{{ g.left }}</span><span v-if="i === 0">{{ total }}</span></div>
      <div class="raid__grid">
        <div
          v-for="m in g.members"
          :key="m.id"
          class="cell"
          :class="{
            'cell--quiet': m.quiet,
            'cell--downed': m.needsHelp && m.state.tone === 'warning',
            'cell--dead': m.needsHelp && m.state.tone === 'danger',
            'cell--fire': m.underFire && !m.needsHelp,
          }"
        >
          <span class="cell__name">{{ m.name }}</span>
          <span v-if="m.needsHelp" class="cell__state">{{ m.state.tone === "danger" ? "Dead" : "Down" }} {{ m.downFor }}</span>
          <span v-else class="cell__bars">
            <span
              v-for="v in m.onFoot ? m.values.slice(0, 1) : m.values"
              :key="v.key"
              class="cell__bar"
              :class="[`cell__bar--${v.key}`, v.level && `is-${v.level}`]"
            ><span :style="{ width: `${(v.value ?? 0) * 100}%` }" /></span>
          </span>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.raid { display: grid; gap: 9px; }
.raid__down { display: grid; gap: 5px; }
.raid__named { display: flex; justify-content: space-between; gap: 10px; font-size: 13px; line-height: 17px; white-space: nowrap; }
.raid__full { overflow: hidden; text-overflow: ellipsis; }
.raid__crew { display: grid; gap: 5px; }
.raid__ship { overflow: hidden; line-height: 13px; text-overflow: ellipsis; white-space: nowrap; }
.raid__head { display: flex; gap: 10px; justify-content: space-between; color: var(--hud-dim); }
.raid__ship { margin-right: auto; }
.raid__left { flex: none; color: var(--hud-ink); }
.raid__grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 4px; }

.cell {
  position: relative;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  box-sizing: border-box;
  height: 32px;
  padding: 3px 4px 4px;
  background: rgb(122 130 136 / 0.2);
  border-radius: 3px;
}
.cell--quiet { opacity: 0.55; }
.cell--downed,
.cell--dead { color: #121417; background: var(--hud-warn); }
.cell--dead { background: var(--hud-bad); }
.cell--fire::after {
  content: "";
  position: absolute;
  inset: 0;
  border: 2px solid var(--hud-bad);
  border-radius: inherit;
  animation: hud-blink 0.8s ease-in-out infinite;
}
/* Cut, not shortened with dots: those would take the place of two letters. */
.cell__name { overflow: hidden; font-size: 11px; line-height: 13px; white-space: nowrap; }
/* Into the padding, so "Dead 12:34" fits too. */
.cell__state { margin-right: -3px; font-size: 10px; font-weight: 700; line-height: 11px; letter-spacing: -0.02em; white-space: nowrap; }

.cell__bars { display: grid; grid-template-columns: 1fr 1fr; gap: 2px 3px; height: 9px; align-content: start; }
.cell__bar { display: flex; height: 3px; background: var(--hud-off); }
.cell__bar--health { grid-column: 1 / 3; height: 4px; }
.cell__bar span { background: var(--hud-bar); transition: width 0.25s linear; }
.cell__bar.is-warn span,
.cell__bar.is-bad span { background: currentColor; }
</style>
