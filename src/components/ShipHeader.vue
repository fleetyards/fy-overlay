<script setup lang="ts">
// The ship the page is about and the ways to look at it: across the page, or on top of a column where there is room for several.
import { faArrowsRotate, faRightLeft } from "@fortawesome/free-solid-svg-icons";
import DuotoneGlyph from "./DuotoneGlyph.vue";
import FaIcon from "./FaIcon.vue";
import { vFade } from "../lib/fade";
import { shipDetails, shipTitle, type HangarShip } from "../lib/hangar";
import type { Glyph } from "../lib/glyphs";

defineProps<{ ship: HangarShip; /** The player is in it. */ flown: boolean; /** They are in another one. */ away: boolean; loading: boolean; views: { id: string; title: string; icon: Glyph }[]; view?: string; column?: boolean }>();
const emit = defineEmits<{ change: []; back: []; reload: []; view: [id: string] }>();
</script>

<template>
  <header class="ship-head" :class="{ 'ship-head--column': column }">
    <div class="ship-head__top">
      <img v-if="ship.art ?? ship.image" v-fade :src="(ship.art ?? ship.image)!" alt="" class="ship-head__art" :class="{ 'ship-head__art--drawn': !ship.art }" />
      <div class="ship-head__name">
        <h1>{{ shipTitle(ship) }}</h1>
        <p>{{ [shipDetails(ship), ship.cargo ? `${ship.cargo.toLocaleString("en")} SCU` : null].filter(Boolean).join(" · ") }}</p>
      </div>
      <span v-if="flown" class="tag tag--tint ship-head__in">You're in it</span>
    </div>
    <div class="ship-head__tools">
      <button v-if="away" class="btn btn--md" @click="emit('back')">The ship I'm in</button>
      <button class="btn btn--md ship-head__change" @click="emit('change')"><FaIcon :icon="faRightLeft" /> Change ship</button>
      <button class="btn btn--md btn--icon" aria-label="Load the hangar again" title="Load the hangar again" :disabled="loading" @click="emit('reload')"><FaIcon :icon="faArrowsRotate" :class="{ turning: loading }" /></button>
    </div>
    <div v-if="views.length > 1" class="seg ship-head__views" role="group" aria-label="Show">
      <button v-for="v in views" :key="v.id" :class="{ on: v.id === view }" :aria-pressed="v.id === view" @click="emit('view', v.id)"><DuotoneGlyph :glyph="v.icon" /> {{ v.title }}</button>
    </div>
  </header>
</template>

<style scoped>
.ship-head { position: relative; display: flex; flex: none; flex-wrap: wrap; align-content: space-between; align-items: flex-start; gap: 12px; min-height: 148px; padding: 16px 24px; overflow: hidden; background: var(--color-page); border-bottom: 1px solid var(--color-edge-soft); }
.ship-head__top { display: flex; flex: 1 1 320px; align-items: flex-start; gap: 12px; min-width: 0; }
.ship-head__art { position: absolute; top: 0; right: 0; width: min(760px, 70%); height: 100%; object-fit: cover; object-position: 50% 38%; mask-image: linear-gradient(90deg, transparent, rgb(0 0 0 / 0.75) 45%); }
.ship-head__art--drawn { object-fit: contain; }
.ship-head__name { position: relative; min-width: 0; }
h1 { overflow: hidden; margin: 0; font-family: var(--display); font-size: 1.625rem; font-weight: 500; line-height: 32px; text-overflow: ellipsis; white-space: nowrap; color: var(--color-strong); }
p { margin: 3px 0 0; font-size: 0.875rem; }
.ship-head__in { position: relative; margin-top: 4px; background: color-mix(in srgb, var(--color-primary) 22%, var(--color-page)); }
.ship-head__tools { position: relative; display: flex; gap: 8px; }
.ship-head__views { position: relative; flex-basis: auto; }
.ship-head::after { content: ""; flex-basis: 100%; order: 1; }
.ship-head__views { order: 2; }

/* A low window has none to spare for the picture. */
@media (max-height: 620px) and (max-width: 1899px) {
  .ship-head { min-height: 0; padding-block: 12px; }
}

.ship-head--column { flex-direction: column; flex-wrap: nowrap; align-items: stretch; gap: 14px; min-height: 0; padding: 0; background: none; border: 0; }
.ship-head--column::after { display: none; }
.ship-head--column .ship-head__top { position: relative; flex: none; align-items: flex-end; height: 132px; padding: 11px 16px; overflow: hidden; background: var(--color-nav); border: 1px solid var(--color-edge-soft); border-radius: 12px; }
.ship-head--column .ship-head__art { inset: 0; width: 100%; mask-image: linear-gradient(0deg, transparent 12%, rgb(0 0 0 / 0.9) 75%); }
.ship-head--column .ship-head__in { position: absolute; top: 12px; left: 12px; margin: 0; }
.ship-head--column h1 { font-size: 1.5rem; line-height: 30px; }
.ship-head--column .ship-head__change { flex: 1; }
.ship-head--column .ship-head__views { display: flex; }
</style>
