<script setup lang="ts">
// The web app's dashboard panel: a slim Panel with a divided metric heading.
defineProps<{ title: string; meta?: string | null; flush?: boolean; bare?: boolean }>();
</script>

<template>
  <section class="dpanel" :class="{ 'dpanel--bare': bare, 'dpanel--tools': !!$slots.tools }" :aria-label="bare ? title : undefined">
    <h2 v-if="!bare || $slots.tools" class="dpanel__head">
      <span class="dpanel__title"><span class="dot" />{{ title }}</span>
      <span v-if="$slots.tools" class="dpanel__tools"><slot name="tools" /></span>
      <span v-if="meta" class="dpanel__meta" :title="meta">{{ meta }}</span>
    </h2>
    <!-- With tools it is being customized, and only shows an example. -->
    <div class="dpanel__body" :inert="!!$slots.tools" :class="{ 'dpanel__body--flush': flush }"><slot /></div>
  </section>
</template>

<style scoped>
.dpanel {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-width: 0;
  background: var(--pattern), linear-gradient(var(--color-surface), var(--color-surface));
  border: 1px solid var(--color-edge);
  border-radius: var(--r);
  corner-shape: var(--corner);
  box-shadow: var(--shadow-panel);
}
.dpanel__head {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin: 0;
  padding: 14px 16px;
  font-weight: 400;
  line-height: 1.5;
  background: var(--head);
  border-bottom: 1px solid var(--color-edge-soft);
  border-radius: 11px 11px 0 0;
}
.dpanel__title {
  display: flex;
  flex: none;
  align-items: center;
  gap: 11px;
  font-family: var(--display);
  font-size: 13px;
  letter-spacing: 0.2em;
  text-transform: uppercase;
  color: var(--color-lifted);
}
.dpanel__meta { min-width: 0; overflow: hidden; font-size: 0.8125rem; text-overflow: ellipsis; white-space: nowrap; color: var(--color-text-dim); }
.dpanel__title:has(+ .dpanel__tools) { flex: 0 1 auto; min-width: 0; overflow: hidden; white-space: nowrap; }
.dpanel__tools { display: flex; flex: none; gap: 2px; margin: -5px -8px -5px 0; }
.dpanel__body { display: flex; flex: 1 1 auto; min-height: 0; overflow-y: auto; flex-direction: column; gap: 10px; padding: 14px 18px 18px; }
.dpanel--bare { position: relative; background: none; border-color: transparent; box-shadow: none; }
/* Only there while editing: over the picture, or its size would change. */
.dpanel--bare .dpanel__head { position: absolute; z-index: 1; top: 0; left: 0; right: 0; background: color-mix(in srgb, var(--color-panel-head) 92%, transparent); border-bottom: 0; }
.dpanel__body--flush { padding: 0; overflow: hidden; border-radius: 0 0 11px 11px; }
/* In line with the frames around it, in every look and size. */
.dpanel.dpanel--bare > .dpanel__body.dpanel__body { padding: 0; border-radius: 0; overflow: hidden; }
</style>
