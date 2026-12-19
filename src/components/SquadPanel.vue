<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { faBurst, faCheck, faCopy, faPlus, faRightFromBracket, faRightToBracket } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { shipLabel } from "../lib/ship";

const emit = defineEmits<{ openSync: [] }>();

// Mirrors squad::Status in src-tauri/src/squad.rs.
interface Member {
  id: string;
  username: string;
  status: {
    condition: "ok" | "downed" | "dead" | "unknown";
    since: string | null;
    health: { current: number; max: number } | null;
    ship: { className: string; hull: number | null; shields: number | null; underFire: boolean | null } | null;
  } | null;
  at: string | null;
}
interface SquadStatus {
  access: "unlinked" | "no-scope" | "unavailable" | "ready";
  squad: { code: string; members: Member[] } | null;
  link: "off" | "connecting" | "live";
  problem: string | null;
  me: string | null;
  sharing: boolean;
  shareLocation: boolean;
  game: boolean;
  playing: boolean;
}

// A member quiet for longer than this has stopped sending, like on the website.
const STALE_MS = 10_000;

const status = ref<SquadStatus | null>(null);
const error = ref<string | null>(null);
const busy = ref(false);
const code = ref("");
const copied = ref(false);
const now = ref(Date.now());
let unlisten: UnlistenFn | null = null;
let timer = 0;

async function call(cmd: string, args?: Record<string, unknown>) {
  busy.value = true;
  error.value = null;
  try {
    status.value = await invoke<SquadStatus>(cmd, args);
    return true;
  } catch (e) {
    error.value = String(e);
    return false;
  } finally {
    busy.value = false;
  }
}

async function join() {
  if (await call("squad_join", { code: code.value })) code.value = "";
}

async function copy() {
  if (!status.value?.squad) return;
  try {
    await navigator.clipboard.writeText(status.value.squad.code);
    copied.value = true;
    window.setTimeout(() => (copied.value = false), 2000);
  } catch {
    error.value = "Could not copy the code.";
  }
}

// Says what is going out right now, not just what is switched on.
const shareHint = computed(() => {
  const s = status.value;
  if (!s?.game) return "Start Star Citizen to share your status.";
  if (!s.sharing) return "Off: the others see you as not sharing.";
  if (!s.playing) return "On, but the game isn't sending your status right now.";
  if (s.link !== "live") return "On, waiting for the connection.";
  return "Your squad sees your status.";
});

// A checkbox flips by itself; put it back if the switch didn't take.
async function toggle(cmd: string, e: Event, value: () => boolean) {
  const box = e.target as HTMLInputElement;
  await call(cmd, { on: box.checked });
  box.checked = value();
}

const link = computed(() => {
  if (status.value?.link === "live") return { tone: "success", text: "Live" };
  return { tone: "neutral", text: status.value?.problem ? "Reconnecting" : "Connecting" };
});

const rows = computed(() =>
  (status.value?.squad?.members ?? []).map((m) => {
    const s = m.status;
    const quiet = !m.at || now.value - new Date(m.at).getTime() > STALE_MS;
    const state = !s
      ? { tone: "neutral", text: "Not sharing" }
      : quiet
        ? { tone: "neutral", text: "No signal" }
        : {
            ok: { tone: "success", text: "OK" },
            downed: { tone: "warning", text: "Downed" },
            dead: { tone: "danger", text: "Dead" },
            unknown: { tone: "neutral", text: "Unknown" },
          }[s.condition] ?? { tone: "neutral", text: "Unknown" };
    const percent = (v: number | null | undefined) => (v === null || v === undefined ? "–" : `${Math.round(v * 100)} %`);
    return {
      id: m.id,
      name: m.username,
      me: m.id === status.value?.me,
      quiet,
      state,
      health: s?.health && s.health.max > 0 ? percent(s.health.current / s.health.max) : "–",
      ship: s ? (s.ship ? shipLabel(s.ship.className) : "On foot") : "–",
      hull: percent(s?.ship?.hull),
      shields: percent(s?.ship?.shields),
      underFire: !quiet && !!s?.ship?.underFire,
    };
  }),
);

onMounted(async () => {
  timer = window.setInterval(() => (now.value = Date.now()), 1000);
  unlisten = await listen<SquadStatus>("squad-status", (e) => (status.value = e.payload));
  status.value = await invoke<SquadStatus>("squad_status");
  // The squad may have been created, joined or left on the website.
  if (status.value.access !== "unlinked") call("squad_refresh");
});
onUnmounted(() => {
  unlisten?.();
  window.clearInterval(timer);
});
</script>

<template>
  <section v-if="status" class="squad">
    <h2 class="squad__title">Squad</h2>

    <div v-if="status.access === 'unlinked'" class="squad__block">
      <p class="sub">Connect your Fleetyards account to create a squad or join one.</p>
      <button class="btn btn--xs" @click="emit('openSync')">Open Fleetyards sync</button>
    </div>
    <div v-else-if="status.access === 'no-scope'" class="squad__block">
      <p class="sub">Squads need a new permission. Disconnect your Fleetyards account and connect it again to grant it.</p>
      <button class="btn btn--xs" @click="emit('openSync')">Open Fleetyards sync</button>
    </div>
    <p v-else-if="status.access === 'unavailable'" class="squad__block sub">Fleetyards doesn't offer squads yet.</p>

    <template v-else-if="status.squad">
      <div class="squad__block squad__head">
        <div>
          <div class="label">Join code</div>
          <div class="squad__code">{{ status.squad.code }}</div>
        </div>
        <button class="btn btn--xs squad__copy" @click="copy"><FaIcon :icon="copied ? faCheck : faCopy" /> {{ copied ? "Copied" : "Copy" }}</button>
        <span class="squad__spacer" />
        <span class="pill" :class="`pill--${link.tone}`">{{ link.text }}</span>
        <button class="btn btn--xs" :disabled="busy" @click="call('squad_leave')"><FaIcon :icon="faRightFromBracket" /> Leave</button>
      </div>
      <p v-if="status.problem" class="warn">{{ status.problem }}</p>

      <table class="members">
        <thead>
          <tr class="label">
            <th>{{ rows.length }} member{{ rows.length === 1 ? "" : "s" }}</th>
            <th>State</th>
            <th class="num">Health</th>
            <th>Ship</th>
            <th />
            <th class="num">Hull</th>
            <th class="num">Shields</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="m in rows" :key="m.id" :class="{ quiet: m.quiet }">
            <td class="name" :title="m.name">{{ m.name }}<span v-if="m.me" class="sub"> (you)</span></td>
            <td><span class="pill" :class="`pill--${m.state.tone}`">{{ m.state.text }}</span></td>
            <td class="num">{{ m.health }}</td>
            <td class="name" :title="m.ship">{{ m.ship }}</td>
            <td><span class="fire" :class="{ 'fire--on': m.underFire }"><FaIcon :icon="faBurst" /> Under fire</span></td>
            <td class="num">{{ m.hull }}</td>
            <td class="num">{{ m.shields }}</td>
          </tr>
        </tbody>
      </table>

      <div class="squad__block">
        <div class="label">Sharing</div>
        <label class="check">
          <input
            type="checkbox"
            :checked="status.sharing"
            :disabled="busy || (!status.sharing && !status.game)"
            @change="toggle('squad_set_sharing', $event, () => !!status?.sharing)"
          />
          Share my live status with this squad <span class="sub">(condition, health, oxygen, pulse, ship, hull, shields)</span>
        </label>
        <label class="check">
          <input
            type="checkbox"
            :checked="status.shareLocation"
            :disabled="busy"
            @change="toggle('squad_set_location', $event, () => !!status?.shareLocation)"
          />
          Include where I am <span class="sub">(the place's name, never coordinates)</span>
        </label>
        <p class="sub">{{ shareHint }} Sharing ends when the game closes or you leave the squad.</p>
      </div>
    </template>

    <template v-else>
      <div class="squad__block">
        <div class="label">Join a squad</div>
        <form class="join" @submit.prevent="join">
          <input v-model="code" class="join__input" maxlength="9" placeholder="Code" aria-label="Squad code" autocomplete="off" spellcheck="false" />
          <button class="btn btn--xs" type="submit" :disabled="busy || !code.trim()"><FaIcon :icon="faRightToBracket" /> Join</button>
        </form>
      </div>
      <div class="squad__block">
        <div class="label">Or start one</div>
        <p class="sub">You get a code to pass on to the others.</p>
        <button class="btn btn--xs" :disabled="busy" @click="call('squad_create')"><FaIcon :icon="faPlus" /> Create squad</button>
      </div>
      <p v-if="status.problem" class="warn">{{ status.problem }}</p>
    </template>

    <p v-if="error" class="warn" role="alert">{{ error }}</p>
  </section>
  <p v-else class="state">Loading…</p>
</template>

<style scoped>
.squad {
  flex: 1;
  min-width: 0;
  height: 100%;
  padding: 4px 18px 12px;
  overflow-y: auto;
}
.squad__title {
  margin: 8px 0 4px;
  font-family: var(--orbitron);
  font-size: 15px;
  color: var(--color-lifted);
}
.squad p { margin: 0; }
.squad__block {
  display: grid;
  gap: 6px;
  justify-items: start;
  padding: 10px 0;
  border-top: 1px solid var(--color-edge-faint);
}
.squad__head {
  display: flex;
  align-items: center;
  gap: 12px;
}
.squad__spacer { flex: 1; }
.squad__copy { min-width: 84px; }
.squad__code {
  font-family: var(--orbitron);
  font-size: 22px;
  font-weight: 600;
  letter-spacing: 0.2em;
  color: var(--color-lifted);
  user-select: all;
}

.join { display: flex; gap: 8px; align-items: center; }
.join__input {
  width: 130px;
  height: 29px;
  padding: 0 10px;
  font-family: var(--orbitron);
  font-size: 13px;
  letter-spacing: 0.16em;
  text-transform: uppercase;
  color: var(--color-lifted);
  background: rgb(0 0 0 / 0.5);
  border: 1px solid var(--color-edge);
  border-radius: var(--radius-control);
}
.join__input::placeholder { text-transform: none; letter-spacing: 0.04em; color: var(--color-gray-light); }
.join__input:focus { outline: none; border-color: var(--color-primary); }

/* Fixed columns: every value stays in its place, whatever the others show. */
.members {
  width: 100%;
  margin-bottom: 8px;
  table-layout: fixed;
  border-collapse: collapse;
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
}
.members th { padding: 6px 8px 6px 0; font-weight: 400; text-align: left; white-space: nowrap; }
.members th:nth-child(2) { width: 118px; }
.members th:nth-child(3) { width: 74px; }
.members th:nth-child(5) { width: 112px; }
.members th:nth-child(6) { width: 66px; }
.members th:nth-child(7) { width: 78px; }
.members td { height: 34px; padding: 0 8px 0 0; border-top: 1px solid var(--color-edge-faint); white-space: nowrap; }
.members .num { text-align: right; }
.members td.num { color: var(--color-lifted); }
.members .num + td, .members .num + th:not(.num) { padding-left: 14px; }
.name { overflow: hidden; text-overflow: ellipsis; color: var(--color-lifted); }
.quiet td { opacity: 0.6; }

.pill {
  display: inline-flex;
  justify-content: center;
  min-width: 104px;
  padding: 2px 8px;
  font-family: var(--orbitron);
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  white-space: nowrap;
  border: 1px solid;
  border-radius: 6px;
}
.pill--success { color: #8fd18f; border-color: rgb(92 184 92 / 0.5); background: rgb(92 184 92 / 0.14); }
.pill--warning { color: #ffa25c; border-color: rgb(250 104 0 / 0.5); background: rgb(250 104 0 / 0.14); }
.pill--danger { color: #f0838e; border-color: rgb(220 53 69 / 0.5); background: rgb(220 53 69 / 0.14); }
.pill--neutral { color: var(--color-text); border-color: var(--color-edge); background: rgb(122 130 136 / 0.12); }

.fire { visibility: hidden; font-weight: 600; color: #f0838e; }
.fire--on { visibility: visible; }
.warn { color: var(--color-warning); }
</style>
