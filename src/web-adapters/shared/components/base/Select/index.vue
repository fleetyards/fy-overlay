<script setup lang="ts">
// One choice from a list, with a search for the long ones. The web app's own
// does far more; this takes what the map's panels give it.
import type { FilterOption } from "@/services/fyApi";

type Option = FilterOption & { image?: string };

const props = defineProps<{
  name: string;
  label: string;
  options: Option[];
  modelValue?: string;
  searchable?: boolean;
  nullable?: boolean;
  unsorted?: boolean;
  /** Shown while nothing is chosen. */
  prompt?: string;
  /** Named even if it isn't among the options yet. */
  waiting?: boolean;
}>();
const emit = defineEmits<{ "update:modelValue": [value: string | undefined] }>();

/** Of eight hundred places nobody reads more. */
const SHOWN = 60;

const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const input = useTemplateRef<HTMLInputElement>("input");
const list = useTemplateRef<HTMLElement>("list");
const open = ref(false);
const query = ref("");
const at = ref(0);

const chosen = computed(() => props.options.find((o) => o.value === props.modelValue));
const sorted = computed(() => (props.unsorted ? props.options : [...props.options].sort((a, b) => a.label.localeCompare(b.label))));
const found = computed(() => {
  const words = query.value.trim().toLowerCase();
  if (!words) return sorted.value;
  const starts = (o: Option) => o.label.toLowerCase().startsWith(words);
  return sorted.value.filter((o) => o.label.toLowerCase().includes(words)).sort((a, b) => Number(starts(b)) - Number(starts(a)));
});
const shown = computed(() => found.value.slice(0, SHOWN));
watch(shown, () => (at.value = 0));

async function show() {
  query.value = "";
  open.value = true;
  await nextTick();
  at.value = Math.max(0, shown.value.findIndex((o) => o.value === props.modelValue));
  (input.value ?? list.value)?.focus();
  reveal();
}
function hide(back = true) {
  if (!open.value) return;
  open.value = false;
  if (back) root.value?.querySelector<HTMLElement>(".select__title")?.focus();
}
const reveal = () => nextTick(() => list.value?.children[at.value]?.scrollIntoView({ block: "nearest" }));
function choose(option: Option | undefined) {
  if (!option) return;
  emit("update:modelValue", option.value);
  hide();
}
function key(e: KeyboardEvent) {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (step) {
    at.value = Math.min(shown.value.length - 1, Math.max(0, at.value + step));
    reveal();
  } else if (e.key === "Enter") choose(shown.value[at.value]);
  else if (e.key === "Escape") hide();
  else return;
  e.preventDefault();
  e.stopPropagation();
}
const left = (e: FocusEvent) => root.value?.contains(e.relatedTarget as Node | null) || hide(false);
</script>

<template>
  <div ref="root" class="select" @focusout="left">
    <span :id="`${id}-label`" class="select__label">{{ label }}</span>
    <div class="select__row">
      <button type="button" class="select__title" :class="{ 'select__title--empty': !modelValue }" aria-haspopup="listbox" :aria-expanded="open" :aria-labelledby="`${id}-label ${id}-value`" :data-test="name" @click="open ? hide() : show()">
        <img v-if="chosen?.image" :src="chosen.image" alt="" />
        <span :id="`${id}-value`">{{ chosen?.label ?? modelValue ?? prompt ?? "Choose…" }}</span>
        <i class="fa-light fa-chevron-down" aria-hidden="true" />
      </button>
      <button v-if="nullable && modelValue" type="button" class="select__clear" :aria-label="`Clear ${label}`" title="Clear" @click="emit('update:modelValue', undefined)"><i class="fa-light fa-xmark" aria-hidden="true" /></button>
    </div>
    <div v-if="open" class="select__drop" @keydown="key">
      <input v-if="searchable" ref="input" v-model="query" class="text" placeholder="Search" :aria-label="`Search ${label}`" role="combobox" aria-expanded="true" :aria-controls="`${id}-list`" :aria-activedescendant="shown.length ? `${id}-${at}` : undefined" spellcheck="false" autocomplete="off" />
      <ul :id="`${id}-list`" ref="list" role="listbox" :aria-labelledby="`${id}-label`" :aria-activedescendant="shown.length ? `${id}-${at}` : undefined" tabindex="-1">
        <li v-for="(o, i) in shown" :id="`${id}-${i}`" :key="o.value" role="option" :aria-selected="o.value === modelValue" :class="{ on: i === at }" @pointermove="at = i" @mousedown.prevent @click="choose(o)">
          <img v-if="o.image" :src="o.image" alt="" loading="lazy" />
          <span>{{ o.label }}</span><small v-if="o.category">{{ o.category }}</small>
        </li>
      </ul>
      <p v-if="!shown.length">{{ waiting ? "Loading…" : "Nothing by that name." }}</p>
      <p v-else-if="found.length > shown.length">{{ found.length - shown.length }} more: search to find them.</p>
    </div>
  </div>
</template>

<style scoped>
.select { position: relative; }
.select__label { display: block; margin-bottom: 5px; font-size: 0.75rem; color: var(--color-text-dim); }
.select__row { display: flex; gap: 4px; }
.select__title, .select__clear { height: 36px; padding: 0 11px; font: inherit; font-size: 0.84375rem; color: var(--color-lifted); background: var(--color-field); border: 1px solid var(--color-edge); border-radius: var(--radius-control); cursor: pointer; }
.select__title { display: flex; flex: 1; align-items: center; gap: 8px; min-width: 0; text-align: left; }
.select__title:hover, .select__clear:hover { border-color: var(--color-edge-strong); }
.select__title:focus-visible, .select__clear:focus-visible { outline: 2px solid var(--color-primary); outline-offset: 1px; }
.select__title--empty { color: var(--color-text-dim); }
.select__title span { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.select__title i { flex: none; font-size: 0.625rem; color: var(--color-text-dim); }
.select__title img { flex: none; width: 34px; height: 22px; object-fit: contain; }
.select__clear { flex: none; width: 36px; padding: 0; color: var(--color-text-dim); }
.select__drop { margin-top: 4px; padding: 5px; background: var(--color-panel); border: 1px solid var(--color-edge); border-radius: var(--radius-control); }
.select__drop .text { width: 100%; }
.select__drop ul { max-height: 230px; margin: 4px 0 0; padding: 0; overflow-y: auto; list-style: none; outline: none; }
.select__drop li { display: flex; align-items: center; gap: 8px; min-height: 30px; padding: 3px 8px; font-size: 0.8125rem; color: var(--color-text); border-radius: 6px; cursor: pointer; }
.select__drop li.on { color: var(--color-lifted); background: color-mix(in srgb, var(--color-gray-light) 18%, transparent); }
.select__drop li[aria-selected="true"] { color: var(--color-primary-tint); }
.select__drop li span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.select__drop li img { flex: none; width: 40px; height: 24px; object-fit: contain; }
.select__drop small { flex: none; font-size: 0.6875rem; color: var(--color-text-dim); }
.select__drop p { margin: 4px 8px; font-size: 0.75rem; color: var(--color-text-dim); }
</style>
