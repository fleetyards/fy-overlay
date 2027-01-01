<script setup lang="ts">
// The map, a page of the main window or a window of its own: a system's places from Fleetyards with the player, the squad
// and the markers on it. The game only names where somebody is, so a pin
// stands at that place, not at the exact spot. It keeps the default look.
import { computed, onMounted, onUnmounted, ref, shallowRef, useTemplateRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { faArrowUpRightFromSquare, faCircleUser, faExpand, faLocationCrosshairs, faLocationDot, faThumbtack, faUsers } from "@fortawesome/free-solid-svg-icons";
import DuotoneGlyph from "./components/DuotoneGlyph.vue";
import FaIcon from "./components/FaIcon.vue";
import LoadingCubes from "./components/LoadingCubes.vue";
import StarmapView, { type Line, type Pin } from "./components/StarmapView.vue";
import logo from "./assets/logo.png";
import { kindOf as beaconKind, placeName, useBeacons, type Beacon } from "./lib/beacons";
import { OTHER_PLACE_GLYPH, PLACE_GLYPHS } from "./lib/glyphs";
import { popOut, useEvent, useLive } from "./lib/live";
import { distance, FEW, kindOf, nearestFirst, useMarkers, type Marker } from "./lib/markers";
import { memberView, type SquadStatus } from "./lib/squad";
import { along, buildStarmap, findPlace, gap, kindTitle, locate, SYSTEMS, systemOf, type ApiPlace, type Here, type Item, type Starmap, type Vec3 } from "./lib/starmap";

const props = defineProps<{ /** In the main window. */ page?: boolean }>();

const GREEN = "#5cb85c";
const BLUE = "#92bce0";
const GOLD = "#d4af37";
const ORANGE = "#fa6800";

const system = ref(localStorage.getItem("map-system") ?? "stanton");
if (!SYSTEMS.some((s) => s.id === system.value)) system.value = "stanton";
const map = shallowRef<Starmap | null>(null);
const problem = ref<string | null>(null);
const live = useLive<Here>("map", "map-here", "map_here");
const here = computed<Here>(() => live.value ?? { connected: false, path: [], jump: null });
const squad = shallowRef<SquadStatus | null>(null);
const { status: marks, markers, theirs, error, guide } = useMarkers();
// Those of others in the squad's colour.
// The one guided to comes first, as only so many fit at a place.
const allMarkers = computed(() => {
  const all = [...markers.value.map((m) => ({ ...m, from: null })), ...nearestFirst(theirs.value)];
  return all.sort((a, b) => Number(b.id === marks.value?.guiding) - Number(a.id === marks.value?.guiding));
});
const { status: beaconStatus, error: beaconError, busy, respond } = useBeacons();
const follow = ref(localStorage.getItem("map-follow") !== "0");
const onTop = ref(false);
const selected = shallowRef<Item | null>(null);
const query = ref("");
const now = ref(Date.now());
const view = useTemplateRef("view");
const systemName = computed(() => SYSTEMS.find((s) => s.id === system.value)!.name);

// ---- The system -------------------------------------------------------------

let request = 0;
async function load() {
  const mine = ++request;
  problem.value = null;
  selected.value = null;
  map.value = null;
  try {
    const { places } = JSON.parse(await invoke<string>("map_places", { system: system.value })) as { places: ApiPlace[] };
    if (mine === request) map.value = buildStarmap(places);
  } catch (e) {
    if (mine === request) problem.value = String(e);
  }
}
watch(system, (s) => {
  localStorage.setItem("map-system", s);
  load();
});
function show(s: string) {
  if (s !== mySystem.value) follow.value = false;
  system.value = s;
}

// ---- The player -------------------------------------------------------------

const mySystem = computed(() => systemOf(here.value.path));
const myItem = computed(() => (map.value && mySystem.value === system.value ? locate(map.value, here.value.path) : null));
const goal = computed(() => {
  const to = here.value.jump?.destination;
  return map.value && to && mySystem.value === system.value ? findPlace(map.value, [to.displayName]) : null;
});
// Where the jump began: under way, the game only says "Stanton".
const origin = shallowRef<{ system: string; pos: Vec3 } | null>(null);
// The game may stop naming the place a moment before the jump; after that, the
// player is somewhere in space, and the next jump begins there.
const LEAVING_MS = 20_000;
let leaving = 0;
watch([myItem, () => here.value.jump], ([item, jump]) => {
  window.clearTimeout(leaving);
  if (jump) return;
  if (item) origin.value = { system: system.value, pos: item.pos };
  else if (map.value && mySystem.value === system.value) leaving = window.setTimeout(() => (origin.value = null), LEAVING_MS);
});
onUnmounted(() => window.clearTimeout(leaving));

const me = computed<{ pos: Vec3; about: boolean } | null>(() => {
  const jump = here.value.jump;
  if (jump && goal.value) {
    const from = origin.value?.system === system.value ? origin.value.pos : null;
    return from && jump.remainingM !== null ? { pos: along(from, goal.value.pos, jump.remainingM), about: true } : null;
  }
  return myItem.value && { pos: myItem.value.pos, about: false };
});

const where = computed(() => {
  if (!here.value.connected) return "The game isn't connected";
  const jump = here.value.jump;
  if (jump) return `Jumping to ${jump.destination?.displayName || "an unknown destination"}${jump.remainingM !== null ? ` · ${distance(jump.remainingM)} left` : ""}`;
  const names = here.value.path.map((p) => p.displayName).filter(Boolean);
  if (!names.length) return "The game doesn't say where you are";
  if (mySystem.value === system.value && map.value && !myItem.value) return `Somewhere in space in ${systemName.value}`;
  return names.at(-1)!;
});

// The map goes along with the player, into another system too.
watch([follow, mySystem], () => {
  localStorage.setItem("map-follow", follow.value ? "1" : "0");
  if (follow.value && mySystem.value) system.value = mySystem.value;
});
watch([follow, () => myItem.value?.id, () => goal.value?.id, view], () => {
  if (follow.value && view.value) goToMe();
}, { flush: "post" });
function goToMe() {
  if (goal.value) view.value?.flyHome();
  else if (myItem.value) view.value?.flyTo(myItem.value);
}

// ---- What is on the map -----------------------------------------------------

/** In space where it is; on the ground at the place it was marked at, since planets turn. */
function markerAt(m: Marker): { pos: Vec3; exact: boolean } | null {
  if (!map.value || m.spot.system !== system.value) return null;
  if (!m.spot.body) return { pos: m.spot.pos, exact: true };
  const names = (m.near ?? "").split(" · ").reverse();
  const at = findPlace(map.value, names);
  if (at && at.role !== "star") return { pos: at.pos, exact: false };
  const body = map.value.items.filter((i) => i.role === "planet" || i.role === "moon").sort((a, b) => gap(a.pos, m.spot.pos) - gap(b.pos, m.spot.pos))[0];
  return body ? { pos: body.pos, exact: false } : null;
}

const mates = computed(() => {
  const s = squad.value;
  if (!s?.squad) return [];
  return s.squad.members
    .filter((m) => m.id !== s.me)
    .map((m) => {
      const v = memberView(m, now.value, s.shard);
      const path = v.quiet ? null : m.status?.location;
      const steps = path ? (path.hierarchy?.length ? path.hierarchy : [path]) : null;
      return { ...v, system: systemOf(steps), item: map.value && systemOf(steps) === system.value ? locate(map.value, steps) : null };
    });
});

/** Open beacons with their system, and where they are on this map. */
const beacons = computed(() =>
  (beaconStatus.value?.beacons ?? [])
    .filter((b) => new Date(b.expiresAt).getTime() > now.value)
    .map((b) => {
      const path = b.place?.hierarchy?.length ? b.place.hierarchy : b.place ? [b.place] : null;
      return { ...b, system: systemOf(path), item: map.value && systemOf(path) === system.value ? locate(map.value, path) : null };
    }),
);
const open = (b: Beacon) => !b.helping && !b.declined && b.helperCount < b.helpersWanted;

const pins = computed<Pin[]>(() => {
  const list: Pin[] = [];
  if (me.value) list.push({ id: "me", pos: me.value.pos, label: "You", icon: faCircleUser, color: GREEN, faint: me.value.about });
  const places = new Map<Item, string[]>();
  for (const m of mates.value) if (m.item) places.set(m.item, [...(places.get(m.item) ?? []), m.name]);
  for (const [item, names] of places)
    list.push({ id: `squad:${item.id}`, pos: item.pos, label: names.length > 3 ? `${names.slice(0, 2).join(", ")} +${names.length - 2}` : names.join(", "), icon: faUsers, color: BLUE });
  for (const m of allMarkers.value) {
    const at = markerAt(m);
    if (at) list.push({ id: `marker:${m.id}`, pos: at.pos, label: m.name, icon: kindOf(m.kind).icon, color: m.from ? BLUE : GOLD, faint: !at.exact, crowd: true });
  }
  for (const b of beacons.value) if (b.item) list.push({ id: `beacon:${b.item.id}:${b.id}`, pos: b.item.pos, label: `${b.user.username} ${beaconKind(b.kind).needs}`, icon: beaconKind(b.kind).icon, color: ORANGE });
  return list;
});

const lines = computed<Line[]>(() => {
  const list: Line[] = [];
  if (me.value && goal.value) list.push({ from: me.value.pos, to: goal.value.pos, color: GREEN });
  const target = allMarkers.value.find((m) => m.id === marks.value?.guiding);
  const at = target && markerAt(target);
  if (me.value && at && gap(me.value.pos, at.pos) > 1) list.push({ from: me.value.pos, to: at.pos, color: GOLD });
  return list;
});

const inSystem = computed(() => allMarkers.value.filter((m) => m.spot.system === system.value));
const everything = ref(false);
/** The player's own, and a few of the others. */
const listed = computed(() => (everything.value ? inSystem.value : inSystem.value.filter((m, i, all) => !m.from || all.slice(0, i).filter((x) => x.from).length < FEW)));
function goToPin(id: string) {
  const [kind, key] = id.split(/:(.*)/s);
  if (kind === "marker") {
    const m = allMarkers.value.find((x) => x.id === key);
    if (m) goToMarker(m);
  } else {
    const item = kind === "me" ? myItem.value : kind === "beacon" ? beacons.value.find((b) => key.endsWith(b.id))?.item : map.value?.byId.get(key);
    if (item) go(item);
  }
}
function goToMarker(m: Marker) {
  const at = markerAt(m);
  const item = at && map.value?.items.find((i) => gap(i.pos, at.pos) < 1);
  if (item) go(item);
  else if (at) (follow.value = false), view.value?.flyToPoint(at.pos);
}

// ---- Finding places ---------------------------------------------------------

const found = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (q.length < 2 || !map.value) return [];
  const hits = map.value.items.filter((i) => i.name.toLowerCase().includes(q));
  return hits.sort((a, b) => Number(b.name.toLowerCase().startsWith(q)) - Number(a.name.toLowerCase().startsWith(q))).slice(0, 8);
});
function go(item: Item) {
  follow.value = false;
  query.value = "";
  selected.value = item;
  view.value?.flyTo(item);
}
const away = computed(() => (selected.value && me.value ? gap(me.value.pos, selected.value.pos) : null));

function key(e: KeyboardEvent) {
  if (e.key !== "Escape") return;
  if (query.value) query.value = "";
  // One step out: from the place to its planet, to the star.
  else if (selected.value?.body) go(selected.value.body);
  else selected.value = null;
}
async function toggleTop() {
  onTop.value = !onTop.value;
  await getCurrentWindow().setAlwaysOnTop(onTop.value);
}

const moveError = ref<string | null>(null);
async function moveOut() {
  moveError.value = null;
  try {
    await popOut("map");
  } catch (e) {
    moveError.value = String(e);
  }
}

useEvent<SquadStatus>("squad-status", (s) => (squad.value = s));
const clock = window.setInterval(() => (now.value = Date.now()), 2000);
onMounted(async () => {
  if (!props.page) document.documentElement.classList.add("map-window");
  window.addEventListener("keydown", key);
  load();
  squad.value = await invoke<SquadStatus>("squad_status");
});
onUnmounted(() => {
  clearInterval(clock);
  window.removeEventListener("keydown", key);
});
</script>

<template>
  <div class="map" data-colour="fleetyards" data-lettering="standard">
    <header class="map__head">
      <img v-if="!page" :src="logo" alt="" />
      <h1>Map</h1>
      <div class="map__systems" role="group" aria-label="System">
        <button v-for="s in SYSTEMS" :key="s.id" class="btn btn--xs" :class="{ active: system === s.id }" :aria-pressed="system === s.id" @click="show(s.id)">{{ s.name }}</button>
      </div>
      <span class="map__where" role="status"><i :class="{ on: here.connected }" />{{ where }}</span>
      <button class="btn btn--xs" :class="{ active: follow }" :aria-pressed="follow" title="Keep the map on you" @click="follow = !follow"><FaIcon :icon="faLocationCrosshairs" /> Follow me</button>
      <button class="btn btn--xs" title="Show the whole system" aria-label="Show the whole system" @click="(follow = false), view?.flyHome()"><FaIcon :icon="faExpand" /></button>
      <button v-if="page" class="btn btn--xs" title="Open in a window of its own, for a second screen" aria-label="Open in a window of its own" @click="moveOut"><FaIcon :icon="faArrowUpRightFromSquare" /></button>
      <button v-else class="btn btn--xs" :class="{ active: onTop }" :aria-pressed="onTop" title="Always on top" aria-label="Always on top" @click="toggleTop"><FaIcon :icon="faThumbtack" /></button>
    </header>

    <component :is="page ? 'div' : 'main'" class="map__body">
      <StarmapView v-if="map" ref="view" :map="map" :pins="pins" :lines="lines" :selected="selected?.id ?? null" :name="systemName" :covered="260" @select="selected = $event" @pin="goToPin" />
      <p v-else-if="problem" class="map__note">{{ problem }} <button class="btn btn--xs" @click="load">Try again</button></p>
      <LoadingCubes v-else>Loading the map…</LoadingCubes>

      <aside class="side">
        <p v-if="moveError" class="card warn" role="alert">{{ moveError }}</p>
        <form class="find" role="search" @submit.prevent="found[0] && go(found[0])">
          <input v-model="query" class="text" placeholder="Find a place" aria-label="Find a place" spellcheck="false" autocomplete="off" />
          <ul v-if="query.trim().length > 1" class="arrive">
            <li v-for="i in found" :key="i.id">
              <button type="button" @click="go(i)"><DuotoneGlyph :glyph="PLACE_GLYPHS[i.kind] ?? OTHER_PLACE_GLYPH" class="find__icon" /><b>{{ i.name }}</b><small>{{ [kindTitle(i.kind), i.body?.name].filter(Boolean).join(" · ") }}</small></button>
            </li>
            <li v-if="!found.length" class="find__none">Nothing in {{ systemName }} has that name.</li>
          </ul>
        </form>

        <section v-if="selected" class="card">
          <h2>{{ selected.name }}</h2>
          <p>{{ [kindTitle(selected.kind), selected.body && `${selected.role === "place" ? "near" : "around"} ${selected.body.name}`].filter(Boolean).join(" ") }}</p>
          <p v-if="away !== null && away > 1000">{{ distance(away) }} from you</p>
          <button class="btn btn--xs" @click="go(selected)">Zoom in</button>
        </section>

        <section v-if="beacons.length" class="card">
          <h2>Beacons</h2>
          <TransitionGroup name="list" appear>
            <div v-for="b in beacons" :key="b.id" class="line line--marker">
              <button class="line" :disabled="!b.item && (!b.system || b.system === system)" @click="b.item ? go(b.item) : b.system && show(b.system)">
                <span><FaIcon :icon="beaconKind(b.kind).icon" class="orange" /> {{ b.user.username }} {{ beaconKind(b.kind).needs }}</span><small>{{ placeName(b.place) ?? "Place not shared" }}</small>
              </button>
              <small v-if="b.helping">Going</small>
              <button v-else-if="open(b)" class="btn btn--xs" :disabled="busy" title="I'm on my way" :aria-label="`On my way to ${b.user.username}`" @click="respond(b.id)">Go</button>
            </div>
          </TransitionGroup>
          <p v-if="beaconError" class="warn" role="alert">{{ beaconError }}</p>
        </section>

        <section v-if="mates.length" class="card">
          <h2>Squad</h2>
          <TransitionGroup name="list" appear>
            <button v-for="m in mates" :key="m.id" class="line" :disabled="!m.item && (!m.system || m.system === system)" @click="m.item ? go(m.item) : m.system && show(m.system)">
              <span>{{ m.name }}</span><small>{{ m.jump ? `Jumping to ${m.jump.to ?? "?"}` : m.quiet ? m.state.text : (m.place ?? "Not shared") }}</small>
            </button>
          </TransitionGroup>
        </section>

        <section v-if="inSystem.length" class="card">
          <h2>Markers</h2>
          <TransitionGroup name="list" appear>
            <div v-for="m in listed" :key="m.id" class="line line--marker">
              <button class="line" @click="goToMarker(m)">
                <span><FaIcon :icon="kindOf(m.kind).icon" :class="m.from ? 'blue' : 'gold'" /> {{ m.name }}</span><small v-if="m.from || (m.near && m.near !== m.name)">{{ [m.from && `from ${m.from}`, m.near !== m.name && m.near].filter(Boolean).join(" · ") }}</small>
              </button>
              <button class="btn btn--xs" :class="{ active: marks?.guiding === m.id }" :aria-pressed="marks?.guiding === m.id" :title="marks?.guiding === m.id ? 'Stop guiding' : 'Guide me there in the HUD'" :aria-label="`Guide me to ${m.name}`" @click="guide(marks?.guiding === m.id ? null : m.id)">
                <FaIcon :icon="faLocationDot" />
              </button>
            </div>
          </TransitionGroup>
          <button v-if="listed.length < inSystem.length || everything" class="btn btn--xs" :aria-expanded="everything" @click="everything = !everything">{{ everything ? "Show fewer" : `Show all ${inSystem.length}` }}</button>
          <p v-if="error" class="warn" role="alert">{{ error }}</p>
        </section>
      </aside>
    </component>
  </div>
</template>

<style>
.map-window body { background: #0c0e11; }
</style>
<style scoped>
.map { display: flex; flex-direction: column; height: 100%; color: var(--color-text); background: radial-gradient(ellipse at 50% 45%, #171c22, #0a0c0f 75%); }
.map__head { display: flex; align-items: center; gap: 10px; padding: 9px 14px; background: var(--color-gray-black); border-bottom: 1px solid var(--color-edge-faint); }
.map__head img { width: 26px; height: 26px; }
.map__head h1 { margin: 0; font-family: var(--display); font-size: 1rem; font-weight: 600; color: var(--color-lifted); }
.map__systems { display: flex; gap: 4px; margin-left: 8px; }
.map__where { flex: 1; min-width: 0; overflow: hidden; font-size: 0.8125rem; text-overflow: ellipsis; white-space: nowrap; }
.map__where i { display: inline-block; width: 8px; height: 8px; margin: 0 7px 0 4px; background: var(--color-gray); border-radius: 50%; }
.map__where i.on { background: var(--color-success); }
.map__body { position: relative; display: flex; flex: 1; min-height: 0; border-top: 0; }
.map__note { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; gap: 10px; margin: 0; font-size: 0.875rem; color: var(--color-text-dim); }
.side { position: absolute; top: 12px; left: 12px; bottom: 12px; display: flex; flex-direction: column; gap: 10px; width: 236px; overflow-y: auto; pointer-events: none; }
.side > * { flex: none; pointer-events: auto; }
.find .text { width: 100%; }
.find ul { margin: 4px 0 0; padding: 4px; list-style: none; background: var(--color-field); border: 1px solid var(--color-edge-soft); border-radius: var(--radius-control); }
.find__none { padding: 5px 7px; font-size: 0.8125rem; color: var(--color-text-dim); }
.find li button, .line { display: grid; width: 100%; padding: 4px 7px; font: inherit; font-size: 0.8125rem; line-height: 1.35; text-align: left; color: var(--color-lifted); background: none; border: 0; border-radius: 6px; cursor: pointer; }
.find li button:hover, button.line:hover:not(:disabled) { background: rgb(122 130 136 / 0.16); }
button.line:disabled { cursor: default; }
.find b { font-weight: 600; }
.find li button { grid-template-columns: 20px minmax(0, 1fr); column-gap: 9px; }
.find li button > .find__icon { grid-row: span 2; align-self: center; justify-self: center; overflow: visible; font-size: 18px; color: var(--color-text); }
.find small { grid-column: 2; }
.find li button > *, .line > span, .line > small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
small { font-size: 0.75rem; color: var(--color-text-dim); }
.card { padding: 10px 12px; background: rgb(18 20 23 / 0.95); border: 1px solid var(--color-edge-soft); border-radius: var(--radius-control); }
.card h2 { margin: 0 0 4px; font-size: 0.875rem; font-weight: 600; color: var(--color-lifted); }
.card p { margin: 0 0 6px; font-size: 0.8125rem; color: var(--color-text-dim); }
.card .line { margin: 0 -7px; width: calc(100% + 14px); }
.card .line--marker { display: flex; align-items: center; gap: 4px; padding: 0 7px 0 0; cursor: default; }
.card .line--marker > .line { flex: 1; min-width: 0; margin: 0; }
.gold { color: var(--color-gold); }
.blue { color: #92bce0; }
.orange { color: var(--color-warning); }
</style>
