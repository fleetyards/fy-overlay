// The ships on the target page. The game doesn't tell what the player has
// targeted, so they pick them, and all there is to show is their data.
import { computed, ref, shallowRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { humanize, loadDataset, type Channel, type Item } from "./data";
import { get } from "./stats";

export interface HullPart {
  key: string;
  label: string;
  health: number;
  vital: boolean;
}

// What the item data calls the parts worth aiming at. The others are flaps and covers.
const PARTS = ["vital", "secondary", "breakable"];

/** The parts of the hull with their health, the vital ones first. */
export function hullParts(ship: Item): HullPart[] {
  const parts = get(ship, "metrics.hullParts");
  if (!Array.isArray(parts)) return [];
  return parts
    .filter((p) => p && typeof p.name === "string" && typeof p.health === "number" && p.health > 0 && PARTS.includes(p.category))
    .map((p, i) => ({ key: `${i}:${p.name}`, label: humanize(p.name.replace(/^dbr_/i, "")), health: p.health, vital: p.category === "vital" }))
    .sort((a, b) => Number(b.vital) - Number(a.vital) || b.health - a.health);
}

const TARGETS = "fy-overlay.targets";

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function readTargets(): string[] {
  try {
    const saved: unknown = JSON.parse(read(TARGETS) ?? "[]");
    return Array.isArray(saved) ? [...new Set(saved.filter((s): s is string => typeof s === "string"))] : [];
  } catch {
    return [];
  }
}

// Outside the page, so they are still there after a look at another one.
const ships = shallowRef<Item[]>([]);
/** In the order they were added. */
const slugs = ref(readTargets());
/** The one whose details show. */
const shown = ref<string | null>(slugs.value[0] ?? null);
const loading = ref(false);
const error = ref<string | null>(null);

const targets = computed(() => {
  const bySlug = new Map(ships.value.map((s) => [s.slug, s]));
  return slugs.value.flatMap((s) => bySlug.get(s) ?? []);
});
/** The first one stands in for a ship this game version doesn't have. */
const current = computed(() => targets.value.find((t) => t.slug === shown.value) ?? targets.value[0]);

async function load() {
  if (loading.value) return;
  loading.value = true;
  error.value = null;
  try {
    // The same game version as in the quick search.
    const channel: Channel = read("fy-overlay.channel") === "ptu" ? "ptu" : "live";
    ships.value = (await loadDataset(channel)).items.filter((i) => i.kind === "model");
  } catch (e) {
    error.value = String(e);
  } finally {
    loading.value = false;
  }
}

function save(next: string[]) {
  slugs.value = next;
  try {
    localStorage.setItem(TARGETS, JSON.stringify(next));
  } catch {
    /* then they last until the overlay closes */
  }
}

function add(ship: Item) {
  if (!slugs.value.includes(ship.slug)) save([...slugs.value, ship.slug]);
  shown.value = ship.slug;
}

function remove(ship: Item) {
  // The next one takes its place, else the one before.
  if (current.value?.slug === ship.slug) {
    const at = targets.value.indexOf(ship);
    shown.value = (targets.value[at + 1] ?? targets.value[at - 1])?.slug ?? null;
  }
  save(slugs.value.filter((s) => s !== ship.slug));
}

function clear() {
  shown.value = null;
  save([]);
}

/** The data of the ship with this class name. `unknown` once Fleetyards turns out not to have it. */
export function useOwnModel(className: () => string | null) {
  const slug = ref<string | null>();
  watch(
    className,
    async (name) => {
      slug.value = undefined;
      if (!name) return;
      const found = await invoke<{ slug: string } | null>("holo_ship", { className: name }).catch(() => null);
      if (className() === name) slug.value = found?.slug ?? null;
    },
    { immediate: true },
  );
  const mine = computed(() => ships.value.find((s) => s.slug === slug.value));
  const unknown = computed(() => slug.value !== undefined && !!ships.value.length && !mine.value);
  return { mine, unknown };
}

export function useTargets() {
  void load();
  return { ships, targets, current, shown, loading, error, load, add, remove, clear };
}
