<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { faBurst, faCheck, faCopy, faPlus, faRightFromBracket, faRightToBracket } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import SettingRow from "./SettingRow.vue";
import SquadEvents from "./SquadEvents.vue";
import { byShip, memberView, type SquadStatus } from "../lib/squad";

const emit = defineEmits<{ openSync: [] }>();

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
  if (!s?.sharing) return "Off for this squad: the others see you as not sharing.";
  if (!s.game) return "On: your squad sees your status once you're in game.";
  if (!s.playing) return "On, but the game isn't sending your status right now.";
  if (s.link !== "live") return "On, waiting for the connection.";
  return "Your squad sees your condition, health, oxygen, pulse, ship, hull and shields, your server, and the time left in a quantum jump.";
});

const link = computed(() => {
  if (status.value?.link === "live") return { tone: "success", text: "Live" };
  return { tone: "neutral", text: status.value?.problem ? "Reconnecting" : "Connecting" };
});

const place = computed(() => {
  const s = status.value;
  if (s?.squad?.event) return { on: s.shareLocationEvents, hint: "Names of places and of quantum destinations, never coordinates. Only for the squads of events" };
  return { on: !!s?.shareLocation, hint: "Names of places and of quantum destinations, never coordinates" };
});

const percent = (v: number | null) => (v === null ? "–" : `${Math.round(v * 100)} %`);
const rows = computed(() =>
  (status.value?.squad?.members ?? []).map((m) => ({ ...memberView(m, now.value, status.value?.shard), me: m.id === status.value?.me })),
);
const groups = computed(() => byShip(rows.value));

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
    <div class="squad__main">
      <div v-if="status.access === 'unlinked'" class="squad__block">
        <p class="sub">Connect your Fleetyards account to create a squad or join one.</p>
        <button class="btn btn--xs" @click="emit('openSync')">Open Fleetyards sync</button>
      </div>
      <div v-else-if="status.access === 'no-scope'" class="squad__block">
        <p class="sub">Squads need a new permission. Update it on the Fleetyards sync page; your browser opens once to confirm.</p>
        <button class="btn btn--xs" @click="emit('openSync')">Open Fleetyards sync</button>
      </div>
      <p v-else-if="status.access === 'unavailable'" class="squad__block sub">Fleetyards doesn't offer squads yet.</p>

      <template v-else-if="status.squad">
        <div class="squad__block squad__head">
          <div class="squad__id">
            <div class="label" :title="status.squad.event?.title">{{ status.squad.event ? `Join code · ${status.squad.event.title}` : "Join code" }}</div>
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
              <th class="name">{{ rows.length }} member{{ rows.length === 1 ? "" : "s" }}</th>
              <th>State</th>
              <th class="num">Health</th>
              <th>Ship</th>
              <th class="num">Hull</th>
              <th class="num">Shields</th>
              <th>Server</th>
            </tr>
          </thead>
          <TransitionGroup v-for="g in groups" :key="g.key" tag="tbody" name="list" appear>
            <tr key="ship" class="ship">
              <th colspan="7" scope="rowgroup">
                {{ g.label }}
                <span v-if="g.key" class="sub">{{ g.aboard }} of {{ g.members.length }} aboard</span>
              </th>
            </tr>
            <tr v-for="m in g.members" :key="m.id" :class="{ quiet: m.quiet }">
              <td class="name" :title="m.name">{{ m.name }}<span v-if="m.me" class="sub"> (you)</span>
                <div v-if="m.jump" class="where"><span class="where__name">{{ m.jump.to ? `To ${m.jump.to}` : "Quantum travel" }}</span><span>{{ m.jump.left }}</span></div>
                <div v-else-if="m.place" class="where" :title="m.placePath ?? undefined"><span class="where__name">{{ m.place }}</span></div>
              </td>
              <td><span class="pill" :class="`pill--${m.state.tone}`">{{ m.state.text }}</span></td>
              <td class="num">{{ percent(m.health) }}</td>
              <td v-if="m.underFire" class="fire"><FaIcon :icon="faBurst" /> Under fire</td>
              <td v-else>{{ !m.shared ? "–" : m.onFoot ? "On foot" : "Aboard" }}</td>
              <td class="num">{{ percent(m.hull) }}</td>
              <td class="num">{{ percent(m.shields) }}</td>
              <td>
                <span v-if="!m.me && m.sameServer" class="server server--same">Yours</span>
                <span v-else-if="!m.me && m.sameServer === false" class="server server--other">Another</span>
                <span v-else class="sub">–</span>
              </td>
            </tr>
          </TransitionGroup>
        </table>
      </template>

      <template v-else>
        <p class="squad__block sub">
          In a squad, the others see your live status while you play: condition, health, oxygen, pulse, ship, your server and the time left in a quantum jump<template
            v-if="status.shareLocation"
            >, and where you are and are going</template
          >. You can switch that off at any time.
        </p>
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
    </div>

    <div v-if="status.access === 'ready'" class="squad__side">
      <template v-if="status.squad">
        <SettingRow title="Share my live status with this squad" :hint="shareHint" :on="status.sharing" :disabled="busy" @change="call('squad_set_sharing', { on: $event })" />
        <SettingRow
          title="Include where I am and where I'm going"
          :hint="place.hint"
          :on="place.on"
          :disabled="busy"
          @change="call('squad_set_location', { on: $event })"
        />
      </template>
      <SquadEvents
        :status="status"
        :now="now"
        :busy="busy"
        @join="call('squad_join_event', { id: $event })"
        @auto="call('squad_set_join_events', { on: $event })"
      />
    </div>

    <p v-if="error" class="warn" role="alert">{{ error }}</p>
  </section>
  <p v-else class="state waiting">Loading…</p>
</template>

<style scoped>
.squad {
  flex: 1;
  min-width: 0;
}
.squad p { margin: 0; }
/* Side by side where there is room. */
@media (min-width: 1200px) {
  .squad { display: grid; grid-template-columns: minmax(0, 1fr) minmax(400px, 30%); column-gap: 48px; align-items: start; }
  .squad__side > .events:first-child { padding-top: 0; border-top: 0; }
}
.squad__block {
  display: grid;
  gap: 6px;
  justify-items: start;
  padding: 10px 0;
  border-top: 1px solid var(--color-edge-faint);
}
.squad__block:first-child { border-top: 0; padding-top: 0; }
.squad__head {
  display: flex;
  align-items: center;
  gap: 12px;
}
.squad__id { min-width: 0; }
.squad__id .label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.squad__head > :not(.squad__id) { flex-shrink: 0; }
.squad__spacer { flex: 1; }
.squad__copy { min-width: 84px; }
.squad__code {
  font-family: var(--display);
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
  font-family: var(--display);
  font-size: 13px;
  letter-spacing: 0.16em;
  text-transform: uppercase;
  color: var(--color-lifted);
  background: var(--color-field);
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
.members th:nth-child(4) { width: 112px; }
.members th:nth-child(5) { width: 58px; }
.members th:nth-child(6) { width: 78px; }
.members th:nth-child(7) { width: 80px; }
@media (min-width: 1200px) {
  .members th:nth-child(n + 2) { width: 11%; }
  .members th:nth-child(2) { width: 14%; }
}
.server { font-weight: 600; }
.server--same { color: var(--color-success-text); }
.server--other { color: var(--color-warning-text); }
.members td { height: 34px; padding: 0 8px 0 0; border-top: 1px solid var(--color-edge-faint); white-space: nowrap; }
.members .ship th { padding-top: 14px; font-family: var(--display); font-size: 12px; letter-spacing: 0.06em; color: var(--color-lifted); }
.members .ship .sub { margin-left: 8px; font-family: "Open Sans", sans-serif; letter-spacing: 0; }
.members .num { text-align: right; }
.members td.num { color: var(--color-lifted); }
.members .num + td, .members .num + th:not(.num) { padding-left: 14px; }
.name { overflow: hidden; text-overflow: ellipsis; }
td.name { color: var(--color-lifted); }
.where { display: flex; gap: 8px; padding-bottom: 6px; font-size: 12px; line-height: 15px; color: var(--color-text-dim, #959595); }
.where__name { overflow: hidden; text-overflow: ellipsis; }
.quiet td { opacity: 0.6; }

.pill {
  display: inline-flex;
  justify-content: center;
  min-width: 104px;
  padding: 2px 8px;
  font-family: var(--display);
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  white-space: nowrap;
  border: 1px solid;
  border-radius: 6px;
}
.pill--success { color: var(--color-success-text); border-color: color-mix(in srgb, var(--color-success) 50%, transparent); background: color-mix(in srgb, var(--color-success) 14%, transparent); }
.pill--warning { color: var(--color-warning-text); border-color: color-mix(in srgb, var(--color-warning) 50%, transparent); background: color-mix(in srgb, var(--color-warning) 14%, transparent); }
.pill--danger { color: var(--color-danger-text); border-color: color-mix(in srgb, var(--color-danger) 50%, transparent); background: color-mix(in srgb, var(--color-danger) 14%, transparent); }
.pill--neutral { color: var(--color-text); border-color: var(--color-edge); background: color-mix(in srgb, var(--color-gray-light) 12%, transparent); }

.fire { font-weight: 600; color: var(--color-danger-text); }
</style>
