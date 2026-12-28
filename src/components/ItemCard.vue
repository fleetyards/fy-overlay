<script setup lang="ts">
import { computed, ref } from "vue";
import { faArrowUpRightFromSquare, faScaleBalanced } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { openUrl } from "../lib/open";
import { humanize, type Item } from "../lib/data";
import { headlines, sections } from "../lib/headlines";
import { flatten, format } from "../lib/stats";

const props = defineProps<{ item: Item; pinned?: boolean }>();
defineEmits<{ compare: [] }>();

const showAll = ref(false);
const heads = computed(() => headlines(props.item));
const groups = computed(() => sections(props.item));

// Ships get curated groups instead; for other items list every stat, grouped by
// its top-level section, without the zero entries (unused damage types and the like).
const rows = computed(() => (groups.value.length ? [] : flatten(props.item).filter((r) => r.value !== 0)));
const rowGroups = computed(() => {
  const out = new Map<string, typeof rows.value>();
  for (const r of rows.value) {
    const [head, ...rest] = r.label.split(" › ");
    const key = rest.length ? head : "General";
    const list = out.get(key) ?? [];
    list.push({ ...r, label: rest.length ? rest.join(" › ") : head });
    out.set(key, list);
  }
  return [...out].map(([title, rows]) => ({ title, rows }));
});

const badges = computed(() => {
  const i = props.item;
  const out: { label: string; value: string; accent?: boolean }[] = [];
  if (i.kind === "model") out.push({ label: "Type", value: "Ship" });
  else {
    if (i.size) out.push({ label: "Size", value: i.size, accent: true });
    if (i.grade) out.push({ label: "Grade", value: i.grade });
  }
  const type = i.typeLabel ?? i.type ?? i.category;
  if (type) out.push({ label: i.kind === "model" ? "Role" : "Type", value: humanize(type) });
  if (i.subType && i.subType !== type) out.push({ label: "Class", value: humanize(i.subType) });
  return out;
});
</script>

<template>
  <article>
    <div class="masthead">
      <img v-if="item.image" class="masthead__image" :src="item.image" alt="" loading="lazy" referrerpolicy="no-referrer" />
      <div>
        <h2 class="masthead__title">{{ item.name }}</h2>
        <p v-if="item.manufacturer?.name" class="masthead__mfr">{{ item.manufacturer.name }}</p>
        <div class="badges">
          <span v-for="b in badges" :key="b.label" class="badge" :class="{ 'badge--accent': b.accent }">
            <span class="badge__label">{{ b.label }}</span>
            <span class="badge__value">{{ b.value }}</span>
          </span>
        </div>
        <div class="actions">
          <button v-if="!pinned" class="btn" title="Ctrl+Enter in the result list" @click="$emit('compare')">
            <FaIcon :icon="faScaleBalanced" /> Compare
          </button>
          <span v-else class="sub">Pick a second item to compare.</span>
          <button class="btn" @click="openUrl(item.url)">
            Fleetyards <FaIcon :icon="faArrowUpRightFromSquare" />
          </button>
        </div>
      </div>
    </div>

    <h3 class="metrics__title"><span class="dot" />Metrics</h3>
    <div v-if="heads.length" class="hero">
      <div v-for="(h, i) in heads" :key="h.key" class="tile" :class="{ 'tile--primary': i === 0 }">
        <div class="tile__label">{{ h.label }}</div>
        <div class="tile__value">
          {{ h.text ?? format(h.value) }}<span v-if="h.unit" class="unit">{{ h.unit }}</span>
        </div>
      </div>
    </div>

    <section v-for="g in groups" :key="g.title" class="stat-group">
      <h4 class="stat-group__title">{{ g.title }}</h4>
      <div class="rows">
        <div v-for="r in g.rows" :key="r.key" class="row" :title="`${r.label}: ${r.text ?? format(r.value, r.unit)}`">
          <span class="row__label">{{ r.label }}</span>
          <span class="row__value">{{ r.text ?? format(r.value) }}<span v-if="r.unit && !r.text" class="unit"> {{ r.unit }}</span></span>
        </div>
      </div>
    </section>

    <template v-if="rows.length">
      <button class="toggle" @click="showAll = !showAll">{{ showAll ? "Hide" : "All" }} stats · {{ rows.length }}</button>
      <section v-for="g in showAll ? rowGroups : []" :key="g.title" class="stat-group">
        <h4 class="stat-group__title">{{ g.title }}</h4>
        <div class="rows">
          <div v-for="r in g.rows" :key="r.path" class="row" :title="r.label">
            <span class="row__label">{{ r.label }}</span>
            <span class="row__value">{{ format(r.value) }}</span>
          </div>
        </div>
      </section>
    </template>
  </article>
</template>
