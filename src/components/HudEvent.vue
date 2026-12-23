<script setup lang="ts">
// The next or running fleet event in the vitals HUD. Once the player is in its
// squad it only counts down to the start, and says so for a moment after joining.
import { computed, ref, watch } from "vue";
import { faCalendarDays } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { eventViews, type SquadStatus } from "../lib/squad";

const JOINED_MS = 30_000;

const props = defineProps<{ squad: SquadStatus; now: number }>();

const joinedAt = ref(0);
watch(
  () => props.squad.squad?.event && props.squad.squad.code,
  (code) => (joinedAt.value = code ? Date.now() : 0),
);

const event = computed(() => {
  const justJoined = props.now - joinedAt.value < JOINED_MS;
  const shown = eventViews(props.squad, props.now).filter((e) => e.open && !e.left && (!e.joined || !e.running || justJoined));
  return shown.find((e) => e.joined) ?? shown[0];
});
</script>

<template>
  <p v-if="event" class="event" role="status">
    <FaIcon :icon="faCalendarDays" class="event__icon" />
    <span class="event__title">{{ event.title }}</span>
    <span class="event__when">{{ event.when }}</span>
    <span class="event__note">{{ event.joined ? "You're in its squad" : "Join its squad on the squad page" }}</span>
  </p>
</template>

<style scoped>
.event {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  gap: 4px 6px;
  align-items: center;
  margin: 0;
  line-height: 15px;
}
.event__icon { color: var(--hud-bar); }
.event__title { overflow: hidden; font-size: 14px; line-height: 19px; text-overflow: ellipsis; white-space: nowrap; }
.event__when { font-family: var(--hud-display); font-size: 11px; }
.event__note { grid-column: 2 / 4; font-size: 12px; font-weight: 400; color: var(--hud-dim); }
</style>
