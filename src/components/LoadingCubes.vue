<script setup lang="ts">
// Four squares that fold open and shut, as on fleetyards.net (GPLv3, fleetyards/fleetyards),
// over the words that say what is being loaded. In the middle of its parent, which is positioned.
</script>

<template>
  <div class="cubes" role="status">
    <div class="cubes__box" aria-hidden="true"><i v-for="n in 4" :key="n" /></div>
    <span><slot /></span>
  </div>
</template>

<style scoped>
.cubes { position: absolute; inset: 0; display: grid; gap: 30px; place-content: center; justify-items: center; font-size: 0.8125rem; text-align: center; color: var(--color-text-dim); pointer-events: none; }
.cubes__box { display: grid; grid-template-columns: 1fr 1fr; width: 48px; height: 48px; transform: rotate(45deg); }
/* A little larger than their places, so that no gap shows between them. */
i { transform: scale(1.1) rotate(var(--turn)); }
i:nth-child(1) { --turn: 0deg; }
i:nth-child(2) { --turn: 90deg; --wait: 300ms; }
i:nth-child(4) { --turn: 180deg; --wait: 600ms; }
i:nth-child(3) { --turn: 270deg; --wait: 900ms; }
i::before { content: ""; display: block; width: 100%; height: 100%; background: var(--color-primary); transform-origin: 100% 100%; }
@media (prefers-reduced-motion: no-preference) {
  /* What is there at once shows none. */
  .cubes { animation: cubes-in 200ms 250ms ease-out backwards; }
  i::before { animation: cubes-fold 2.4s var(--wait, 0ms) infinite linear both; }
}
@keyframes cubes-in { from { opacity: 0; } }
@keyframes cubes-fold {
  0%, 10% { opacity: 0; transform: perspective(84px) rotateX(-180deg); }
  25%, 75% { opacity: 1; transform: perspective(84px) rotateX(0deg); }
  90%, 100% { opacity: 0; transform: perspective(84px) rotateY(180deg); }
}
</style>
