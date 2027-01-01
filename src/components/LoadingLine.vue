<script setup lang="ts">
// A line that runs along the top of its parent while that is being loaded, as on fleetyards.net
// (GPLv3, fleetyards/fleetyards). It lies over the parent's edge, so nothing moves for it.
defineProps<{ on: boolean }>();
</script>

<template>
  <span class="loading-line" :class="{ 'loading-line--on': on }" aria-hidden="true" />
</template>

<style scoped>
.loading-line { position: absolute; top: 0; right: 0; left: 0; z-index: 2; display: block; overflow: hidden; height: 2px; opacity: 0; pointer-events: none; transition: opacity 150ms ease; }
.loading-line--on { opacity: 1; background: color-mix(in srgb, var(--color-gray-light) 18%, transparent); }
.loading-line--on::before { content: ""; position: absolute; inset: 0 auto 0 0; width: 40%; background: var(--color-primary); }
@media (prefers-reduced-motion: no-preference) { .loading-line--on::before { animation: loading-line-run 1.2s ease-in-out infinite; } }
@media (prefers-reduced-motion: reduce) { .loading-line--on::before { width: 100%; opacity: 0.6; } }
@keyframes loading-line-run { from { transform: translateX(-100%); } to { transform: translateX(250%); } }
</style>
