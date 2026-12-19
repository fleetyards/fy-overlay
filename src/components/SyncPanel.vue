<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { faArrowsRotate, faCircleCheck, faCircleExclamation, faLink, faLinkSlash } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import { openUrl } from "../lib/open";

// Mirrors sync::Status in src-tauri/src/sync.rs.
interface Candidate { id: string; name: string }
interface SyncStatus {
  clientConfigured: boolean;
  linked: boolean;
  outdatedLogin: boolean;
  connecting: boolean;
  account: { username: string; rsiHandle: string | null } | null;
  settings: { enabled: boolean; wallet: boolean; contract: boolean };
  telemetry: {
    state: string;
    detail: string | null;
    port: number | null;
    gameVersion: string | null;
    channel: string | null;
    ship: string | null;
    passphraseSource: "env" | "pasted" | "user.cfg" | "profile" | null;
  };
  player: string;
  queued: number;
  blocked: string | null;
  lastSync: { at: string; ok: boolean; message: string } | null;
  choices: { className: string; name: string; candidates: Candidate[] }[];
  suggestions: { className: string; name: string; model: { id: string; name: string; slug: string } }[];
  unmatched: string[];
  rejected: { name: string; startedAt: string }[];
}

const status = ref<SyncStatus | null>(null);
const error = ref<string | null>(null);
const busy = ref(false);
let unlisten: UnlistenFn | null = null;

async function call(cmd: string, args?: Record<string, unknown>) {
  busy.value = true;
  error.value = null;
  try {
    status.value = await invoke<SyncStatus>(cmd, args);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}

function setToggle(key: "enabled" | "wallet" | "contract", value: boolean) {
  if (!status.value) return;
  call("sync_set_settings", { toggles: { ...status.value.settings, [key]: value } });
}

const game = computed(() => {
  const t = status.value?.telemetry;
  if (!t) return { text: "", ok: false };
  const build = [t.channel?.toUpperCase(), t.gameVersion].filter(Boolean).join(" ");
  switch (t.state) {
    case "connected":
      return { ok: true, text: `Reading telemetry${build ? ` · ${build}` : ""}${t.ship ? ` · flying ${t.ship}` : ""}` };
    case "not-enabled":
      return { ok: false, text: `Star Citizen is running${build ? ` (${build})` : ""}, but telemetry is off.` };
    case "passphrase":
      return { ok: false, text: `Star Citizen is running${build ? ` (${build})` : ""}, but ${t.detail ?? "the telemetry passphrase is missing"}.` };
    case "error":
      return { ok: false, text: `Telemetry stopped: ${t.detail ?? "unknown error"}` };
    default:
      return { ok: false, text: "Star Citizen is not running." };
  }
});

// The game's telemetry passphrase (Options → Game Telemetry), pasted by the player.
const showPassphrase = ref(false);
const passphrase = ref("");
const passphraseError = ref<string | null>(null);
const SOURCES: Record<string, string> = {
  env: "from FY_OVERLAY_TELEMETRY_PASSPHRASE",
  pasted: "pasted here",
  "user.cfg": "from user.cfg",
  profile: "read from the game's profile",
};
const passphraseSource = computed(() => {
  const s = status.value?.telemetry.passphraseSource;
  return s ? SOURCES[s] : null;
});
async function savePassphrase(value: string | null) {
  passphraseError.value = null;
  try {
    await invoke("telemetry_set_passphrase", { passphrase: value });
    passphrase.value = "";
    showPassphrase.value = false;
  } catch (e) {
    passphraseError.value = String(e);
  }
}

const lastSync = computed(() => {
  const l = status.value?.lastSync;
  return l ? `${new Date(l.at).toLocaleTimeString()} · ${l.message}` : null;
});

onMounted(async () => {
  unlisten = await listen<SyncStatus>("sync-status", (e) => (status.value = e.payload));
  status.value = await invoke<SyncStatus>("sync_status");
});
onUnmounted(() => unlisten?.());
</script>

<template>
  <section v-if="status" class="sync">
    <h2 class="sync__title">Fleetyards sync</h2>

    <div class="sync__block">
      <div class="label">Account</div>
      <template v-if="status.linked">
        <p>
          <FaIcon :icon="faCircleCheck" class="ok" />
          Connected<template v-if="status.account"> as <b>{{ status.account.username }}</b>
            <template v-if="status.account.rsiHandle"> (RSI handle {{ status.account.rsiHandle }})</template></template>
          <template v-else> (Fleetyards not reachable right now)</template>
        </p>
        <template v-if="status.outdatedLogin">
          <p class="sub">Squads and adding ships to your hangar need new permissions. Flights waiting for their upload are kept.</p>
          <button class="btn btn--xs" :disabled="busy || status.connecting" @click="call('sync_connect')">
            <FaIcon :icon="faLink" /> {{ status.connecting ? "Waiting for the browser…" : "Update permissions" }}
          </button>
        </template>
        <button class="btn btn--xs" :disabled="busy || status.connecting" @click="call('sync_disconnect')"><FaIcon :icon="faLinkSlash" /> Disconnect</button>
      </template>
      <template v-else>
        <p class="sub">
          Connect your Fleetyards account to log your flights on your hangar ships and keep track of where you left them.
          Only what's switched on below is sent.
        </p>
        <button class="btn btn--xs" :disabled="busy || status.connecting || !status.clientConfigured" @click="call('sync_connect')">
          <FaIcon :icon="faLink" /> {{ status.connecting ? "Waiting for the browser…" : "Connect Fleetyards" }}
        </button>
        <p v-if="!status.clientConfigured" class="sub">This build has no Fleetyards OAuth client yet.</p>
      </template>
    </div>

    <div class="sync__block">
      <div class="label">Game</div>
      <p><FaIcon :icon="game.ok ? faCircleCheck : faCircleExclamation" :class="game.ok ? 'ok' : 'dim'" /> {{ game.text }}</p>
      <button class="btn btn--xs" @click="invoke('telemetry_open_dashboard')">Telemetry dashboard</button>
      <button class="btn btn--xs" @click="showPassphrase = !showPassphrase">Passphrase…</button>
      <p v-if="status.telemetry.state === 'not-enabled'" class="sub">
        Open the in-game console and enter <code>server.game.telemetry.enabled 1</code>.
      </p>
      <form v-if="showPassphrase || status.telemetry.state === 'passphrase'" class="pass" @submit.prevent="savePassphrase(passphrase)">
        <p class="sub">
          In game: Options → Game Telemetry → Passphrase. Copy it and paste it here.
          <template v-if="passphraseSource"> Current passphrase: {{ passphraseSource }}.</template>
        </p>
        <div class="pass__row">
          <input v-model="passphrase" class="pass__input" type="password" autocomplete="off" spellcheck="false" placeholder="Paste the passphrase" />
          <button class="btn btn--xs" type="submit" :disabled="!passphrase.trim()">Save</button>
          <button v-if="status.telemetry.passphraseSource === 'pasted'" class="btn btn--xs" type="button" @click="savePassphrase(null)">Forget</button>
        </div>
        <p v-if="passphraseError" class="warn">{{ passphraseError }}</p>
      </form>
    </div>

    <div class="sync__block">
      <div class="label">What is synced</div>
      <label class="check">
        <input type="checkbox" :checked="status.settings.enabled" :disabled="busy" @change="setToggle('enabled', ($event.target as HTMLInputElement).checked)" />
        Flights and where ships were left <span class="sub">(private log entries and ship location)</span>
      </label>
      <label class="check">
        <input type="checkbox" :checked="status.settings.wallet" :disabled="busy" @change="setToggle('wallet', ($event.target as HTMLInputElement).checked)" />
        aUEC balance <span class="sub">(private)</span>
      </label>
      <label class="check">
        <input type="checkbox" :checked="status.settings.contract" :disabled="busy" @change="setToggle('contract', ($event.target as HTMLInputElement).checked)" />
        Tracked contract <span class="sub">(private)</span>
      </label>
      <p class="sub">Never synced: live flight data, health, weapons, crime stat, performance, shard, your in-game name. While you are in a squad, it sees your live status unless you switch that off in the squad panel.</p>
    </div>

    <div v-if="status.linked" class="sync__block">
      <div class="label">Status</div>
      <p v-if="status.blocked" class="warn">{{ status.blocked }}</p>
      <p>{{ status.queued }} flight{{ status.queued === 1 ? "" : "s" }} waiting<template v-if="lastSync"> · last sync {{ lastSync }}</template></p>
      <p v-if="status.lastSync && !status.lastSync.ok" class="warn">{{ status.lastSync.message }}</p>
      <button class="btn btn--xs" :disabled="busy || !status.settings.enabled" @click="call('sync_now')"><FaIcon :icon="faArrowsRotate" /> Sync now</button>
    </div>

    <div v-if="status.choices.length" class="sync__block">
      <div class="label">Which ship did you fly?</div>
      <div v-for="c in status.choices" :key="c.className" class="sync__row">
        <span>{{ c.name }}</span>
        <button v-for="v in c.candidates" :key="v.id" class="btn btn--xs" :disabled="busy" @click="call('sync_choose_vehicle', { className: c.className, vehicleId: v.id })">
          {{ v.name }}
        </button>
      </div>
    </div>

    <div v-if="status.suggestions.length" class="sync__block">
      <div class="label">Flown in game, not in your hangar</div>
      <div v-for="s in status.suggestions" :key="s.className" class="sync__row">
        <span>{{ s.model.name }}</span>
        <button class="btn btn--xs" :disabled="busy" @click="call('sync_add_vehicle', { className: s.className })">Add as in-game ship</button>
        <button class="btn btn--xs btn--bare" :disabled="busy" @click="call('sync_dismiss', { className: s.className })">Don't ask again</button>
      </div>
    </div>

    <div v-if="status.rejected.length" class="sync__block">
      <p class="warn">Fleetyards could not store these flights, so they won't be sent again:</p>
      <p v-for="r in status.rejected" :key="r.startedAt" class="sub">{{ r.name }} · {{ new Date(r.startedAt).toLocaleString() }}</p>
    </div>

    <div v-if="status.unmatched.length" class="sync__block">
      <div class="label">Not known to Fleetyards yet</div>
      <p class="sub">{{ status.unmatched.join(", ") }}</p>
    </div>

    <p v-if="error" class="warn">{{ error }}</p>
    <p class="sub">
      <a href="#" @click.prevent="openUrl('https://github.com/fleetyards/fleetyards/issues/6631')">How game sync works</a>
    </p>
  </section>
  <p v-else class="state">Loading…</p>
</template>

<style scoped>
.sync {
  flex: 1;
  padding: 4px 18px 12px;
  overflow-y: auto;
  height: 100%;
}
.sync__title {
  font-family: var(--orbitron);
  font-size: 15px;
  color: var(--color-lifted);
  margin: 8px 0 4px;
}
.sync__block {
  border-top: 1px solid var(--color-edge-faint);
  padding: 10px 0;
  display: grid;
  gap: 6px;
  justify-items: start;
}
.sync__block p {
  margin: 0;
}
.pass {
  margin-top: 6px;
}
.pass__row {
  display: flex;
  gap: 6px;
  align-items: center;
}
.pass__input {
  flex: 1;
  min-width: 0;
  font: inherit;
  font-size: 0.8125rem;
  padding: 3px 8px;
  border-radius: var(--radius-control);
  border: 1px solid var(--color-edge);
  background: rgb(0 0 0 / 0.5);
  color: var(--color-lifted);
}
.pass__input:focus {
  outline: none;
  border-color: var(--color-primary);
}
.sync__row {
  display: flex;
  gap: 8px;
  align-items: center;
  flex-wrap: wrap;
}
.ok {
  color: var(--color-success);
}
.dim {
  color: var(--color-text-dim);
}
.warn {
  color: var(--color-warning);
}
code {
  color: var(--color-lifted);
  user-select: all;
}
a {
  color: var(--color-primary-tint);
}
</style>
