<script setup lang="ts">
import { computed } from "vue";
import { faArrowsRotate, faCircleCheck, faCircleExclamation, faLink, faLinkSlash } from "@fortawesome/free-solid-svg-icons";
import FaIcon from "./FaIcon.vue";
import SettingRow from "./SettingRow.vue";
import { openUrl } from "../lib/open";
import { useSync } from "../lib/sync";

const emit = defineEmits<{ openGame: [] }>();
const { status, error, busy, call, game } = useSync();

function setToggle(key: "enabled" | "wallet" | "contract" | "blueprints" | "enemies", value: boolean) {
  if (!status.value) return;
  call("sync_set_settings", { toggles: { ...status.value.settings, [key]: value } });
}

const lastSync = computed(() => {
  const l = status.value?.lastSync;
  return l ? `${new Date(l.at).toLocaleTimeString()} · ${l.message}` : null;
});

const blueprintSync = computed(() => {
  const b = status.value?.blueprintSync;
  return b ? `${new Date(b.at).toLocaleTimeString()} · ${b.message}` : null;
});
</script>

<template>
  <section v-if="status">
    <div v-if="status.linked" class="account">
      <FaIcon :icon="faCircleCheck" class="ok" />
      <div class="account__text">
        <div class="account__name">{{ status.account?.username ?? "Connected" }}</div>
        <div class="sub">
          <template v-if="!status.account">Fleetyards can't be reached right now</template>
          <template v-else-if="status.account.rsiHandle">RSI handle {{ status.account.rsiHandle }}</template>
          <template v-else>Connected to Fleetyards</template>
        </div>
      </div>
      <button class="btn btn--xs" :disabled="busy || status.connecting" @click="call('sync_disconnect')"><FaIcon :icon="faLinkSlash" /> Disconnect</button>
    </div>
    <div v-else class="account account--new">
      <div class="account__text">
        <div class="account__name">Connect your Fleetyards account</div>
        <div class="sub">
          Your flights land in the log of your hangar ships, Fleetyards knows where you left them, and you can fly with a squad. Only what's switched on
          below is sent.
        </div>
        <div v-if="!status.clientConfigured" class="sub">This build has no Fleetyards OAuth client yet.</div>
      </div>
      <button class="btn" :disabled="busy || status.connecting || !status.clientConfigured" @click="call('sync_connect')">
        <FaIcon :icon="faLink" /> {{ status.connecting ? "Waiting for the browser…" : "Connect Fleetyards" }}
      </button>
    </div>
    <p v-if="error" class="warn" role="alert">{{ error }}</p>

    <div v-if="status.outdatedLogin" class="banner banner--warn">
      <span>Your markers, your kill-on-sight list, squads and adding ships to your hangar need permissions this login doesn't have yet. Flights waiting for their upload are kept.</span>
      <button class="btn btn--xs" :disabled="busy || status.connecting" @click="call('sync_connect')">
        {{ status.connecting ? "Waiting for the browser…" : "Update permissions" }}
      </button>
    </div>

    <div v-if="status.choices.length">
      <h2>Which ship did you fly?</h2>
      <TransitionGroup name="list" appear>
        <div v-for="c in status.choices" :key="c.className" class="sync__row">
          <span>{{ c.name }}</span>
          <button v-for="v in c.candidates" :key="v.id" class="btn btn--xs" :disabled="busy" @click="call('sync_choose_vehicle', { className: c.className, vehicleId: v.id })">
            {{ v.name }}
          </button>
        </div>
      </TransitionGroup>
    </div>

    <div v-if="status.blueprintChoices.length">
      <h2>Which blueprint did you receive?</h2>
      <TransitionGroup name="list" appear>
        <div v-for="c in status.blueprintChoices" :key="c.name" class="sync__row">
          <span>{{ c.name }}</span>
          <button
            v-for="o in c.options"
            :key="o.slug"
            class="btn btn--xs"
            :disabled="busy"
            :title="o.name"
            @click="call('sync_choose_blueprint', { name: c.name, slugs: [o.slug] })"
          >
            {{ o.slug }}{{ o.owned ? " (in your hangar)" : "" }}
          </button>
          <button class="btn btn--xs" :disabled="busy" @click="call('sync_choose_blueprint', { name: c.name, slugs: c.options.filter((o) => !o.owned).map((o) => o.slug) })">
            All of them
          </button>
          <button class="btn btn--xs btn--bare" :disabled="busy" @click="call('sync_choose_blueprint', { name: c.name, slugs: [] })">None</button>
        </div>
      </TransitionGroup>
    </div>

    <div v-if="status.suggestions.length">
      <h2>Flown in game, not in your hangar</h2>
      <TransitionGroup name="list" appear>
        <div v-for="s in status.suggestions" :key="s.className" class="sync__row">
          <span>{{ s.model.name }}</span>
          <button class="btn btn--xs" :disabled="busy" @click="call('sync_add_vehicle', { className: s.className })">Add as in-game ship</button>
          <button class="btn btn--xs btn--bare" :disabled="busy" @click="call('sync_dismiss', { className: s.className })">Don't ask again</button>
        </div>
      </TransitionGroup>
    </div>

    <div v-if="status.rejected.length">
      <p class="warn">Fleetyards could not store these flights, so they won't be sent again:</p>
      <p v-for="r in status.rejected" :key="r.startedAt" class="sub">{{ r.name }} · {{ new Date(r.startedAt).toLocaleString() }}</p>
    </div>

    <div v-if="status.unmatched.length">
      <h2>Not known to Fleetyards yet</h2>
      <p class="sub">{{ status.unmatched.join(", ") }}</p>
    </div>

    <h2>What is synced</h2>
    <SettingRow title="Flights and where you left your ships" hint="Private log entries and the ship's location" :on="status.settings.enabled" :disabled="busy" @change="setToggle('enabled', $event)" />
    <SettingRow
      title="aUEC balance"
      hint="Optional, off by default. Shows your balance in the metrics on your own hangar page. Only you see it."
      :on="status.settings.wallet"
      :disabled="busy"
      @change="setToggle('wallet', $event)"
    />
    <SettingRow
      title="Tracked contract"
      hint="Optional, off by default. Shows the contract you track and its progress in the metrics on your own hangar page. Only you see it."
      :on="status.settings.contract"
      :disabled="busy"
      @change="setToggle('contract', $event)"
    />
    <SettingRow
      title="Received blueprints"
      hint="Reads Star Citizen's game logs on this computer and adds the blueprints you received on LIVE to your hangar. Only the blueprint names are sent."
      :on="status.settings.blueprints"
      :disabled="busy"
      @change="setToggle('blueprints', $event)"
    />
    <SettingRow
      title="Kill-on-sight list"
      hint="Keeps the players and your notes in your Fleetyards account, so you have them on every computer. Only you see it."
      :on="status.settings.enemies"
      :disabled="busy"
      @change="setToggle('enemies', $event)"
    />
    <p class="sub never">
      Always synced: your markers with their exact position, so you have them on every computer and on the website's star map. Only you see them, and
      those you share one with.
    </p>
    <p class="sub never">
      Never synced: live flight data, health, weapons, crime stat, performance, shard, your in-game name. While you are in a squad, it sees your live
      status unless you switch that off on the squad page.
      <a href="#" @click.prevent="openUrl('https://github.com/fleetyards/fleetyards/issues/6631')">How game sync works</a>
    </p>

    <div v-if="status.linked">
      <h2>Status</h2>
      <p v-if="status.blocked" class="warn">{{ status.blocked }}</p>
      <p>{{ status.queued }} flight{{ status.queued === 1 ? "" : "s" }} waiting<template v-if="lastSync"> · last sync {{ lastSync }}</template></p>
      <p v-if="status.lastSync && !status.lastSync.ok" class="warn">{{ status.lastSync.message }}</p>
      <p v-if="status.settings.blueprints && blueprintSync" :class="{ warn: !status.blueprintSync?.ok }">Blueprints · {{ blueprintSync }}</p>
      <button class="btn btn--xs" :disabled="busy || !status.settings.enabled" @click="call('sync_now')"><FaIcon :icon="faArrowsRotate" /> Sync now</button>
    </div>

    <h2>Star Citizen</h2>
    <p>
      <FaIcon :icon="game.ok ? faCircleCheck : faCircleExclamation" :class="game.ok ? 'ok' : 'dim'" /> {{ game.text }}
      <a v-if="game.problem" href="#" @click.prevent="emit('openGame')">Set up the connection</a>
    </p>
  </section>
  <p v-else class="state waiting">Loading…</p>
</template>

<style scoped>
p { margin: 6px 0; }
.account { display: flex; align-items: center; gap: 16px; padding: 16px 20px; background: var(--color-field); border: 1px solid var(--color-edge-soft); border-radius: 10px; }
.account--new { border-color: var(--color-primary); background: color-mix(in srgb, var(--color-primary) 12%, transparent); }
.account__text { flex: 1; min-width: 0; }
.account__name { font-size: 1.125rem; color: var(--color-lifted); }
.account > .fa-icon { font-size: 20px; }
.never { margin-top: 10px; max-width: 78ch; }
.sync__row { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; padding: 5px 0; }
.sync__row > span { margin-right: auto; }
.ok { color: var(--color-success); }
.dim { color: var(--color-text-dim); }
</style>
