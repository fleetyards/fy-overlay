<script setup lang="ts">
// What else fits into a slot, best first, and how each compares with what is in it.
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, useTemplateRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { changeOf, figuresOf } from "../lib/figures";
import { above, partNote, slotTitle, type Module, type Option, type Place } from "../lib/fitting";

const props = defineProps<{ place: Place; slug: string; tree: Place[]; /** For a slot that takes those. */ modules: Module[] | null; /** Slots like this one, itself first. */ same: Place[] }>();
const emit = defineEmits<{ part: [places: Place[], option: Option | null]; module: [id: string | null]; close: [] }>();

const options = shallowRef<Option[] | null>(null);
const problem = ref<string | null>(null);
const filter = ref("");
const everywhere = ref(true);
let gone = false;

async function look() {
  problem.value = null;
  try {
    const { hardpointId, stock } = props.place.slot;
    const found = await invoke<Option[]>("slot_parts", { slug: props.slug, slot: hardpointId, stock: stock?.id ?? null, above: above(props.tree, props.place.path).map((p) => p.slot.hardpointId) });
    if (!gone) options.value = found;
  } catch (e) {
    if (!gone) problem.value = String(e);
  }
}

const current = computed(() => figuresOf(props.place.part));
const rows = computed(() => {
  const q = filter.value.trim().toLowerCase();
  return (options.value ?? [])
    .map((option) => {
      const figures = figuresOf(option.component);
      const was = current.value[0]?.key === figures[0]?.key ? current.value[0] : undefined;
      return { option, part: option.component, figures, change: was && figures[0] ? changeOf(was, figures[0]) : null };
    })
    .filter((r) => `${r.part.name}\n${partNote(r.part)}`.toLowerCase().includes(q))
    .sort((a, b) => (b.figures[0]?.value ?? 0) - (a.figures[0]?.value ?? 0) || a.part.name.localeCompare(b.part.name));
});
const fitting = computed(() => (props.modules ?? []).filter((m) => m.slot === props.place.path));
/** The hull's own filler is no module to choose. */
const holdsModule = computed(() => fitting.value.some((m) => m.id === props.place.part?.id));
const pick = (option: Option | null) => emit("part", everywhere.value ? props.same : [props.place], option);

const root = useTemplateRef<HTMLElement>("root");
onMounted(async () => {
  if (!props.modules) void look();
  await nextTick();
  root.value?.scrollIntoView({ block: "nearest" });
  root.value?.focus({ preventScroll: true });
});
onUnmounted(() => (gone = true));
</script>

<template>
  <div ref="root" class="picker" tabindex="-1" role="group" :aria-label="`Parts for ${slotTitle(place.slot.name)}`" @keydown.esc.stop="emit('close')">
    <div class="picker__top">
      <b>{{ slotTitle(place.slot.name) }}</b>
      <label v-if="same.length > 1" class="sub"><input v-model="everywhere" type="checkbox" /> all {{ same.length }} like it</label>
      <span class="spacer" />
      <button class="btn btn--xs btn--bare" @click="emit('close')">Close</button>
    </div>
    <ul v-if="modules">
      <li v-if="holdsModule"><button @click="emit('module', null)"><span class="name">Leave empty</span></button></li>
      <li v-for="m in fitting" :key="m.id"><button :class="{ on: m.id === place.part?.id }" @click="emit('module', m.id)"><span class="name">{{ m.name }}</span></button></li>
    </ul>
    <template v-else>
      <p v-if="problem" class="warn" role="alert">{{ problem }} <button class="btn btn--xs" @click="look">Try again</button></p>
      <p v-else-if="!options" class="sub" role="status">Loading the parts…</p>
      <template v-else>
        <input v-if="options.length > 8" v-model="filter" class="text" placeholder="Filter by name, class or grade" aria-label="Filter parts" spellcheck="false" autocomplete="off" />
        <ul>
          <li v-if="place.part"><button @click="pick(null)"><span class="name">Leave empty</span></button></li>
          <li v-for="r in rows" :key="r.part.id">
            <button :class="{ on: r.part.id === place.part?.id }" @click="pick(r.option)">
              <span class="name">{{ r.part.name }}<span class="sub">{{ [partNote(r.part), r.part.id === place.slot.stock?.id ? "Stock" : null].filter(Boolean).join(" · ") }}</span></span>
              <span class="figures">
                <span v-if="r.figures[0]">{{ r.figures[0].text }} <span v-if="r.change" :class="r.change.better ? 'better' : 'worse'">{{ r.change.text }}</span></span>
                <span class="sub">{{ r.figures.slice(1).map((f) => `${f.label} ${f.text}`).join(" · ") }}</span>
              </span>
            </button>
          </li>
        </ul>
        <p v-if="!rows.length" class="sub">Nothing matches.</p>
      </template>
    </template>
  </div>
</template>

<style scoped>
.picker { margin: 6px 0 12px; padding: 10px; background: var(--color-panel); border: 1px solid var(--color-primary); border-radius: 8px; outline: none; }
.picker p { margin: 6px 0; }
.picker__top { display: flex; align-items: center; gap: 12px; margin-bottom: 6px; font-size: 0.875rem; }
.picker__top label { display: flex; align-items: center; gap: 5px; cursor: pointer; }
.picker .text { width: 100%; margin-bottom: 6px; }
ul { max-height: 380px; margin: 0; padding: 0; overflow-y: auto; list-style: none; }
li button { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 44px; padding: 5px 8px; font: inherit; font-size: 0.875rem; text-align: left; color: var(--color-lifted); background: none; border: 0; border-radius: 5px; cursor: pointer; }
li button:hover, li button:focus-visible { outline: none; background: var(--color-control-hover); }
li button.on { box-shadow: inset 2px 0 var(--color-primary); }
.name { display: grid; flex: 1; min-width: 0; }
.figures { display: grid; max-width: 60%; text-align: right; font-variant-numeric: tabular-nums; }
.better { color: var(--color-success-text); }
.worse { color: var(--color-warning); }
</style>
