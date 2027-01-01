<script setup lang="ts">
// The map, a page of the main window or a window of its own: the web app's starmap
// (src/web/frontend/components/Starmap) with the player, the squad and beacons on it. This page
// follows that map's own (index.vue there): what changes in one belongs in the other, and
// scripts/web-shared.mjs tells. Where somebody is, the game only names, so a pin stands at that
// place, not at the exact spot. It keeps the default look.
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, useTemplateRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useQuery } from "@tanstack/vue-query";
import { OrbitControls } from "@tresjs/cientos";
import { TresCanvas } from "@tresjs/core";
import { refDebounced, useDevicePixelRatio, useElementSize, useWindowFocus } from "@vueuse/core";
import { faArrowUpRightFromSquare, faCircleUser, faLocationCrosshairs, faThumbtack, faUsers } from "@fortawesome/free-solid-svg-icons";
import KindIcon from "@/frontend/components/Locations/KindIcon/index.vue";
import { heldAt, isAdrift, isShared, markerIcon, markersAt, peopleAt, starmapMarks, type StarmapMarker } from "@/frontend/components/Starmap/hangar";
import { chainOf, systemScene, systemsScene, toScene, UNIT, type StarmapHover, type StarmapItem, type StarmapScene as Scene, type StarmapVector } from "@/frontend/components/Starmap/layout";
import StarmapPanel from "@/frontend/components/Starmap/Panel.vue";
import { legsInSystem, useStarmapRoute } from "@/frontend/components/Starmap/route";
import StarmapRoutePanel from "@/frontend/components/Starmap/RoutePanel.vue";
import StarmapScene from "@/frontend/components/Starmap/Scene.vue";
import LocationStatsCard from "@/frontend/components/StatsCard/Location/index.vue";
import nyxSky from "@/images/skyboxes/nyx_sky_4k.webp";
import pyroSky from "@/images/skyboxes/pyro_sky_4k.webp";
import stantonNebula from "@/images/skyboxes/stanton_nebula_spherical_2k.webp";
import { ask } from "@/account";
import { addIcons } from "@/icons";
import type { LivePin } from "@/live";
import { getLocationStarmapQueryOptions, LocationKindEnum, MarkerKindEnum, type HangarStarmap, type Location, type LocationJumpPoint, type LocationPerson } from "@/services/fyApi";
import Skybox from "@/shared/components/HoloViewer/Skybox/index.vue";
import { useI18n } from "@/shared/composables/useI18n";
import FaIcon from "./components/FaIcon.vue";
import LoadingCubes from "./components/LoadingCubes.vue";
import MapLines, { type Line } from "./components/MapLines.vue";
import MapLive from "./components/MapLive.vue";
import logo from "./assets/logo.png";
import { kindOf as beaconKind, useBeacons } from "./lib/beacons";
import { useDoubleClick } from "./lib/doubleClick";
import { popOut, useEvent, useLive } from "./lib/live";
import { distance, kindOf, nearestFirst, useMarkers, type Marker } from "./lib/markers";
import { openUrl } from "./lib/open";
import { usePinStack } from "./lib/pinStack";
import { memberView, type SquadStatus } from "./lib/squad";
import { along, findPlace, gap, locate, markerAt, onMap, systemNamed, systemOf, type Here, type Opened } from "./lib/starmap";

const props = defineProps<{ /** In the main window. */ page?: boolean }>();

addIcons();
const { t, toNumber, l } = useI18n();
const saved = (key: string) => localStorage.getItem(`map-${key}`);
const save = (key: string, value: string) => localStorage.setItem(`map-${key}`, value);

// ---- What is open -----------------------------------------------------------

// None: all systems. Older versions kept "stanton".
const last = saved("system") ?? "stanton";
const systemSlug = ref<string | null>(last && !last.includes("-") ? `${last}-system` : last || null);
const focusSlug = ref<string | null>(null);

function navigate(system: string | null, focus: string | null = null) {
  systemSlug.value = system;
  focusSlug.value = system && focus;
}
watch(systemSlug, (s) => save("system", s ?? ""));

const { data: atlas, isLoading: systemsLoading, isError: systemsError, refetch: refetchSystems } = useQuery({
  queryKey: ["systems"],
  queryFn: async () => JSON.parse(await invoke<string>("map_systems")) as { systems: Location[]; jumpPoints: LocationJumpPoint[]; stars: Record<string, { color: string | null; unstable: boolean }> },
});
const systems = computed(() => atlas.value?.systems ?? []);
const nameOf = (system: Location) => (system.name ?? system.slug).replace(/ System$/, "");

const { data: starmap, isLoading: starmapLoading, isError: starmapError, refetch: refetchStarmap } = useQuery(computed(() => ({ ...getLocationStarmapQueryOptions(systemSlug.value ?? ""), enabled: !!systemSlug.value })));
const openedStarmap = computed(() => (systemSlug.value ? starmap.value : undefined));

const loading = computed(() => (systemSlug.value ? starmapLoading.value : systemsLoading.value));
const failed = computed(() => (systemSlug.value ? starmapError.value : systemsError.value));
const again = () => void (systemSlug.value ? refetchStarmap() : refetchSystems());

const scene = computed<Scene | null>(() => {
  if (!systemSlug.value) return atlas.value ? systemsScene(systems.value, atlas.value.jumpPoints, new Map(Object.entries(atlas.value.stars))) : null;
  const places = openedStarmap.value?.places;
  return places ? systemScene(places) : null;
});
/** The open system, for what the overlay puts on it. */
const opened = computed<Opened | null>(() => {
  const map = openedStarmap.value;
  if (!map || scene.value?.kind !== "system") return null;
  return { id: map.system.id, scene: scene.value, star: map.places.find((p) => p.kind === LocationKindEnum.STAR)?.position ?? [0, 0, 0] };
});

// A system is opened and its places are not in yet.
const waiting = computed(() => !!systemSlug.value && !scene.value && !starmapError.value);
const empty = computed(() => !loading.value && !!scene.value && scene.value.items.length === 0);

// How much of the scene is shown as it fades between the systems and a system.
const curtain = ref(1);
// The system just stepped out of, which the systems view pulls back from.
const cameFrom = ref<string | null>(null);
// On the ring a picked system is only held here.
const pickedSystem = ref<string | null>(null);
watch(systemSlug, (_, before) => {
  cameFrom.value = before ?? null;
  pickedSystem.value = null;
});

// The last scene built, kept while the next one loads, so the systems view stays behind the star being opened.
const shownScene = shallowRef<Scene | null>(null);
watch(
  scene,
  (next) => {
    if (next || !systemSlug.value) shownScene.value = next;
  },
  { immediate: true },
);

const sceneRef = useTemplateRef<InstanceType<typeof StarmapScene>>("sceneRef");

// Out of a system the camera climbs away from its star first.
async function leaveSystem() {
  await sceneRef.value?.leave();
  navigate(null);
}

// The game's own sky behind a system: Nyx's and Pyro's as the game draws them, and Stanton's nebula.
const BACKDROPS: Record<string, { src: string; opacity: number }> = {
  stanton: { src: stantonNebula, opacity: 1 },
  pyro: { src: pyroSky, opacity: 0.6 },
  nyx: { src: nyxSky, opacity: 1 },
};
const backdrop = computed(() => {
  const name = openedStarmap.value?.system.slug.split("-")[0];
  return name ? BACKDROPS[name] : undefined;
});

// ---- The focus --------------------------------------------------------------

const star = computed(() => scene.value?.items.find((entry) => entry.role === "star"));
const focusKey = computed(() => {
  if (!scene.value) return null;
  if (scene.value.kind === "systems") return pickedSystem.value;
  const entry = focusSlug.value ? scene.value.items.find((item) => item.slug === focusSlug.value) : undefined;
  return entry?.key ?? star.value?.key ?? null;
});
const focused = computed(() => scene.value?.items.find((entry) => entry.key === focusKey.value) ?? null);
const chain = computed(() => (scene.value?.kind === "system" ? chainOf(scene.value, focusKey.value) : []));

function onFocus(entry: StarmapItem) {
  follow.value = false;
  if (scene.value?.kind === "systems") pickedSystem.value = entry.key;
  else if (entry.key !== focusKey.value) focusSlug.value = entry.role === "star" ? null : entry.slug;
}
/** From a list: flown to even if the map was on it already, and turned away since. */
function go(entry: StarmapItem) {
  const there = entry.key === focusKey.value;
  onFocus(entry);
  void nextTick(() => (there || entry.role === "star") && sceneRef.value?.reframe());
}
function letGo() {
  if (scene.value?.kind === "systems") pickedSystem.value = null;
  else focusSlug.value = null;
}
const enter = (entry: StarmapItem) => entry.role === "system" && show(entry.slug);

/** Opens a system, and then something in it. */
function show(slug: string, then?: () => void) {
  if (slug !== mySystem.value?.slug) follow.value = false;
  if (slug === systemSlug.value && opened.value) return then?.();
  after = then ?? null;
  navigate(slug);
}
let after: (() => void) | null = null;
watch(opened, (now) => {
  if (!now) return;
  const then = after;
  after = null;
  // The scene first flies to its own start.
  if (then) void nextTick(then);
});

// Escape steps out: from a place to its body, a moon to its planet, a planet to the star, and on to the systems.
function stepOut() {
  if (!systemSlug.value) return void (pickedSystem.value = null);
  const parent = chain.value.at(-2);
  if (parent) onFocus(parent);
  else {
    follow.value = false;
    void leaveSystem();
  }
}
function key(event: KeyboardEvent) {
  if (event.key !== "Escape" || event.defaultPrevented) return;
  if ((event.target as HTMLElement | null)?.closest("input, textarea, select, [contenteditable]")) return;
  stepOut();
}

const crumbs = computed(() => {
  const list: { key: string; label: string; go?: () => void }[] = [{ key: "systems", label: t("starmap.systems"), go: systemSlug.value ? () => ((follow.value = false), void leaveSystem()) : undefined }];
  if (!systemSlug.value) return list;
  const steps = chain.value.slice(1);
  list.push({ key: "system", label: systems.value.find((s) => s.slug === systemSlug.value)?.name ?? systemSlug.value, go: steps.length ? () => star.value && go(star.value) : undefined });
  steps.forEach((entry, index) => list.push({ key: entry.key, label: entry.name, go: index < steps.length - 1 ? () => go(entry) : undefined }));
  return list;
});
const title = computed(() => (systemSlug.value ? (systems.value.find((s) => s.slug === systemSlug.value)?.name ?? systemSlug.value) : t("starmap.systems")));

// ---- The player -------------------------------------------------------------

const live = useLive<Here>("map", "map-here", "map_here");
const here = computed<Here>(() => live.value ?? { connected: false, path: [], jump: null });
const follow = ref(saved("follow") !== "0");

const mySystem = computed(() => systemOf(systems.value, here.value.path));
const hereOpen = computed(() => !!opened.value && mySystem.value?.id === opened.value.id);
const myItem = computed(() => (opened.value && hereOpen.value ? locate(opened.value.scene, here.value.path) : null));
const goal = computed(() => {
  const to = here.value.jump?.destination;
  return opened.value && hereOpen.value && to ? findPlace(opened.value.scene, [to.displayName]) : null;
});
// Where the jump began: under way, the game only says "Stanton".
const origin = shallowRef<{ system: string; pos: StarmapVector } | null>(null);
// The game may stop naming the place a moment before the jump; after that, the
// player is somewhere in space, and the next jump begins there.
const LEAVING_MS = 20_000;
let leaving = 0;
watch([myItem, () => here.value.jump], ([item, jump]) => {
  window.clearTimeout(leaving);
  if (jump) return;
  if (item && opened.value) origin.value = { system: opened.value.id, pos: item.position };
  else if (hereOpen.value) leaving = window.setTimeout(() => (origin.value = null), LEAVING_MS);
});
onUnmounted(() => window.clearTimeout(leaving));

const me = computed<{ pos: StarmapVector; about: boolean } | null>(() => {
  const jump = here.value.jump;
  if (jump && goal.value) {
    const from = origin.value && origin.value.system === opened.value?.id ? origin.value.pos : null;
    return from && jump.remainingM !== null ? { pos: along(from, goal.value.position, jump.remainingM), about: true } : null;
  }
  return myItem.value && { pos: myItem.value.position, about: false };
});

const where = computed(() => {
  if (!here.value.connected) return "The game isn't connected";
  const jump = here.value.jump;
  if (jump) return `Jumping to ${jump.destination?.displayName || "an unknown destination"}${jump.remainingM !== null ? ` · ${distance(jump.remainingM)} left` : ""}`;
  const names = here.value.path.map((p) => p.displayName).filter(Boolean);
  if (!names.length) return "The game doesn't say where you are";
  if (hereOpen.value && mySystem.value && !myItem.value) return `Somewhere in space in ${nameOf(mySystem.value)}`;
  return names.at(-1)!;
});

// The map goes along with the player, into another system too.
watch([follow, mySystem], () => {
  save("follow", follow.value ? "1" : "0");
  if (follow.value && mySystem.value && mySystem.value.slug !== systemSlug.value) navigate(mySystem.value.slug);
});
watch(
  [follow, () => myItem.value?.key, () => goal.value?.key, sceneRef],
  () => {
    if (!follow.value || !hereOpen.value || !sceneRef.value) return;
    // On a jump the whole system, with both its ends.
    if (goal.value) focusSlug.value = null;
    else if (myItem.value) focusSlug.value = myItem.value.slug;
  },
  { flush: "post" },
);

// ---- Your ships, friends and fleet mates ------------------------------------

const LIVELY = { refetchInterval: 60_000, staleTime: 30_000 };
const { data: hangar } = useQuery({ queryKey: ["hangar-starmap"], queryFn: () => ask<HangarStarmap | null>("map_hangar"), ...LIVELY });
const { data: people } = useQuery({ queryKey: ["people"], queryFn: async () => (await ask<{ people: LocationPerson[] } | null>("map_people"))?.people ?? [], ...LIVELY });

const showHangar = ref(true);
const showPeople = ref(true);
const showMarkers = ref(true);
const hasHangar = computed(() => !!hangar.value && (hangar.value.ships.length > 0 || !!hangar.value.lastSeen));
const shownHangar = computed(() => (showHangar.value ? hangar.value : null));
const shownPeople = computed(() => (showPeople.value ? (people.value ?? []) : []));

// ---- Markers, the squad and beacons -----------------------------------------

const { status: marks, markers, theirs, error, guide, share } = useMarkers();
// Those of others in another colour. The one guided to comes first, as only so many fit at a place.
const allMarkers = computed(() => {
  const all = [...markers.value.map((m) => ({ ...m, from: null })), ...nearestFirst(theirs.value)] as (Marker & { from: string | null })[];
  return all.sort((a, b) => Number(b.id === marks.value?.guiding) - Number(a.id === marks.value?.guiding));
});
const placedMarkers = computed(() => allMarkers.value.map((m) => onMap(m as Marker, systems.value, opened.value)).filter((m) => m !== null));
const shownMarkers = computed<StarmapMarker[]>(() => (showMarkers.value ? placedMarkers.value : []));
const markersInSystem = computed(() => allMarkers.value.filter((m) => !systemSlug.value || systemNamed(systems.value, m.spot.system)?.slug === systemSlug.value));
const sharing = ref<string | null>(null);

const squad = shallowRef<SquadStatus | null>(null);
useEvent<SquadStatus>("squad-status", (s) => (squad.value = s));
const now = ref(Date.now());
const mates = computed(() => {
  const s = squad.value;
  if (!s?.squad) return [];
  return s.squad.members
    .filter((m) => m.id !== s.me)
    .map((m) => {
      const v = memberView(m, now.value, s.shard);
      const path = v.quiet ? null : m.status?.location;
      const steps = path ? (path.hierarchy?.length ? path.hierarchy : [path]) : null;
      return { ...v, ...at(steps), text: v.jump ? `Jumping to ${v.jump.to ?? "?"}` : v.quiet ? v.state.text : (v.place ?? "Not shared") };
    });
});
const { status: beaconStatus, error: beaconError, busy, respond } = useBeacons();
const beacons = computed(() =>
  (beaconStatus.value?.beacons ?? [])
    .filter((b) => new Date(b.expiresAt).getTime() > now.value)
    .map((b) => ({ ...b, ...at(b.place?.hierarchy?.length ? b.place.hierarchy : b.place ? [b.place] : null) })),
);
/** Where a path from the game is: its system, and the place if that one is open. */
function at(path: Parameters<typeof locate>[1]) {
  const system = systemOf(systems.value, path);
  const item = opened.value && system?.id === opened.value.id ? locate(opened.value.scene, path) : null;
  return { path, system, item, there: !!item || (!!system && system.id !== opened.value?.id) };
}
function goTo(found: { path: Parameters<typeof locate>[1]; system: Location | null } | undefined) {
  if (!found?.system) return;
  show(found.system.slug, () => {
    const item = opened.value && locate(opened.value.scene, found.path);
    if (item) go(item);
  });
}
function goToMarker(id: string) {
  const marker = allMarkers.value.find((m) => m.id === id);
  const system = marker && systemNamed(systems.value, marker.spot.system);
  if (!marker || !system) return;
  show(system.slug, () => {
    const spot = opened.value && markerAt(marker, opened.value);
    if (!spot) return;
    // The scene only flies to things of its own: in space that is the nearest one.
    const near = spot.item ?? [...opened.value!.scene.items].sort((a, b) => gap(a.position, spot.position) - gap(b.position, spot.position))[0];
    if (near) go(near);
  });
}

const pins = computed<{ marker: LivePin; position: StarmapVector }[]>(() => {
  const map = opened.value;
  if (!map || shownScene.value?.kind !== "system") return [];
  const list: { marker: LivePin; position: StarmapVector }[] = [];
  const put = (id: string, name: string, item: StarmapItem | null, position: StarmapVector, look: NonNullable<LivePin["live"]>, about: Partial<LivePin> = {}) => {
    const live = { ...look, above: !!item };
    const marker: LivePin = { id, name, note: "", kind: MarkerKindEnum.SPOT, near: null, position: { system: "", body: null, pos: [0, 0, 0] }, squad: false, friends: false, fleets: [], location: null, path: item ? [item.key] : [], ...about, live };
    // The scene draws a pin once, so one that looks different has to be another.
    marker.id = [id, name, marker.note, live.icon.iconName, live.faint, live.above].join("|");
    list.push({ marker, position });
  };
  // The most important first: it stands lowest where several are close.
  if (me.value) put("me", "You", me.value.about ? null : myItem.value, me.value.pos, { tone: "me", icon: faCircleUser, faint: me.value.about });
  const places = new Map<StarmapItem, string[]>();
  for (const m of mates.value) if (m.item) places.set(m.item, [...(places.get(m.item) ?? []), m.name]);
  for (const [item, names] of places) put(`squad:${item.key}`, names.length > 3 ? `${names.slice(0, 2).join(", ")} +${names.length - 2}` : names.join(", "), item, item.position, { tone: "squad", icon: faUsers });
  for (const b of beacons.value) if (b.item) put(`beacon:${b.id}`, `${b.user.username} ${beaconKind(b.kind).needs}`, b.item, b.item.position, { tone: "beacon", icon: beaconKind(b.kind).icon });
  for (const marker of shownMarkers.value) {
    if (marker.location?.id !== map.id) continue;
    if (isAdrift(marker)) {
      list.push({ marker, position: toScene(marker.position.pos, map.star, UNIT) });
      continue;
    }
    // On the ground it stands at its place, where the web app's map only counts it.
    const item = map.scene.items.find((i) => i.key === marker.path[0]);
    if (item) put(`marker:${marker.id}`, marker.name, item, item.position, { tone: marker.user ? "theirs" : "marker", icon: kindOf(marker.kind).icon, faint: true }, { note: marker.note, user: marker.user });
  }
  return list;
});
function onPin(marker: StarmapMarker) {
  if ((marker as LivePin).live) {
    const item = scene.value?.items.find((i) => i.key === marker.path[0]);
    if (item) go(item);
  } else if (!marker.user) chooseWhoSees(marker.id);
}
function chooseWhoSees(id: string) {
  liveOpen.value = true;
  sharing.value = id;
}

const lines = computed<Line[]>(() => {
  const list: Line[] = [];
  if (!me.value || !opened.value) return list;
  if (goal.value) list.push({ from: me.value.pos, to: goal.value.position, color: "#5cb85c" });
  const target = allMarkers.value.find((m) => m.id === marks.value?.guiding);
  const spot = target && systemNamed(systems.value, target.spot.system)?.id === opened.value.id ? markerAt(target, opened.value) : null;
  if (spot && gap(me.value.pos, spot.position) > 1) list.push({ from: me.value.pos, to: spot.position, color: "#d4af37" });
  return list;
});

// In a system every marker has a pin of its own.
const hangarMarks = computed(() => (scene.value ? starmapMarks(new Set(scene.value.items.map((item) => item.key)), shownHangar.value, shownPeople.value, scene.value.kind === "systems" ? shownMarkers.value : []) : new Map()));
const held = computed(() => heldAt(focused.value?.key, shownHangar.value));
const peopleHere = computed(() => peopleAt(focused.value?.key, shownPeople.value));
const markersHere = computed(() => markersAt(focused.value?.key, shownMarkers.value));

// ---- A route ----------------------------------------------------------------

type RouteKey = "from" | "to" | "ship" | "loadout";
const planned = ref<Partial<Record<RouteKey, string | null>>>({});
try {
  planned.value = JSON.parse(saved("route") ?? "{}");
} catch {
  // Starts empty.
}
function setRoute(key: RouteKey, value: string | null) {
  // Another ship has other loadouts.
  planned.value = { ...planned.value, ...(key === "ship" ? { loadout: null } : {}), [key]: value };
  save("route", JSON.stringify(planned.value));
}
const routeParam = (key: RouteKey) => computed(() => planned.value[key] ?? null);
const routeFrom = routeParam("from");
const routeTo = routeParam("to");
const routeShip = routeParam("ship");
const routeLoadout = routeParam("loadout");

const railTab = ref<"places" | "route">("places");
const planning = computed(() => railTab.value === "route" || !!(routeFrom.value && routeTo.value && routeShip.value));

const {
  options: routeOptions,
  routeSystems,
  placesLoading: routePlacesLoading,
  model: routeModel,
  drive: routeDrive,
  driveLoading: routeDriveLoading,
  loadoutOptions: routeLoadoutOptions,
  missingLoadout: routeMissingLoadout,
  loadoutsFailed: routeLoadoutsFailed,
  route: plannedRoute,
} = useStarmapRoute({ enabled: planning, systems, jumpPoints: () => atlas.value?.jumpPoints ?? [], from: routeFrom, to: routeTo, ship: routeShip, loadout: routeLoadout });

const sceneRoute = computed(() => {
  const id = opened.value?.id;
  return id ? legsInSystem(plannedRoute.value, routeSystems.value.find((system) => system.id === id)) : [];
});

// Where the marker is on the part of the route in the open system, as an index into the whole route's jumps.
const flight = ref<number | null>(null);
const sceneLegs = computed(() => (plannedRoute.value?.legs ?? []).flatMap((leg, index) => (leg.kind === "quantum" && leg.systemId === opened.value?.id ? [index] : [])));
const flyingLeg = computed(() => {
  if (flight.value === null || !sceneLegs.value.length) return null;
  return sceneLegs.value[flight.value] ?? sceneLegs.value[sceneLegs.value.length - 1] + 1;
});
// Flown in the open system, seen whole; where it does not pass through that one, the one it starts in is opened, which flies it.
function flyRoute() {
  follow.value = false;
  if (sceneRoute.value.length) {
    focusSlug.value = null;
    sceneRef.value?.flyRoute();
    return;
  }
  const first = plannedRoute.value?.legs.find((leg) => leg.kind === "quantum");
  const start = first?.kind === "quantum" ? systems.value.find((system) => system.id === first.systemId) : undefined;
  if (start) navigate(start.slug);
}

// ---- The card of the focus, and the one under the pointer -------------------

// Metres, in the largest unit that keeps the number readable: a planet's radius reads as 1 000 km rather than 1 Mm.
const formatLength = (metres: number) => {
  if (metres >= 1e9) return t("starmap.units.gm", { value: toNumber(metres / 1e9) });
  if (metres >= 1e7) return t("starmap.units.mm", { value: toNumber(metres / 1e6) });
  return t("starmap.units.km", { value: toNumber(metres / 1e3) });
};
const isBody = (entry: StarmapItem) => entry.role !== "place";

const facts = computed(() => {
  const entry = focused.value;
  const items = scene.value?.items ?? [];
  if (!entry) return [];
  const list: { key: string; label: string; value: string }[] = [];
  const add = (key: string, label: string, value: string) => list.push({ key, label, value });

  const anchor = entry.anchor ? items.find((item) => item.key === entry.anchor) : undefined;
  if (anchor && entry.distance) add("distance", t("starmap.distanceFrom", { name: anchor.name }), formatLength(entry.distance));
  const away = me.value && entry !== myItem.value ? gap(me.value.pos, entry.position) : 0;
  if (away > 1000) add("away", "From you", formatLength(away));
  if (entry.realRadius) add("radius", t("starmap.radius"), formatLength(entry.realRadius));
  const children = items.filter((item) => item.anchor === entry.key);
  const moons = children.filter((item) => item.role === "moon").length;
  if (moons) add("moons", t("starmap.moons"), String(moons));
  if (children.length > moons) add("places", t("starmap.places"), String(children.length - moons));
  return list;
});

const stage = useTemplateRef<HTMLElement>("stage");
const { width: stageW, height: stageH } = useElementSize(stage);
const hovered = shallowRef<StarmapHover | null>(null);
watch(scene, () => (hovered.value = null));
// The most places a group's tooltip names; the rest are counted.
const GROUP_NAMES = 8;
const tooltip = computed(() => {
  const target = hovered.value;
  if (!target || target.item.role === "system") return null;
  // The places under a group's marker are listed even when it is focused: the card does not name them.
  const card = !target.zone && target.item.key !== focusKey.value;
  if (!card && !target.zone && !target.group.length) return null;
  return { ...target, card };
});
// Fetched once the pointer rests on a place, so sweeping across the map does not ask for every marker it passes.
const hoveredSlug = computed(() => (tooltip.value?.card ? tooltip.value.item.slug : ""));
const restingSlug = refDebounced(hoveredSlug, 250);
const { data: hoverLocation, isPending: hoverPending } = useQuery(computed(() => ({ queryKey: ["location", restingSlug.value], queryFn: () => invoke<Location>("map_location", { slug: restingSlug.value }), enabled: !!restingSlug.value })));
const hoveredTarget = computed(() => (tooltip.value ? `${tooltip.value.zone}|${tooltip.value.item.key}` : ""));
const restingTarget = refDebounced(hoveredTarget, 250);
const hoverCardReady = computed(() => !!tooltip.value && restingTarget.value === hoveredTarget.value && (!tooltip.value.card || restingSlug.value === hoveredSlug.value));

// Above the place, or below it, or where a low window has room for neither, beside it.
const hoverCard = useTemplateRef<HTMLElement>("hoverCard");
const { width: cardW, height: cardH } = useElementSize(hoverCard, undefined, { box: "border-box" });
const hoverCardAt = computed(() => {
  const { x, y } = tooltip.value ?? { x: 0, y: 0 };
  const [w, h, W, H] = [cardW.value, cardH.value, stageW.value, stageH.value];
  const first = headHeight.value + 6;
  const within = (at: number, size: number, room: number, from = 8) => Math.max(from, Math.min(at, room - size - 8));
  const above = y - h - 12;
  const below = y + 36;
  let left = x - w / 2;
  let top = above;
  if (above < first && below + h <= H - 8) top = below;
  else if (above < first) left = x + 40 + w <= W - 8 ? x + 40 : x - 40 - w;
  return { left: `${within(left, w, W)}px`, top: `${within(top, h, H, first)}px`, visibility: h ? undefined : ("hidden" as const) };
});

// ---- The view ---------------------------------------------------------------

const showLabels = ref(true);
const showOrbits = ref(true);
const controls = computed(() => [
  { label: t("starmap.labels"), icon: "fa-tag", on: showLabels },
  { label: t("starmap.orbits"), icon: "fa-circle-dashed", on: showOrbits },
  ...(hasHangar.value ? [{ label: t("starmap.hangar.toggle"), icon: "fa-rocket", on: showHangar }] : []),
  ...(people.value?.length ? [{ label: t("starmap.people.toggle"), icon: "fa-user-group", on: showPeople }] : []),
  ...(allMarkers.value.length ? [{ label: t("starmap.markers.toggle"), icon: "fa-location-dot", on: showMarkers }] : []),
]);
const railOpen = ref(window.innerWidth >= 900);
const liveOpen = ref(saved("live") !== "0" && window.innerWidth >= 900);
watch(liveOpen, (on) => save("live", on ? "1" : "0"));
const hasLive = computed(() => beacons.value.length + mates.value.length + markersInSystem.value.length > 0);

const head = useTemplateRef<HTMLElement>("head");
const { height: headHeight } = useElementSize(head, undefined, { box: "border-box" });
const card = useTemplateRef<HTMLElement>("card");
const { height: cardHeight } = useElementSize(card, undefined, { box: "border-box" });
const { release } = useDoubleClick(stage, {
  under: () => (hovered.value && !hovered.value.zone ? hovered.value.item.key : null),
  focus: () => focusKey.value,
  zoom: (factor) => sceneRef.value?.zoomStep(factor),
});

// The game needs the graphics card more. Moving, the map runs smoothly; left alone it
// only turns its clouds, and beside the game it does that slower still.
const SETTLED_MS = 3000;
const { pixelRatio } = useDevicePixelRatio();
const dpr = computed(() => Math.min(pixelRatio.value, 1.5));
const inFront = useWindowFocus();
const moving = ref(true);
let settle = 0;
function stir() {
  moving.value = true;
  window.clearTimeout(settle);
  settle = window.setTimeout(() => (moving.value = false), SETTLED_MS);
}
watch([focusKey, systemSlug, shownScene, curtain], stir, { immediate: true });
onUnmounted(() => window.clearTimeout(settle));
const fps = computed(() => (moving.value ? 60 : flight.value !== null ? 30 : inFront.value ? 24 : 8));

usePinStack(stage, () => pins.value.map((p) => p.marker.id), () => fps.value);

const webgl = !!document.createElement("canvas").getContext("webgl2");

const onTop = ref(false);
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

const clock = window.setInterval(() => (now.value = Date.now()), 2000);
onMounted(async () => {
  if (!props.page) document.documentElement.classList.add("map-window");
  window.addEventListener("keydown", key);
  squad.value = await invoke<SquadStatus>("squad_status");
});
onUnmounted(() => {
  clearInterval(clock);
  window.removeEventListener("keydown", key);
});
</script>

<template>
  <div class="map" data-colour="fleetyards" data-lettering="standard" :style="{ '--head': `${headHeight}px` }">
    <header ref="head" class="map__head">
      <img v-if="!page" :src="logo" alt="" />
      <h1>Map</h1>
      <div class="map__systems" role="group" aria-label="System">
        <button v-for="s in systems" :key="s.id" class="btn btn--xs" :class="{ active: systemSlug === s.slug }" :aria-pressed="systemSlug === s.slug" @click="show(s.slug)">{{ nameOf(s) }}</button>
      </div>
      <span class="map__where" role="status"><i :class="{ on: here.connected }" />{{ where }}</span>
      <button class="btn btn--xs" :class="{ active: follow }" :aria-pressed="follow" title="Keep the map on you" @click="follow = !follow"><FaIcon :icon="faLocationCrosshairs" /> Follow me</button>
      <button v-if="hasLive" class="btn btn--xs" :class="{ active: liveOpen }" :aria-pressed="liveOpen" title="Beacons, squad and markers" aria-label="Beacons, squad and markers" @click="liveOpen = !liveOpen"><FaIcon :icon="faUsers" /></button>
      <button v-if="page" class="btn btn--xs" title="Open in a window of its own, for a second screen" aria-label="Open in a window of its own" @click="moveOut"><FaIcon :icon="faArrowUpRightFromSquare" /></button>
      <button v-else class="btn btn--xs" :class="{ active: onTop }" :aria-pressed="onTop" title="Always on top" aria-label="Always on top" @click="toggleTop"><FaIcon :icon="faThumbtack" /></button>
    </header>
    <p v-if="moveError" class="map__problem warn" role="alert">{{ moveError }}</p>

    <component :is="page ? 'div' : 'main'" class="starmap" :class="{ 'starmap--card': focused && focused.role !== 'star' }" :style="{ '--card': `${cardHeight}px` }">
      <div ref="stage" class="starmap__stage" @pointermove.passive="stir" @pointerdown.passive="stir" @wheel.passive="stir">
        <TresCanvas v-if="webgl" :clear-alpha="0" :shadows="false" :dpr="dpr" :fps-limit="fps" power-preference="low-power" logarithmic-depth-buffer alpha>
          <TresPerspectiveCamera :position="[0, 30, 50]" :args="[50, 1, 0.001, 1e7]" />
          <OrbitControls enable-damping :damping-factor="0.08" :enable-zoom="false" :rotate-speed="0.6" :enable-pan="false" make-default />
          <Skybox v-if="backdrop" :key="backdrop.src" :src="backdrop.src" :opacity="backdrop.opacity * curtain" />
          <StarmapScene
            v-if="shownScene"
            ref="sceneRef"
            :scene="shownScene"
            :came-from="cameFrom"
            :waiting="waiting"
            :focus-key="focusKey"
            :show-labels="showLabels"
            :show-orbits="showOrbits"
            :route="sceneRoute"
            :marks="hangarMarks"
            :pins="pins"
            people-label="people"
            @focus="onFocus"
            @enter="enter"
            @release="release(letGo)"
            @share="onPin"
            @hover="hovered = $event"
            @curtain="curtain = $event"
            @flight="flight = $event"
          />
          <MapLines v-if="shownScene?.kind === 'system'" :lines="lines" />
        </TresCanvas>
        <p v-else class="starmap__status">This computer can't draw the map: WebGL 2 is not available.</p>

        <LoadingCubes v-if="loading" :class="{ 'starmap__loading--under': shownScene }">{{ t("starmap.loading") }}</LoadingCubes>
        <p v-else-if="failed && !scene" class="starmap__status starmap__status--failed" role="alert">{{ t("starmap.unavailable") }} <button class="btn btn--xs" @click="again">Try again</button></p>
        <p v-else-if="empty" class="starmap__status">{{ t("starmap.empty") }}</p>

        <div class="starmap__column">
          <aside v-if="railOpen" class="starmap__rail starmap__glass" :aria-label="title">
            <div class="starmap__rail-head">
              <div class="starmap__rail-titles">
                <nav class="starmap__crumbs" :aria-label="t('starmap.level')">
                  <template v-for="(crumb, index) in crumbs" :key="crumb.key">
                    <i v-if="index > 0" class="fa-light fa-chevron-right starmap__crumb-separator" aria-hidden="true" />
                    <button v-if="crumb.go" type="button" class="starmap__crumb" @click="crumb.go">{{ crumb.label }}</button>
                    <span v-else class="starmap__crumb starmap__crumb--current" aria-current="page">{{ crumb.label }}</span>
                  </template>
                </nav>
                <h2 class="starmap__title">{{ title }}</h2>
              </div>
              <button type="button" class="starmap__icon-btn starmap__icon-btn--framed" :aria-label="t('starmap.panel.hide')" :title="t('starmap.panel.hide')" @click="railOpen = false"><i class="fa-light fa-sidebar" aria-hidden="true" /></button>
            </div>

            <div class="starmap__group starmap__tabs" role="tablist" :aria-label="t('starmap.panel.tabs')">
              <button v-for="tab in ['places', 'route'] as const" :key="tab" type="button" role="tab" class="starmap__tab" :class="{ 'starmap__tab--on': railTab === tab }" :aria-selected="railTab === tab" @click="railTab = tab">{{ t(`starmap.panel.${tab}`) }}</button>
            </div>

            <StarmapPanel v-if="railTab === 'places'" :items="scene?.items ?? []" :focus-key="focusKey" @focus="go" />
            <StarmapRoutePanel
              v-else
              :options="routeOptions"
              :from="routeFrom"
              :to="routeTo"
              :ship="routeShip"
              :loadout="routeLoadout"
              :loadout-options="routeLoadoutOptions"
              :missing-loadout="routeMissingLoadout"
              :loadouts-failed="routeLoadoutsFailed"
              :route="plannedRoute"
              :flying-leg="flyingLeg"
              :can-fly="webgl"
              :has-drive="!!routeDrive"
              :loading="routePlacesLoading || routeDriveLoading"
              :tank-size="routeModel?.metrics.quantumFuelTankSize ?? null"
              :focused="focused && focused.role !== 'system' ? { slug: focused.slug, name: focused.name } : null"
              @update:from="setRoute('from', $event)"
              @update:to="setRoute('to', $event)"
              @update:ship="setRoute('ship', $event)"
              @update:loadout="setRoute('loadout', $event)"
              @fly="flyRoute"
              @stop="sceneRef?.stopRoute()"
            />
          </aside>
          <button v-else type="button" class="starmap__reopen starmap__glass" :aria-label="t('starmap.panel.show')" @click="railOpen = true"><i class="fa-light fa-sidebar" aria-hidden="true" /> <span class="starmap__reopen-title">{{ title }}</span></button>
        </div>

        <div class="starmap__side">
          <div class="starmap__controls">
            <div class="starmap__group" role="group" :aria-label="t('starmap.view')">
              <button type="button" class="starmap__icon-btn" :aria-label="t('starmap.reframe')" :title="t('starmap.reframe')" @click="sceneRef?.reframe()"><i class="fa-light fa-crosshairs" aria-hidden="true" /></button>
              <button v-for="c in controls" :key="c.label" type="button" class="starmap__icon-btn" :class="{ 'starmap__icon-btn--on': c.on.value }" :aria-pressed="c.on.value" :aria-label="c.label" :title="c.label" @click="c.on.value = !c.on.value"><i class="fa-light" :class="c.icon" aria-hidden="true" /></button>
            </div>
            <div class="starmap__group" role="group" :aria-label="t('starmap.zoom')">
              <button type="button" class="starmap__icon-btn" :aria-label="t('starmap.zoomIn')" :title="t('starmap.zoomIn')" @click="sceneRef?.zoomStep(0.6)"><i class="fa-light fa-plus" aria-hidden="true" /></button>
              <button type="button" class="starmap__icon-btn" :aria-label="t('starmap.zoomOut')" :title="t('starmap.zoomOut')" @click="sceneRef?.zoomStep(1 / 0.6)"><i class="fa-light fa-minus" aria-hidden="true" /></button>
            </div>
          </div>
          <MapLive
            v-if="hasLive && liveOpen"
            v-model:sharing="sharing"
            class="starmap__live"
            :beacons="beacons"
            :mates="mates"
            :markers="markersInSystem"
            :status="marks"
            :error="error"
            :beacon-error="beaconError"
            :busy="busy"
            :share="share"
            @beacon="goTo(beacons.find((b) => b.id === $event))"
            @help="respond"
            @mate="goTo(mates.find((m) => m.id === $event))"
            @marker="goToMarker"
            @guide="guide"
          />
        </div>

        <section v-if="focused && focused.role !== 'star'" ref="card" class="starmap__card starmap__glass" :aria-label="focused.name">
          <span v-if="isBody(focused)" class="starmap__card-globe" :style="{ '--dot-color': focused.color }" />
          <KindIcon v-else class="starmap__card-glyph" :kind="focused.kind" />

          <div class="starmap__card-body">
            <div class="starmap__card-title">
              <h2 class="starmap__card-name">{{ focused.name }}</h2>
              <span class="starmap__micro">{{ t(`labels.location.kinds.${focused.kind}`) }}</span>
            </div>
            <dl v-if="facts.length" class="starmap__facts">
              <div v-for="fact in facts" :key="fact.key">
                <dt class="starmap__micro">{{ fact.label }}</dt>
                <dd>{{ fact.value }}</dd>
              </div>
            </dl>
            <dl v-if="held.ships.length || held.lastSeen" class="starmap__facts starmap__held">
              <div v-if="held.ships.length">
                <dt class="starmap__micro">{{ t("starmap.hangar.title") }}</dt>
                <dd>
                  <ul class="starmap__held-ships">
                    <li v-for="ship in held.ships" :key="ship.vehicleId">
                      <img v-if="ship.angledView?.smallUrl" :src="ship.angledView.smallUrl" alt="" loading="lazy" class="starmap__held-view" />
                      <i v-else class="fa-duotone fa-rocket starmap__held-view" aria-hidden="true" />
                      {{ ship.name || ship.modelName || t("starmap.route.ship") }}
                      <span class="starmap__held-place">{{ ship.location.name }}</span>
                      <i v-if="ship.locationSyncedAt" class="fa-duotone fa-gamepad-modern" role="img" :title="t('starmap.hangar.synced')" :aria-label="t('starmap.hangar.synced')" />
                    </li>
                  </ul>
                </dd>
              </div>
              <div v-if="held.lastSeen">
                <dt class="starmap__micro">{{ t("starmap.hangar.lastSeenHere") }}</dt>
                <dd>{{ held.lastSeen.location.name }} · {{ l(held.lastSeen.at) }}</dd>
              </div>
            </dl>
            <dl v-if="peopleHere.length" class="starmap__facts starmap__held">
              <div>
                <dt class="starmap__micro">{{ t("starmap.people.title") }}</dt>
                <dd>
                  <ul class="starmap__held-ships">
                    <li v-for="person in peopleHere" :key="person.id">
                      <img v-if="person.avatar?.smallUrl" :src="person.avatar.smallUrl" alt="" loading="lazy" class="starmap__face" :class="{ 'starmap__face--online': person.online }" />
                      <i v-else class="fa-duotone fa-circle-user" aria-hidden="true" />
                      {{ person.username }}
                      <span v-if="person.currentLocation" class="starmap__held-place">{{ person.currentLocation.name }}</span>
                    </li>
                  </ul>
                </dd>
              </div>
            </dl>
            <dl v-if="markersHere.length" class="starmap__facts starmap__held">
              <div>
                <dt class="starmap__micro">{{ t("starmap.markers.title") }}</dt>
                <dd>
                  <ul class="starmap__held-ships">
                    <li v-for="marker in markersHere" :key="marker.id">
                      <i class="fa-duotone" :class="markerIcon(marker.kind)" aria-hidden="true" />
                      <span class="starmap__held-name">{{ marker.name }}</span>
                      <span v-if="marker.note" class="starmap__held-place" :title="marker.note">{{ marker.note }}</span>
                      <span v-if="marker.user" class="starmap__held-place">{{ t("starmap.markers.sharedBy", { name: marker.user.username }) }}</span>
                      <button v-else type="button" class="starmap__held-share" :class="{ 'starmap__held-share--on': isShared(marker) }" :title="isShared(marker) ? t('starmap.markers.shared') : t('starmap.markers.sharing.title')" :aria-label="t('starmap.markers.sharing.open', { name: marker.name })" @click="chooseWhoSees(marker.id)"><i class="fa-duotone fa-share-nodes" /></button>
                    </li>
                  </ul>
                </dd>
              </div>
            </dl>
          </div>

          <button v-if="focused.role === 'system'" type="button" class="starmap__icon-btn starmap__icon-btn--framed" :aria-label="t('starmap.openSystem', { name: focused.name })" :title="t('starmap.openSystem', { name: focused.name })" @click="enter(focused)"><i class="fa-light fa-arrow-right-to-bracket" aria-hidden="true" /></button>
          <button v-else type="button" class="starmap__icon-btn starmap__icon-btn--framed" :aria-label="t('starmap.openLocation')" :title="`${t('starmap.openLocation')} on fleetyards.net`" @click="openUrl(`https://fleetyards.net/locations/${focused.slug}/`)"><i class="fa-light fa-arrow-up-right-from-square" aria-hidden="true" /></button>
        </section>

        <div v-if="tooltip && hoverCardReady" ref="hoverCard" class="starmap__hover-card" :style="hoverCardAt">
          <div v-if="tooltip.zone" class="starmap__hover-note">
            <strong>{{ t("starmap.armistice.title") }}</strong>
            <span>{{ t("starmap.armistice.text", { name: tooltip.item.name }) }}</span>
          </div>
          <LocationStatsCard v-else-if="tooltip.card" :to="false" :name="tooltip.item.name" :location="hoverLocation" :loading="hoverPending" />
          <div v-if="tooltip.group.length" class="starmap__hover-note">
            <strong>{{ t("starmap.group.title", { count: tooltip.group.length }) }}</strong>
            <ul class="starmap__group-list">
              <li v-for="place in tooltip.group.slice(0, GROUP_NAMES)" :key="place.key"><KindIcon :kind="place.kind" /> {{ place.name }}</li>
            </ul>
            <span v-if="tooltip.group.length > GROUP_NAMES">{{ t("starmap.group.more", { count: tooltip.group.length - GROUP_NAMES }) }}</span>
            <span class="starmap__hover-hint">{{ t("starmap.group.hint") }}</span>
          </div>
        </div>

        <p v-if="!systemSlug" class="starmap__footnote">{{ t("starmap.footnote") }}</p>
      </div>
    </component>
  </div>
</template>

<style>
.map-window body { background: #0c0e11; }
/* The web app's buttons and fields take the page's font. */
.starmap :where(button, input) { font-family: inherit; }
.map .sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
</style>
<style scoped>
.map {
  /* What the web app's styles name and the overlay's don't. */
  --color-muted: #7a8288;
  --color-endcap: #7a8288;
  --radius-control-inner: 7px;
  --radius-surface-slim: 12px;
  position: relative; display: flex; flex-direction: column; height: 100%; color: var(--color-text); background: #03050a;
}
/* The map goes on under the bar, which only darkens it; between its buttons the map can be turned. */
.map__head { position: absolute; z-index: 30; inset: 0 0 auto; display: flex; flex-wrap: wrap; align-items: center; gap: 8px 10px; padding: 9px 16px; background: linear-gradient(rgb(3 5 10 / 0.75), transparent); pointer-events: none; }
.map__head button { pointer-events: auto; backdrop-filter: blur(12px); }
.map__head img { width: 26px; height: 26px; }
.map__head h1 { margin: 0; font-family: var(--display); font-size: 1rem; font-weight: 600; color: var(--color-lifted); }
.map__systems { display: flex; gap: 4px; margin-left: 8px; }
.map__where { flex: 1; min-width: 120px; overflow: hidden; font-size: 0.8125rem; text-overflow: ellipsis; white-space: nowrap; }
.map__where i { display: inline-block; width: 8px; height: 8px; margin: 0 7px 0 4px; background: var(--color-gray); border-radius: 50%; }
.map__where i.on { background: var(--color-success); }
.map__problem { position: absolute; z-index: 30; inset: var(--head) 0 auto; margin: 0; padding: 4px 16px; font-size: 0.8125rem; }
</style>
<style lang="scss" scoped>
// Above the map's labels, which sit in layers of their own over the canvas.
$overlay: 20;
$gap: 16px;
$rail: 300px;
$card-height: 96px;
$bottom: $gap;

.starmap {
  position: relative;
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;

  &__stage {
    position: relative;
    flex: 1;
    min-height: 0;
    background: #03050a;
    overflow: hidden;
    user-select: none;
    touch-action: none;
  }

  // The app's slim panel over the map: dark glass, a soft frame and the
  // end-caps every panel and button carries.
  &__glass {
    position: absolute;
    z-index: $overlay;
    border: 1px solid var(--color-edge-soft);
    border-radius: var(--radius-surface-slim);
    background: rgb(18 20 23 / 78%);
    box-shadow: 0 6px 20px -14px rgb(0 0 0 / 90%);
    backdrop-filter: blur(12px);

    &::before,
    &::after {
      content: "";
      position: absolute;
      left: 12%;
      right: 12%;
      height: 3px;
      background: var(--color-endcap);
      pointer-events: none;
    }

    &::before {
      top: -1px;
      border-radius: 0 0 3px 3px;
    }

    &::after {
      bottom: -1px;
      border-radius: 3px 3px 0 0;
    }
  }

  &__status {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    margin: 0;
    color: var(--color-text);
    pointer-events: none;

    &--failed > * {
      pointer-events: auto;
    }
  }

  // Under the star the camera is on, not over it.
  &__loading--under {
    transform: translateY(110px);
  }

  // As tall as what it lists, and scrolling only once that is taller than
  // the map.
  // The place list down the left of the map, stopping short of the card of
  // what is focused at the bottom.
  &__column {
    position: absolute;
    z-index: $overlay;
    top: calc(var(--head, 48px) + 6px);
    bottom: $bottom;
    transition: bottom 0.2s ease;
    left: $gap;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: $rail;
    pointer-events: none;

    > * {
      pointer-events: auto;
    }
  }

  &__rail {
    position: relative;
    flex: 0 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px;
    box-sizing: border-box;
  }

  &__rail-head {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }

  &__rail-titles {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  &__crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 0.78125rem;
  }

  &__crumb {
    padding: 0;
    border: 0;
    background: none;
    color: var(--color-text-dim);
    cursor: pointer;

    &:hover {
      color: var(--color-lifted);
    }

    &--current {
      color: var(--color-lifted);
      cursor: default;
    }
  }

  &__crumb-separator {
    font-size: 0.5625rem;
    color: var(--color-muted);
  }

  &__title {
    margin: 0;
    overflow: hidden;
    font-family: Orbitron, sans-serif;
    font-size: 22px;
    font-weight: 400;
    line-height: 1.2;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-lifted);
  }

  &__reopen {
    position: relative;
    align-self: flex-start;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 44px;
    padding: 0 16px;
    color: var(--color-text);
    font-family: Orbitron, sans-serif;
    font-size: 13px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;

    &:hover {
      color: var(--color-lifted);
    }
  }

  // Down the right: the controls, which are in the header of the web app, and who and what is there.
  &__side {
    position: absolute;
    z-index: $overlay;
    top: calc(var(--head, 48px) + 6px);
    right: $gap;
    bottom: $bottom;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 10px;
    pointer-events: none;

    > * {
      pointer-events: auto;
    }
  }

  &__controls {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  &__live {
    flex: 0 1 auto;
    width: 250px;
    min-height: 0;
  }

  &--card &__column {
    bottom: calc($bottom + #{$gap} + var(--card, #{$card-height}));
  }

  &__tabs {
    flex-shrink: 0;
  }

  &__tab {
    flex: 1;
    min-height: 34px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-control-inner);
    background: transparent;
    color: var(--color-text);
    font-size: 0.84375rem;
    cursor: pointer;

    &:hover {
      background: var(--color-control-hover);
      color: var(--color-lifted);
    }

    &:focus-visible {
      outline: 2px solid var(--color-primary);
      outline-offset: 1px;
    }

    &--on,
    &--on:hover {
      background: rgb(66 139 202 / 22%);
      color: #fff;
    }
  }

  // As the holo viewer's: a dark group of icon buttons on one frame.
  &__group {
    display: flex;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--color-edge);
    border-radius: var(--radius-control);
    background: var(--color-control);
    box-shadow: 0 6px 20px -14px rgb(0 0 0 / 90%);
  }

  &__icon-btn {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-inner);
    background: transparent;
    color: var(--color-text);
    font-size: 14px;
    text-decoration: none;
    cursor: pointer;

    &:hover {
      background: var(--color-control-hover);
      color: var(--color-lifted);
    }

    &:focus-visible {
      outline: 2px solid var(--color-primary);
      outline-offset: 1px;
    }

    &--on {
      background: rgb(66 139 202 / 22%);
      color: #fff;
    }

    &--framed {
      border: 1px solid var(--color-edge);
      border-radius: var(--radius-control);
      background: var(--color-control);
    }
  }

  // The card of what is focused: wide and low, at the bottom left.
  &__card {
    bottom: $bottom;
    left: $gap;
    display: flex;
    align-items: center;
    gap: 18px;
    width: min(560px, calc(100% - #{$gap * 2}));
    padding: 16px 18px;
    box-sizing: border-box;
  }

  &__card-globe {
    flex-shrink: 0;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    background:
      radial-gradient(
        circle at 32% 28%,
        rgb(255 255 255 / 45%) 0%,
        rgb(255 255 255 / 0%) 34%,
        rgb(0 0 0 / 30%) 62%,
        rgb(0 0 0 / 75%) 100%
      ),
      var(--dot-color);
  }

  &__card-glyph {
    flex-shrink: 0;
    width: 44px;
    font-size: 32px;
    color: var(--color-lifted);
  }

  &__card-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  &__card-title {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
  }

  &__card-name {
    margin: 0;
    font-family: Orbitron, sans-serif;
    font-size: 20px;
    font-weight: 400;
    line-height: 1.2;
    color: var(--color-lifted);
  }

  &__micro {
    font-family: Orbitron, sans-serif;
    font-size: 10px;
    letter-spacing: 0.16em;
    line-height: 1.3;
    text-transform: uppercase;
    color: var(--color-text-dim);
  }

  &__facts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 22px;
    margin: 0;

    dd {
      margin: 4px 0 0;
      font-size: 13.5px;
      font-weight: 600;
      line-height: 1.3;
      color: var(--color-lifted);
    }
  }

  // A whole system can hold a hangar's worth of ships: the list scrolls
  // rather than pushing the card off the map.
  &__held {
    margin-top: 10px;

    > div {
      min-width: 0;
    }
  }

  &__held-ships {
    max-height: 132px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;

    li {
      display: flex;
      gap: 6px;
      align-items: center;
    }

    i {
      font-size: 11px;
      color: var(--color-text-dim);
    }
  }

  &__held-view {
    flex: none;
    width: 32px;
    height: 18px;
    object-fit: contain;
    text-align: center;
  }

  &__face {
    flex: none;
    box-sizing: border-box;
    width: 20px;
    height: 20px;
    object-fit: cover;
    border: 1px solid var(--color-edge);
    border-radius: 50%;

    &--online {
      border-color: var(--color-success);
    }
  }

  &__held-share {
    flex: none;
    width: 28px;
    height: 24px;
    margin-left: auto;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;

    &:hover i,
    &--on i {
      color: var(--color-primary);
    }
  }

  &__held-name {
    flex: none;
    max-width: 60%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__held-place {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 400;
    color: var(--color-text-dim);
  }

  // The frame of the app's popover, which the same card opens in everywhere
  // else, over the place it is about.
  &__hover-card {
    position: absolute;
    z-index: $overlay;
    width: max-content;
    max-width: min(340px, calc(100% - 24px));
    border: 1px solid var(--color-edge);
    border-radius: var(--radius-control);
    background: var(--color-gray-darker, #272b30);
    box-shadow: 0 8px 24px rgb(0 0 0 / 45%);
    pointer-events: none;
    animation: starmap-tooltip-in 0.15s ease-out;
  }

  &__hover-note {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 12px;
    font-size: 0.75rem;
    line-height: 1.35;
    color: var(--color-text);

    strong {
      font-weight: 600;
      color: var(--color-lifted);
    }

    &:not(:first-child) {
      border-top: 1px solid var(--color-edge);
    }
  }

  &__group-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;

    li {
      display: flex;
      align-items: center;
      gap: 6px;
    }
  }

  &__hover-hint {
    color: var(--color-text-dim);
  }

  &__footnote {
    position: absolute;
    z-index: $overlay - 1;
    right: $gap;
    bottom: calc($bottom + 24px);
    max-width: 420px;
    margin: 0;
    font-size: 0.71875rem;
    text-align: right;
    color: var(--color-text-dim);
    text-shadow: 0 1px 3px rgb(0 0 0 / 90%);
    pointer-events: none;
  }
}

@keyframes starmap-tooltip-in {
  from {
    opacity: 0;
  }

  to {
    opacity: 1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .starmap__hover-card {
    animation: none;
  }
}

// A small window of its own.
@media (width < 900px) {
  .starmap__rail {
    width: min(#{$rail}, 100%);
  }

  .starmap__card {
    gap: 12px;
    padding: 12px 14px;
  }

  .starmap__footnote {
    display: none;
  }
}
</style>
