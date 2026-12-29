<script setup lang="ts">
// The plate one of the HUD's windows shows its content on and, while it is
// unlocked, the bar and corners to move and size it.
import { computed, useTemplateRef } from "vue";
import { faMinus, faPlus } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { STEP, type useHudWindow } from "../lib/hudWindow";
import type { Level } from "../lib/ship";

const props = defineProps<{
  hud: ReturnType<typeof useHudWindow>;
  title: string;
  hint: string;
  /** Colours the end-caps. */
  level: Level;
  /** Unlocked, it is as tall as there is room for, not as its content. */
  roomy?: boolean;
  /** Nothing to show: no plate either. */
  empty?: boolean;
}>();
const { locked, fromTop, focused, size, setScale, resizeBy, lock, pull, drag } = props.hud;

const root = useTemplateRef<HTMLElement>("root");
const bar = useTemplateRef<HTMLElement>("bar");
defineExpose({ root, bar });

const height = computed(() => (props.roomy && !locked.value ? `${size.value.height}px` : undefined));

const CORNERS = [
  { name: "tl", left: true, top: true },
  { name: "tr", left: false, top: true },
  { name: "bl", left: true, top: false },
  { name: "br", left: false, top: false },
];
</script>

<template>
  <div ref="root" class="hud" :class="{ 'hud--unlocked': !locked, 'hud--focused': !locked && focused, 'hud--from-top': fromTop }" :style="{ height }" @mousedown="drag">
    <div v-if="!locked" ref="bar" class="hud__move">
      <div class="hud__bar">
        <span class="caps">{{ title }}</span>
        <span class="hud__size">
          <button class="hud__step" title="Smaller (−)" :disabled="size.scale <= 0.6" @click="resizeBy(-STEP)"><FaIcon :icon="faMinus" /></button>
          <button class="hud__pct" title="Own size (0)" @click="setScale(1)">{{ Math.round(size.scale * 100) }}%</button>
          <button class="hud__step" title="Bigger (+)" :disabled="size.scale >= 2" @click="resizeBy(STEP)"><FaIcon :icon="faPlus" /></button>
        </span>
        <button class="hud__done caps" @click="lock">Done</button>
      </div>
      <p class="hud__keys">{{ hint }}</p>
    </div>
    <template v-if="!locked">
      <div v-for="c in CORNERS" :key="c.name" class="hud__corner" :class="`hud__corner--${c.name}`" title="Pull to size" @pointerdown="pull($event, c.left, c.top)" />
    </template>

    <div v-if="!empty" class="plate" :class="level && `plate--${level}`"><slot /></div>
  </div>
</template>

<style scoped>
.hud {
  /* Holds on to the edge the window grows away from, also before it has grown. */
  position: absolute;
  inset: auto 0 0;
  display: flex;
  flex-direction: column;
  padding: 1px;
  border: 1px dashed transparent;
  border-radius: 13px;
}
.hud--from-top { inset: 0 0 auto; flex-direction: column-reverse; }
.hud--unlocked { justify-content: flex-end; box-sizing: border-box; border-color: var(--hud-ink); background: rgb(18 20 23 / 0.5); cursor: move; }
.hud--focused { border-color: var(--hud-bar); }
/* No see-through windows on this desktop: square, and no black gap around the frame. */
.opaque .hud { border-radius: 0; background: rgb(18 20 23); }
.opaque .plate { border-radius: 0; }
.hud__move { flex: none; display: grid; gap: 4px; padding: 7px 18px; }
.hud__corner { position: absolute; z-index: 1; width: 18px; height: 18px; touch-action: none; }
.hud__corner::after { content: ""; position: absolute; inset: -1px; border: 0 solid var(--hud-ink); }
.hud__corner:hover::after { border-color: var(--hud-bar); }
.hud__corner--tl { top: 0; left: 0; cursor: nwse-resize; }
.hud__corner--tr { top: 0; right: 0; cursor: nesw-resize; }
.hud__corner--bl { bottom: 0; left: 0; cursor: nesw-resize; }
.hud__corner--br { right: 0; bottom: 0; cursor: nwse-resize; }
.hud__corner--tl::after { border-width: 3px 0 0 3px; border-top-left-radius: 13px; }
.hud__corner--tr::after { border-width: 3px 3px 0 0; border-top-right-radius: 13px; }
.hud__corner--bl::after { border-width: 0 0 3px 3px; border-bottom-left-radius: 13px; }
.hud__corner--br::after { border-width: 0 3px 3px 0; border-bottom-right-radius: 13px; }
.opaque .hud__corner::after { border-radius: 0; }
.hud__bar .caps { white-space: nowrap; }
.hud__bar { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.hud__keys { margin: 0; font-size: 11px; line-height: 13px; color: var(--hud-dim); }
.hud__size { display: flex; align-items: center; gap: 2px; }
.hud__step,
.hud__pct { height: 26px; padding: 0 7px; font: inherit; font-size: 12px; color: var(--hud-ink); background: rgb(122 130 136 / 0.2); border: 0; border-radius: 6px; cursor: pointer; }
.hud__pct { min-width: 46px; font-variant-numeric: tabular-nums; }
.hud__step:hover:not(:disabled),
.hud__pct:hover { background: rgb(122 130 136 / 0.35); }
.hud__step:disabled { opacity: 0.4; cursor: default; }
.hud__step .fa-icon { font-size: 10px; }
.hud__done { padding: 6px 12px; color: #fff; background: #3071a9; border: 0; border-radius: 8px; cursor: pointer; }
.hud__done:hover { background: #245682; }
.hud__done:focus-visible,
.hud__step:focus-visible,
.hud__pct:focus-visible { outline: 2px solid var(--hud-ink); }

.plate {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 16px 14px 15px;
  background: rgb(18 20 23 / 0.84);
  border: 1px solid rgb(122 130 136 / 0.45);
  border-radius: 12px;
}
.hud--from-top .plate { flex-direction: column-reverse; }
.plate::before,
.plate::after {
  content: "";
  position: absolute;
  inset: -1px 12% auto;
  height: 3px;
  background: var(--hud-cap);
  border-radius: 0 0 3px 3px;
}
.plate::after { inset: auto 12% -1px; border-radius: 3px 3px 0 0; }
.plate--warn::before,
.plate--warn::after { background: var(--hud-warn); }
.plate--bad::before,
.plate--bad::after { background: var(--hud-bad); }
</style>
