<script setup lang="ts">
// The slots of a ship with what is in them. Those that are the same are shown as one.
import { computed, shallowRef, watch } from "vue";
import { faChevronRight, faLock } from "@fortawesome/free-solid-svg-icons";
import DuotoneGlyph from "./DuotoneGlyph.vue";
import FaIcon from "./FaIcon.vue";
import { figuresOf, type Figure } from "../lib/figures";
import { clusters, everyPlace, locked, partNote, rowsOf, rowTitle, slotSize, type Group, type Place, type Row } from "../lib/fitting";
import { MISSILES_GLYPH, MODULE_GLYPH, QUANTUM_GLYPH, SHIELD_GLYPH, WEAPONS_GLYPH, type Glyph } from "../lib/glyphs";

const props = defineProps<{ sections: Group[]; open?: string | null; /** Marked with a dot. */ marked: (p: Place) => boolean; mark: string }>();
const emit = defineEmits<{ pick: [path: string] }>();

const ICONS: Record<string, Glyph> = { modules: MODULE_GLYPH, travel: QUANTUM_GLYPH, weapons: WEAPONS_GLYPH, systems: SHIELD_GLYPH, missiles: MISSILES_GLYPH };
const shown = computed(() =>
  props.sections.map((s) => ({
    ...s,
    cards: clusters(s.places).map((places) => {
      const rows = rowsOf(places);
      return { id: places[0].path, rows, open: !!props.open && rows.some((r) => isOpen(r)) };
    }),
  })),
);
/** How often the part of a slot has changed while it shows: those light up. */
const filled = shallowRef(new Map<string, number>());
const partsIn = () => new Map(props.sections.flatMap((s) => everyPlace(s.places)).map((p) => [p.path, p.part?.id]));
let before = partsIn();
watch(() => props.sections, () => {
  const now = partsIn();
  const changed = [...now].filter(([path, id]) => id && before.has(path) && before.get(path) !== id);
  before = now;
  if (changed.length) filled.value = new Map([...filled.value, ...changed.map(([path]) => [path, (filled.value.get(path) ?? 0) + 1] as const)]);
});
const filling = (r: Row) => {
  const times = filled.value.get(r.place.path);
  return times === undefined ? undefined : times % 2;
};
const isOpen = (r: Row) => r.places.some((p) => p.path === props.open);
/** The figure in two parts: the number, and what it counts. */
function headline(r: Row, f: Figure | undefined) {
  if (!f) return null;
  const [value, ...unit] = f.text.split(" ");
  return { value, unit: `${unit.join(" ") || f.label.replace(/^(Missile|Bomb) damage/, "Damage")}${r.places.length > 1 ? " each" : ""}` };
}
const row = (r: Row) => ({ size: slotSize(r.place.slot), title: rowTitle(r), note: [r.place.part ? partNote(r.place.part) : null, r.place.crafted ? "Crafted" : null].filter(Boolean).join(" · "), figure: headline(r, figuresOf(r.place.part)[0]), marked: r.places.some(props.marked) });
</script>

<template>
  <div class="slots">
    <section v-for="s in shown" :key="s.id" :aria-label="s.title">
      <h3><DuotoneGlyph :glyph="ICONS[s.id]" /> <span class="label">{{ s.title }}</span></h3>
      <div class="slots__cards">
        <div v-for="c in s.cards" :key="c.id" class="slots__card" :class="{ on: c.open }">
          <template v-for="r in c.rows" :key="r.place.path">
            <button
              v-for="v in [row(r)]"
              :key="r.place.path"
              class="slot"
              :class="{ on: isOpen(r), 'slot--mount': r.holds }"
              :data-slot="r.place.path"
              :data-filled="filling(r)"
              :disabled="locked(r.place)"
              :aria-expanded="locked(r.place) ? undefined : isOpen(r)"
              :title="locked(r.place) ? `${r.place.part?.name ?? 'Empty'}: nothing else fits here` : `${r.place.part?.name ?? 'Empty'}${v.note ? ` · ${v.note}` : ''}`"
              @click="emit('pick', r.place.path)"
            >
              <template v-if="r.holds">
                <span class="slot__on">on <span>{{ r.place.part?.name }}</span><template v-if="r.places.length > 1"> ×{{ r.places.length }}</template></span>
              </template>
              <template v-else>
                <span v-if="v.size" class="size">{{ v.size }}</span>
                <span class="slot__text">
                  <span class="slot__title">
                    <span>{{ v.title }}</span>
                    <span v-if="r.places.length > 1" class="slot__count">×{{ r.places.length }}</span>
                    <i v-if="v.marked" role="img" :aria-label="mark" :title="mark" />
                  </span>
                  <b :class="{ none: !r.place.part }">{{ r.place.part?.name ?? "Empty" }}</b>
                </span>
              </template>
              <i v-if="r.holds && v.marked" role="img" :aria-label="mark" :title="mark" />
              <span v-if="v.figure && !r.holds" class="slot__figure"><span class="num num--gold">{{ v.figure.value }}</span><span>{{ v.figure.unit }}</span></span>
              <FaIcon :icon="locked(r.place) ? faLock : faChevronRight" class="slot__end" />
            </button>
          </template>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.slots { display: grid; gap: 16px; align-content: start; container-type: inline-size; }
h3 { display: flex; align-items: center; gap: 8px; margin: 0 0 8px; font-size: 0.9375rem; line-height: 1; color: var(--color-text-dim); }
.slots__cards { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; align-items: start; }
@container (min-width: 520px) { .slots__cards { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
.slots__card { overflow: hidden; background: var(--color-well); border: 1px solid var(--color-edge-soft); border-radius: 9px; }
.slots__card.on { border-color: var(--color-primary); }
.slot { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 54px; padding: 7px 12px; font: inherit; text-align: left; color: inherit; background: none; border: 0; cursor: pointer; }
.slot + .slot { border-top: 1px solid var(--color-edge-faint); }
.slot:disabled { cursor: default; }
.slot:hover:not(:disabled) { background: var(--color-control-hover); }
.slot.on { background: color-mix(in srgb, var(--color-primary) 14%, transparent); }
.slot:focus-visible { outline: 2px solid var(--color-primary); outline-offset: -2px; }
.slot--mount { min-height: 32px; padding-block: 5px; font-size: 0.75rem; color: var(--color-text-dim); }
.slot__on { overflow: hidden; flex: 1; text-overflow: ellipsis; white-space: nowrap; }
.slot__on span { color: var(--color-text); }
.slot__text { display: grid; flex: 1; min-width: 0; }
.slot__title { display: flex; align-items: center; gap: 6px; min-width: 0; font-size: 0.75rem; line-height: 17px; color: var(--color-text-dim); }
.slot__title > span:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.slot__count { flex: none; padding: 0 7px; font-size: 0.6875rem; line-height: 16px; color: var(--color-text); background: color-mix(in srgb, var(--color-gray-light) 20%, transparent); border-radius: 999px; }
.slot i { flex: none; width: 7px; height: 7px; background: var(--color-primary-tint); border-radius: 50%; }
.slot b { overflow: hidden; font-size: 0.875rem; font-weight: 600; line-height: 20px; text-overflow: ellipsis; white-space: nowrap; color: var(--color-lifted); }
.slot b.none { font-weight: 400; color: var(--color-text-dim); }
.slot__figure { display: grid; flex: none; justify-items: end; line-height: 1.2; }
.slot__figure .num { font-size: 0.9375rem; }
.slot__figure span + span { font-family: var(--display); font-size: 0.625rem; letter-spacing: 0.04em; white-space: nowrap; color: var(--color-text-dim); }
.slot__end { flex: none; width: 10px; color: var(--color-text-dim); }
html.edge .slot { min-height: calc(var(--tap) + 8px); }
html.edge .slot--mount { min-height: calc(var(--tap) - 8px); font-size: 0.8125rem; }
</style>
