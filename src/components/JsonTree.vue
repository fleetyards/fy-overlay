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
.jt {
  font: 12px/1.45 ui-monospace, Consolas, monospace;
  min-width: 0;
}
.jt .jt {
  padding-left: 12px;
  border-left: 1px solid var(--color-edge-faint);
  grid-column: 1 / -1;
}
.jt__row {
  display: grid;
  grid-template-columns: minmax(120px, max-content) 1fr;
  column-gap: 12px;
}
.jt__key {
  color: var(--color-text-dim);
}
.jt__val {
  color: var(--color-lifted);
  overflow-wrap: anywhere;
}
.jt__val--true {
  color: var(--color-success);
}
.jt__val--false,
.jt__val--null {
  color: var(--color-gray-light);
}
.jt__val--number {
  color: var(--color-primary-tint);
}
.jt__empty {
  color: var(--color-gray-light);
}
</style>
