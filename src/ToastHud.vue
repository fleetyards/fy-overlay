<script setup lang="ts">
// The HUD's notifications, at the top centre of the screen
// (src-tauri/src/vitals/toasts.rs). A warning stays for as long as it is true,
// an event until a while after its start, a beacon for as long as the beacon key
// answers it.
// They look like the toasts of the Fleetyards web app (AppNotifications), without
// a close button: clicks go to the game.
import { computed, onMounted, onUnmounted, ref, shallowRef, useTemplateRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { kindOf, money, placeName, useBeacons } from "./lib/beacons";
import type { Hotkey, HotkeyChange } from "./lib/settings";
import type { Level } from "./lib/ship";
import { elapsed, eventViews, type SquadStatus } from "./lib/squad";
import type { Vitals } from "./lib/vitals";
import "./hud.css";

/** How long a toast stays that doesn't last. */
const SHOWN_MS = 120_000;
/** The missing helmet, after getting up. */
const HELMET_MS = 30_000;
/** A new beacon: as ALERT_SECS in src-tauri/src/beacons.rs. */
const BEACON_MS = 30_000;
/** What happened to a beacon. */
const NOTICE_MS = 30_000;

interface Toast {
  key: string;
  level: Level;
  title: string;
  value?: string;
  /** May have several lines. */
  note?: string;
  /** Stays until it is no longer true. */
  lasts?: boolean;
  /** How long it stays otherwise. */
  ms?: number;
}

const EXAMPLE: Toast = { key: "example", level: "", title: "Notifications", note: "Warnings, beacons and your fleet events show up here", lasts: true };

const root = useTemplateRef<HTMLElement>("root");
const locked = ref(true);
const now = ref(Date.now());
const vitals = shallowRef<Vitals | null>(null);
const squad = shallowRef<SquadStatus | null>(null);
const { status: beacons } = useBeacons();
const beaconKey = ref<string | null>(null);
const fresh = (at: string, ms: number) => now.value - new Date(at).getTime() < ms;

const warnings = computed(() => {
  const v = vitals.value;
  const list: Toast[] = [];
  if (!v?.live) return list;
  if (v.condition === "dead") list.push({ key: "dead", level: "bad", title: "Dead", value: elapsed(v.since, now.value), lasts: true });
  if (v.condition === "downed") list.push({ key: "downed", level: "warn", title: "Downed", value: elapsed(v.since, now.value), lasts: true });
  const alive = v.condition !== "dead";
  const airless = v.breathable === false;
  if (alive && v.helmet === false && airless) list.push({ key: "helmet", level: "bad", title: "Put your helmet on", note: "No breathable air", lasts: true });
  else if (alive && v.helmet === false && v.leftSeat && fresh(v.leftSeat, HELMET_MS))
    list.push({ key: `seat:${v.leftSeat}`, level: "warn", title: "No helmet on", note: "You left your seat without it", ms: HELMET_MS });
  if ((v.radiation ?? 0) > 0) list.push({ key: "radiation", level: "warn", title: "Radiation", value: v.radiation?.toFixed(2), lasts: true });
  if (airless && !(alive && v.helmet === false)) list.push({ key: "air", level: "warn", title: "No breathable air", lasts: true });
  return list;
});

// A new beacon and what happens to one. The player's own is on the vitals HUD.
const calls = computed(() => {
  const s = beacons.value;
  const list: Toast[] = [];
  if (!s || !vitals.value?.live) return list;
  const { alert, notice } = s;
  const b = alert && fresh(alert.at, BEACON_MS) ? s.beacons.find((b) => b.id === alert.id && !b.helping && !b.declined && b.helperCount < b.helpersWanted) : null;
  if (alert && b)
    list.push({
      key: `beacon:${alert.id}:${alert.at}`,
      level: "warn",
      title: `${b.user.username} ${kindOf(b.kind).needs}`,
      note: [[b.reward && money(b.reward), placeName(b.place)].filter(Boolean).join(" · "), b.note, beaconKey.value ? `${beaconKey.value}: I'm on my way` : "Answer it on the beacons page"].filter(Boolean).join("\n"),
      ms: BEACON_MS,
    });
  if (notice && fresh(notice.at, NOTICE_MS)) list.push({ key: `notice:${notice.at}`, level: "", title: notice.text, ms: NOTICE_MS });
  return list;
});

// Counts down from when the event's squad opens. Once it runs, it is said for a
// while, and again when the player gets into its squad.
const event = computed<Toast | null>(() => {
  const reason = vitals.value?.reason;
  // Nobody would see it before the game is there.
  if (!squad.value || !vitals.value || reason === "no-game" || reason === "starting") return null;
  const open = eventViews(squad.value, now.value).filter((e) => e.open && !e.left);
  const e = open.find((e) => e.joined) ?? open[0];
  if (!e) return null;
  return {
    key: `event:${e.key}:${e.joined}:${e.running}`,
    level: "",
    title: e.title,
    value: e.when,
    note: e.joined ? "You're in its squad" : "Join its squad on the squad page",
    lasts: !e.running,
  };
});

const current = computed(() => [...warnings.value, ...calls.value, ...(event.value ? [event.value] : [])]);

// Since when each is there. One that comes back is new again.
const since = ref<Record<string, number>>({});
watch(
  () => current.value.map((t) => t.key).join("|"),
  () => (since.value = Object.fromEntries(current.value.map((t) => [t.key, since.value[t.key] ?? Date.now()]))),
  { immediate: true },
);
const toasts = computed(() => {
  const shown = current.value.filter((t) => t.lasts || now.value - (since.value[t.key] ?? now.value) < (t.ms ?? SHOWN_MS));
  return shown.length || locked.value ? shown : [EXAMPLE];
});

const resize = new ResizeObserver(() => {
  if (root.value) invoke("toasts_fit", { height: root.value.offsetHeight });
});
const unlisten: UnlistenFn[] = [];
let timer = 0;

onMounted(async () => {
  document.documentElement.classList.add("hud");
  if (root.value) resize.observe(root.value);
  timer = window.setInterval(() => (now.value = Date.now()), 1000);
  unlisten.push(await listen<Vitals>("vitals", (e) => (vitals.value = e.payload)));
  unlisten.push(await listen<SquadStatus>("squad-status", (e) => (squad.value = e.payload)));
  unlisten.push(await getCurrentWindow().listen<boolean>("vitals-locked", (e) => (locked.value = e.payload)));
  unlisten.push(await listen<HotkeyChange>("hotkey", (e) => e.payload.action === "beacon" && (beaconKey.value = e.payload.hotkey?.label ?? null)));
  beaconKey.value = (await invoke<Hotkey | null>("get_hotkey", { action: "beacon" }))?.label ?? null;
  squad.value = await invoke<SquadStatus>("squad_status");
  vitals.value = await invoke<Vitals>("vitals_snapshot");
  locked.value = await invoke<boolean>("vitals_locked");
});
onUnmounted(() => {
  unlisten.forEach((u) => u());
  clearInterval(timer);
  resize.disconnect();
});
</script>

<template>
  <div ref="root" class="hud toasts">
    <TransitionGroup name="toast">
      <div v-for="t in toasts" :key="t.key" class="toast" :class="t.level && `toast--${t.level}`" role="status">
        <span class="toast__title">{{ t.title }}</span>
        <span v-if="t.value" class="toast__value">{{ t.value }}</span>
        <span v-if="t.note" class="toast__note">{{ t.note }}</span>
        <span v-if="!t.lasts" class="toast__progress" :style="{ animationDuration: `${t.ms ?? SHOWN_MS}ms` }" />
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
/* Without toasts it has no height, and the window next to none. */
.toasts { position: absolute; inset: 0 0 auto; display: flow-root; }
.toast {
  position: relative;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  gap: 2px 16px;
  align-items: center;
  /* Room for the shadow. */
  margin: 10px;
  padding: 16px;
  overflow: hidden;
  font-size: 16px;
  font-weight: 400;
  line-height: 1.5;
  color: #fff;
  background-color: #333;
  border-left: 4px solid var(--color-primary);
  border-radius: 4px;
  box-shadow: 0 0 10px rgb(0 0 0 / 0.5);
}
.opaque .toast { border-radius: 0; }
.toast--warn { border-left-color: var(--color-warning); }
.toast--bad { border-left-color: var(--color-danger); }
.toast__title,
.toast__note { min-width: 0; overflow-wrap: anywhere; }
.toast__value { white-space: nowrap; }
.toast__note { grid-column: 1 / 3; font-size: 14px; white-space: pre-line; color: var(--color-text); }
.toast__progress {
  position: absolute;
  bottom: 0;
  left: 0;
  width: 100%;
  height: 4px;
  background-color: rgb(0 0 0 / 0.2);
  animation: toast-progress linear forwards;
}
@keyframes toast-progress { to { width: 0; } }

.toast-enter-active,
.toast-leave-active { transition: opacity 0.5s cubic-bezier(0.55, 0, 0.1, 1), transform 0.5s cubic-bezier(0.55, 0, 0.1, 1); }
.toast-enter-from,
.toast-leave-to { opacity: 0; transform: scaleY(0.01); }
@media (prefers-reduced-motion: reduce) {
  .toast-enter-active,
  .toast-leave-active { transition: none; }
}
</style>
