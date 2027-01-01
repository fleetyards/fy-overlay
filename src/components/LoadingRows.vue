<script setup lang="ts">
// Grey places for the entries of a list that is being loaded, as on fleetyards.net. They keep
// still: the line along the edge of the list says that something is happening.
withDefaults(defineProps<{ count?: number; /** With a picture beside the words. */ icon?: boolean; /** Cards with a picture on top. */ cards?: boolean }>(), { count: 4 });
</script>

<template>
  <div class="loading-rows" :class="{ 'loading-rows--cards': cards }">
    <span class="sr-only" role="status"><slot /></span>
    <div v-for="n in count" :key="n" class="loading-rows__one" aria-hidden="true">
      <i v-if="icon || cards" class="loading-rows__well" />
      <span><i :style="{ width: `${[62, 48, 70, 55][n % 4]}%` }" /><i :style="{ width: `${[34, 42, 28, 38][n % 4]}%` }" /></span>
    </div>
  </div>
</template>

<style scoped>
.sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
.loading-rows { display: grid; gap: 8px; }
.loading-rows__one { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 10px; border: 1px solid var(--color-edge-soft); border-radius: 12px; }
.loading-rows__one > span { display: grid; flex: 1; gap: 8px; }
.loading-rows__one span > i { height: 10px; background: color-mix(in srgb, var(--color-gray-light) 18%, transparent); border-radius: 3px; }
.loading-rows__well { flex: none; width: 40px; height: 40px; background: var(--color-well); border-radius: 8px; }
.loading-rows--cards { grid-template-columns: repeat(auto-fill, minmax(min(300px, 100%), 1fr)); gap: 14px; }
.loading-rows--cards .loading-rows__one { display: block; overflow: hidden; padding: 0; }
.loading-rows--cards .loading-rows__well { display: block; width: 100%; height: 170px; border-radius: 0; }
.loading-rows--cards .loading-rows__one > span { padding: 16px 14px 18px; }
@media (prefers-reduced-motion: no-preference) {
  .loading-rows { animation: loading-rows-in 200ms 150ms ease-out backwards; }
  .loading-rows--cards .loading-rows__well { background: linear-gradient(90deg, transparent 20%, color-mix(in srgb, var(--color-gray-light) 18%, transparent) 50%, transparent 80%) 200% 0 / 200% 100% var(--color-well); animation: motion-sweep 1.5s ease-in-out infinite; }
}
@keyframes loading-rows-in { from { opacity: 0; } }
</style>
