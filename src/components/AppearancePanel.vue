<script setup lang="ts">
// The look of the overlay (lib/theme.ts). Everything can be tried out here;
// what is only for supporters is not saved for the others.
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { faLock } from "@fortawesome/free-solid-svg-icons";
import DashBar from "./DashBar.vue";
import DashPanel from "./DashPanel.vue";
import FaIcon from "./FaIcon.vue";
import HealthRing from "./HealthRing.vue";
import HudGauge from "./HudGauge.vue";
import HudPlate from "./HudPlate.vue";
import SettingRow from "./SettingRow.vue";
import { openUrl } from "../lib/open";
import { COLOURS, LOOKS, SHAPES, isFree, look, same, setTheme, theme, type Look, type Theme } from "../lib/theme";
import type { SyncStatus } from "../lib/sync";

const props = defineProps<{ account: SyncStatus["account"] }>();
defineEmits<{ openSync: [] }>();

const error = ref<string | null>(null);
/** A look that is tried out, but can't be kept. */
const trying = ref<Look | null>(null);
const shown = computed<Look>(() => trying.value ?? theme.value);
const supporter = computed(() => !!props.account?.supporter);
const allowed = (l: Look) => supporter.value || isFree(l) || same(l, theme.value);

const title = (list: readonly { id: string; title: string }[], id: string) => list.find((x) => x.id === id)?.title;
const matched = computed(() => (theme.value.matchShip && !same(look.value, theme.value) ? `${title(SHAPES, look.value.shape)} in ${title(COLOURS, look.value.colour)}` : null));

async function save(change: Partial<Theme>) {
  error.value = null;
  try {
    await setTheme(change);
  } catch (e) {
    error.value = `Could not save the look: ${e}`;
  }
}
function pick(change: Partial<Look>) {
  const wanted = { shape: shown.value.shape, colour: shown.value.colour, ...change };
  if (!allowed(wanted)) {
    trying.value = wanted;
    return;
  }
  trying.value = null;
  if (!same(wanted, theme.value)) save(wanted);
}
// Back from the website as a supporter: the look being tried out can stay.
watch(supporter, (yes) => {
  if (yes && trying.value) pick(trying.value);
});

let asked = 0;
/** Somebody may have become a supporter since the overlay started. */
function ask() {
  if (!props.account || supporter.value || Date.now() - asked < 10_000) return;
  asked = Date.now();
  invoke("sync_account").catch(() => {});
}
onMounted(() => {
  ask();
  window.addEventListener("focus", ask);
});
onUnmounted(() => window.removeEventListener("focus", ask));
</script>

<template>
  <section>
    <div class="stage" aria-hidden="true" :data-shape="shown.shape" :data-colour="shown.colour">
      <div class="stage__game hud">
        <HudPlate>
          <div class="vessel">
            <HudGauge label="Hull" side="left" :value="1" level="" />
            <HudGauge label="Shield" side="right" :value="0.62" level="" />
          </div>
          <div class="body">
            <HudGauge label="Health" rank="main" :value="0.92" level="" />
            <HudGauge label="Oxygen" rank="minor" :value="0.97" level="" />
          </div>
        </HudPlate>
      </div>
      <div class="stage__board">
        <DashPanel title="You" meta="78 bpm">
          <div class="you">
            <HealthRing :value="0.92" level="" />
            <div class="you__bars">
              <DashBar label="Oxygen" :value="0.97" />
              <DashBar label="Food" :value="0.41" level="warn" />
              <DashBar label="Water" :value="0.12" level="bad" />
            </div>
          </div>
        </DashPanel>
      </div>
    </div>

    <div v-if="!supporter" class="banner" role="status">
      <span v-if="trying"><b>You're trying this one out.</b> It isn't saved: this look is for those who support Fleetyards.</span>
      <span v-else>Try out any shape and colour. Those with a lock are for supporters of Fleetyards, who can combine them all.</span>
      <span class="banner__buttons">
        <button v-if="trying" class="btn btn--xs btn--bare" @click="trying = null">Back to mine</button>
        <button v-if="!account" class="btn btn--xs btn--bare" @click="$emit('openSync')">Connect account</button>
        <button class="btn btn--xs" @click="openUrl('https://fleetyards.net/support/')">Support Fleetyards</button>
      </span>
    </div>
    <p v-if="error" class="warn" role="alert">{{ error }}</p>

    <h2 id="looks">Looks</h2>
    <div class="opts opts--looks" role="group" aria-labelledby="looks">
      <button v-for="l in LOOKS" :key="l.title" class="opt" :class="{ on: same(l, shown) }" :aria-pressed="same(l, shown)" @click="pick({ shape: l.shape, colour: l.colour })">
        <span class="thumb" aria-hidden="true" :data-shape="l.shape" :data-colour="l.colour"><HudPlate><HudGauge label="" :value="0.72" level="" /></HudPlate></span>
        <span class="opt__name"><FaIcon v-if="!allowed(l)" :icon="faLock" title="For supporters" /> {{ l.title }}</span>
      </button>
    </div>

    <h2 id="shapes">Shape</h2>
    <div class="opts opts--shapes" role="group" aria-labelledby="shapes">
      <button v-for="s in SHAPES" :key="s.id" class="opt" :class="{ on: shown.shape === s.id }" :aria-pressed="shown.shape === s.id" @click="pick({ shape: s.id })">
        <span class="thumb" aria-hidden="true" :data-shape="s.id" :data-colour="shown.colour"><HudPlate><HudGauge label="" :value="0.72" level="" /></HudPlate></span>
        <span class="opt__name"><FaIcon v-if="!allowed({ shape: s.id, colour: shown.colour })" :icon="faLock" title="For supporters" /> {{ s.title }}</span>
      </button>
    </div>

    <h2 id="colours">Colour</h2>
    <div class="opts opts--colours" role="group" aria-labelledby="colours">
      <button v-for="c in COLOURS" :key="c.id" class="opt" :class="{ on: shown.colour === c.id }" :aria-pressed="shown.colour === c.id" @click="pick({ colour: c.id })">
        <span class="swatch" :data-colour="c.id"><i /><i /></span>
        <span class="opt__name"><FaIcon v-if="!allowed({ shape: shown.shape, colour: c.id })" :icon="faLock" title="For supporters" /> {{ c.title }}</span>
      </button>
    </div>

    <div class="switches">
      <SettingRow title="Match my ship" :on="theme.matchShip" :disabled="!supporter && !theme.matchShip" @change="save({ matchShip: $event })">
        <template #hint>
          In a ship, shape and colour of its maker. On foot, your own choice comes back.
          <template v-if="matched"> Now: {{ matched }}.</template>
          <template v-if="!supporter"> For supporters.</template>
        </template>
      </SettingRow>
      <SettingRow title="Change the HUD too" hint="Off, the vitals and the squad list keep the default look" :on="theme.hud" @change="save({ hud: $event })" />
    </div>
  </section>
</template>

<style scoped>
.stage { display: grid; grid-template-columns: minmax(0, 300px) minmax(0, 1fr); overflow: hidden; border: 1px solid var(--color-edge-soft); border-radius: 10px; }
.stage__game {
  display: grid;
  align-items: center;
  padding: 18px;
  /* Something bright and something dark, as in the game. */
  background: linear-gradient(112deg, #c39a72 30%, #6d4a33 30.2% 42%, #0b1018 42.2%);
}
.stage__board { display: grid; align-items: center; padding: 26px 20px 20px; background: var(--color-background); color: var(--color-text); }
.vessel { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; }
.body { display: grid; gap: 8px; }
.you { display: flex; align-items: center; gap: 18px; }
.you__bars { display: grid; flex: 1; gap: 11px; min-width: 0; }

.banner { flex-wrap: wrap; justify-content: space-between; }
.banner > span:first-child { flex: 1 1 300px; }
.banner b { color: var(--color-lifted); }
.banner__buttons { display: flex; gap: 8px; }
.banner .btn { margin: 0; }

.opts { display: grid; gap: 8px; margin-top: 8px; }
.opts--looks { grid-template-columns: repeat(5, minmax(0, 1fr)); }
.opts--shapes { grid-template-columns: repeat(8, minmax(0, 1fr)); }
.opts--colours { grid-template-columns: repeat(6, minmax(0, 1fr)); }
.opt { display: grid; gap: 5px; padding: 5px 4px 6px; font: inherit; font-size: 0.75rem; color: var(--color-text); background: none; border: 2px solid var(--color-edge-faint); border-radius: 9px; cursor: pointer; }
.opt:hover { background: color-mix(in srgb, var(--color-primary) 8%, transparent); }
.opt.on { color: var(--color-lifted); background: color-mix(in srgb, var(--color-primary) 13%, transparent); border-color: var(--color-primary); }
.opt:focus-visible { outline: 2px solid var(--color-primary); outline-offset: 2px; }
.opt__name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.opt__name .fa-icon { font-size: 0.625rem; color: var(--color-text-dim); }
.thumb { display: grid; align-items: center; height: 56px; padding: 0 8px; background: #1b2634; border-radius: 5px; }
/* Small enough that the shape's corners have to be, too. */
.opts .thumb :deep(.plate) { --cut: 12px; padding: 13px 9px 11px; background: var(--hud-plate); }
.opts .thumb:is([data-shape="standard"], [data-shape="plate"]) :deep(.plate) { border-radius: 9px; }
.opts .thumb[data-shape="capsule"] :deep(.plate) { border-radius: 18px 5px; }
.opts .thumb :deep(.gauge) { display: block; }
.opts .thumb :deep(:is(.gauge__label, .gauge__value)) { display: none; }
.opts .thumb :deep(.gauge__bar) { height: 8px; }
.opts .thumb[data-shape="visor"] :deep(.gauge__bar) { height: 3px; }
.swatch { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; height: 34px; padding: 8px; background: var(--color-panel); border: 1px solid var(--color-edge-soft); border-radius: 5px; }
.swatch i { background: var(--gauge); border-radius: 2px; }
.swatch i + i { background: var(--color-primary); }
.switches { margin-top: 22px; border-top: 1px solid var(--color-edge-faint); }
</style>
