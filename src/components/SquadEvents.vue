<script setup lang="ts">
// The fleet events whose squads the player can join, on the squad page.
import { computed } from "vue";
import { faRightToBracket } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import SettingRow from "./SettingRow.vue";
import { eventViews, type SquadStatus } from "../lib/squad";

const props = defineProps<{ status: SquadStatus; now: number; busy: boolean }>();
const emit = defineEmits<{ join: [id: string]; auto: [on: boolean] }>();

const events = computed(() => eventViews(props.status, props.now));
</script>

<template>
  <div class="events">
    <div class="label">Fleet events</div>
    <p v-if="!events.length" class="sub">Events you're confirmed for show up here shortly before they start.</p>
    <TransitionGroup name="list" appear>
      <div v-for="e in events" :key="e.key" class="event">
        <span class="event__text">
          <span class="event__title" :title="e.title">{{ e.title }}</span>
          <span class="sub">{{ e.fleet }} · {{ e.running ? "running now" : `starts ${e.when}` }}</span>
        </span>
        <span v-if="e.joined" class="sub">You're in its squad</span>
        <button v-else-if="e.open" class="btn btn--xs" :disabled="busy" @click="emit('join', e.id)"><FaIcon :icon="faRightToBracket" /> Join squad</button>
        <span v-else class="sub">Its squad opens 15 min before</span>
      </div>
    </TransitionGroup>
    <SettingRow
      title="Join the squads of my events by itself"
      hint="While you play, from 15 minutes before the start, if you're confirmed and not in another squad. The members then see your live status."
      :on="status.joinEvents"
      :disabled="busy"
      @change="emit('auto', $event)"
    />
  </div>
</template>

<style scoped>
.events { padding: 10px 0; border-top: 1px solid var(--color-edge-faint); }
.events p { margin: 4px 0 0; }
.event { display: flex; align-items: center; gap: 12px; min-height: 44px; }
.event__text { flex: 1; min-width: 0; display: grid; }
.event__title { overflow: hidden; color: var(--color-lifted); text-overflow: ellipsis; white-space: nowrap; }
</style>
