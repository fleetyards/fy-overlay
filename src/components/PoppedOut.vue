<script setup lang="ts">
// Stands in for a page that is in a window of its own.
import { ref } from "vue";
import { faArrowUpRightFromSquare } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { popIn, popOut, type LivePage } from "../lib/live";

const props = defineProps<{ page: LivePage; title: string }>();
const error = ref<string | null>(null);
async function run(action: (page: LivePage) => Promise<unknown>) {
  error.value = null;
  try {
    await action(props.page);
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <section class="popped">
    <FaIcon :icon="faArrowUpRightFromSquare" class="popped__icon" />
    <p>The {{ title.toLowerCase() }} is in a window of its own.</p>
    <div class="popped__do">
      <button class="btn btn--xs" @click="run(popOut)">Go to the window</button>
      <button class="btn btn--xs" @click="run(popIn)">Bring it back here</button>
    </div>
    <p v-if="error" class="warn" role="alert">{{ error }}</p>
  </section>
</template>

<style scoped>
.popped { display: grid; justify-items: center; gap: 14px; padding: 90px 0; text-align: center; color: var(--color-text-dim); }
.popped p { margin: 0; }
.popped__icon { font-size: 1.75rem; color: var(--color-gray-light); }
.popped__do { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; }
</style>
