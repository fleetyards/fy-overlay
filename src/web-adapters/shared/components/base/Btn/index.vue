<script setup lang="ts">
defineProps<{ block?: boolean }>();
</script>

<template>
  <button type="button" class="btn btn--sm" :class="{ 'btn--block': block }"><slot /></button>
</template>

<style scoped>
.btn--block { width: 100%; }
</style>
