<script setup lang="ts">
import { computed, ref } from "vue";
import { faPlus, faTrash } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { sameName, useEnemies, type Enemy } from "../lib/enemies";

const emit = defineEmits<{ openSync: [] }>();

const { status, enemies, error, add, setNote, remove } = useEnemies();
const name = ref("");
const note = ref("");
const filter = ref("");
const removing = ref<string | null>(null);

const known = computed(() => enemies.value.find((e) => sameName(e.name, name.value)));
const shown = computed(() => {
  const q = filter.value.trim().toLowerCase();
  return enemies.value.filter((e) => `${e.name}\n${e.note}`.toLowerCase().includes(q));
});

const sync = computed(() => {
  const s = status.value;
  switch (s?.state) {
    case "synced":
      return { text: s.waiting ? "Saving to your Fleetyards account…" : "Synced with your Fleetyards account. Only you see it." };
    case "local":
      return { text: "On this computer only. Connect your Fleetyards account to have it everywhere.", action: "Connect" };
    case "off":
      return { text: "On this computer only: syncing the list is switched off.", action: "Open sync settings" };
    case "no-scope":
      return { text: "On this computer only: your Fleetyards login needs a new permission to sync it.", action: "Update permissions", warn: true };
    case "unavailable":
      return { text: "On this computer only: Fleetyards doesn't offer this list yet." };
    case "error":
      return { text: `Not synced right now. ${s.problem ?? ""}`, warn: true };
    default:
      return null;
  }
});

async function submit() {
  if (known.value || !name.value.trim()) return;
  if (await add(name.value, note.value)) name.value = note.value = filter.value = "";
}

async function saveNote(enemy: Enemy, e: Event) {
  const input = e.target as HTMLInputElement;
  if (input.value.trim() !== enemy.note) await setNote(enemy.name, input.value);
}

async function confirmRemove(enemy: Enemy) {
  if (removing.value !== enemy.name) {
    removing.value = enemy.name;
    return;
  }
  removing.value = null;
  await remove(enemy.name);
}
</script>

<template>
  <section class="enemies">
    <p class="hint">Players you want to recognise again.</p>
    <p v-if="sync" class="sync sub" :class="{ warn: sync.warn }" role="status">
      <span>{{ sync.text }}</span>
      <button v-if="sync.action" class="btn btn--xs" @click="emit('openSync')">{{ sync.action }}</button>
    </p>
    <form class="add" @submit.prevent="submit">
      <input v-model="name" class="text add__name" placeholder="Player name" aria-label="Player name" maxlength="60" spellcheck="false" autocomplete="off" />
      <input v-model="note" class="text add__note" placeholder="Note (optional)" aria-label="Note" maxlength="200" autocomplete="off" />
      <button class="btn btn--xs" type="submit" :disabled="!name.trim() || !!known"><FaIcon :icon="faPlus" /> Add</button>
    </form>
    <p v-if="known" class="sub" role="status">{{ known.name }} is already on the list.</p>
    <p v-if="error" class="warn" role="alert">{{ error }}</p>

    <template v-if="enemies.length">
      <div class="head">
        <span class="label">{{ enemies.length }} {{ enemies.length === 1 ? "player" : "players" }}</span>
        <input v-model="filter" class="text head__filter" placeholder="Filter by name or note" aria-label="Filter by name or note" spellcheck="false" autocomplete="off" />
      </div>
      <TransitionGroup tag="ul" name="list" appear>
        <li v-for="e in shown" :key="e.name">
          <span class="name" :title="e.name">{{ e.name }}</span>
          <input
            class="text note"
            :value="e.note"
            :aria-label="`Note on ${e.name}`"
            placeholder="Add a note"
            maxlength="200"
            autocomplete="off"
            @change="saveNote(e, $event)"
            @keydown.enter="($event.target as HTMLInputElement).blur()"
          />
          <span class="sub date">{{ new Date(e.addedAt).toLocaleDateString() }}</span>
          <button
            class="btn btn--xs remove"
            :title="`Remove ${e.name}`"
            :aria-label="removing === e.name ? `Confirm removing ${e.name}` : `Remove ${e.name}`"
            @click="confirmRemove(e)"
            @blur="removing = null"
          >
            <template v-if="removing === e.name">Remove?</template>
            <FaIcon v-else :icon="faTrash" />
          </button>
        </li>
      </TransitionGroup>
      <p v-if="!shown.length" class="sub">Nobody on the list matches.</p>
    </template>
    <p v-else-if="!error" class="sub arrive">Nobody on the list yet.</p>
  </section>
</template>

<style scoped>
.enemies { min-width: 0; }
.enemies p { margin: 0 0 10px; }
.hint { font-size: 0.875rem; }
.sync { display: flex; align-items: center; gap: 10px; }
.sync.warn { color: var(--color-warning); }
.add { display: flex; gap: 8px; max-width: 760px; margin-bottom: 10px; }
.add__name { width: 200px; }
.add__note { flex: 1; min-width: 0; }
.head { display: flex; align-items: center; justify-content: space-between; margin: 18px 0 6px; }
.head__filter { width: 220px; }
ul { margin: 0; padding: 0; list-style: none; }
@media (min-width: 1200px) { ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(560px, 1fr)); column-gap: 40px; } }
li { display: flex; align-items: center; gap: 10px; min-height: 42px; border-top: 1px solid var(--color-edge-faint); }
.name { flex: none; width: 190px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; color: var(--color-lifted); user-select: text; }
.note { flex: 1; min-width: 0; }
.note:not(:hover, :focus) { background: transparent; border-color: transparent; }
.date { flex: none; width: 84px; text-align: right; }
.remove { flex: none; width: 78px; }
</style>
