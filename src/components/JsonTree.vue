<script setup lang="ts">
// Compact key/value view of a telemetry message (any JSON value).
defineOptions({ name: "JsonTree" });
defineProps<{ value: unknown }>();

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);
const isLeaf = (v: unknown) => v === null || typeof v !== "object";
const fmt = (v: unknown) => {
  if (typeof v === "number") return Number.isInteger(v) ? String(v) : v.toFixed(3);
  if (typeof v === "string") return v === "" ? '""' : v;
  return String(v);
};
const kind = (v: unknown) => (v === null ? "null" : typeof v === "boolean" ? (v ? "true" : "false") : typeof v);
</script>

<template>
  <div class="jt">
    <template v-if="Array.isArray(value)">
      <div v-if="!value.length" class="jt__empty">[ ]</div>
      <div v-for="(item, i) in value" :key="i" class="jt__row">
        <span class="jt__key">{{ i }}</span>
        <span v-if="isLeaf(item)" class="jt__val" :class="`jt__val--${kind(item)}`">{{ fmt(item) }}</span>
        <JsonTree v-else :value="item" />
      </div>
    </template>
    <template v-else-if="isObj(value)">
      <div v-if="!Object.keys(value).length" class="jt__empty">{ }</div>
      <div v-for="(item, key) in value" :key="key" class="jt__row">
        <span class="jt__key">{{ key }}</span>
        <span v-if="isLeaf(item)" class="jt__val" :class="`jt__val--${kind(item)}`">{{ fmt(item) }}</span>
        <JsonTree v-else :value="item" />
      </div>
    </template>
    <span v-else class="jt__val">{{ fmt(value) }}</span>
  </div>
</template>

<style scoped>
/* Fleetyards metric rows: dim key, bright tabular value, faint dividers. */
.jt {
  font-size: 12.5px;
  line-height: 1.45;
  min-width: 0;
  font-variant-numeric: tabular-nums;
}
.jt .jt {
  grid-column: 1 / -1;
  margin: 2px 0 4px;
  padding-left: 12px;
  border-left: 2px solid var(--color-edge-faint);
}
.jt__row {
  display: grid;
  grid-template-columns: minmax(130px, max-content) 1fr;
  column-gap: 14px;
  padding: 3px 0;
  border-bottom: 1px solid rgb(122 130 136 / 0.09);
}
.jt__row:last-child {
  border-bottom: 0;
}
.jt__key {
  color: var(--color-text-dim);
}
.jt__val {
  color: var(--color-lifted);
  font-weight: 600;
  text-align: right;
  overflow-wrap: anywhere;
}
.jt__val--true {
  color: var(--color-success);
}
.jt__val--false,
.jt__val--null {
  color: var(--color-gray-light);
  font-weight: 400;
}
.jt__empty {
  color: var(--color-gray-light);
}
</style>
