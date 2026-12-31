// The loadouts of one ship on Fleetyards and the one being edited, as src-tauri/src/hangar.rs loads and saves them.
import { computed, markRaw, reactive, ref, shallowReactive, shallowRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { alike, everyPlace, fitOf, itemsOf, Known, put, revert, sectionsOf, stillRefused, type Fit, type Item, type Module, type Option, type Place, type Refused, type Slot } from "./fitting";
import type { HangarShip } from "./hangar";

export interface Loadout {
  id: string;
  name: string;
  active: boolean;
  kind: "fleetyards" | "link";
  /** The game's own: it can be flown and copied, not changed. */
  system: boolean;
  url?: string;
  items: Item[];
}
/** A loadout as it is saved, slot by slot. */
export interface Opened { tree: Place[]; stock: Place[]; refused: Refused[] }
/** A slot that is another than before, and those that changed the same way. */
export interface Swap { was?: Place; now: Place; places: Place[] }
interface Draft { id: string | null; name: string; savedName: string; fit: Fit; saved: Fit; known: Known; refused: Refused[]; created?: boolean }

/** By ship. An edit outlasts a look at another tab. */
const drafts = shallowReactive(new Map<string, Draft>());
export const isEditing = (ship: HangarShip) => drafts.has(ship.id);

export function useLoadouts(ship: HangarShip) {
  const loadouts = shallowRef<Loadout[] | null>(null);
  const problem = ref<string | null>(null);
  const busy = ref(false);

  async function load() {
    try {
      loadouts.value = await invoke<Loadout[]>("ship_loadouts", { vehicleId: ship.id });
    } catch (e) {
      problem.value = String(e);
    }
  }
  async function run(act: () => Promise<unknown>): Promise<boolean> {
    if (busy.value) return false;
    busy.value = true;
    problem.value = null;
    try {
      await act();
      return true;
    } catch (e) {
      problem.value = String(e);
      return false;
    } finally {
      busy.value = false;
    }
  }
  const change = (cmd: string, args: Record<string, unknown>) =>
    run(async () => {
      await invoke(cmd, { vehicleId: ship.id, ...args });
      await load();
    });

  let fitting: Promise<{ slots: Slot[]; modules: Module[] | null }> | null = null;
  /** The ship as it comes, or with a loadout on top. */
  async function read(from: Loadout | null) {
    fitting ??= invoke<{ slots: Slot[]; modules: Module[] | null }>("ship_fitting", { slug: ship.slug });
    const { slots, modules } = await fitting.catch((e) => {
      fitting = null;
      throw e;
    });
    const fitted = from && (await invoke<{ slots: Slot[]; problems: Refused[] }>("ship_loadout", { vehicleId: ship.id, loadoutId: from.id }));
    const known = new Known(slots, modules ?? []);
    if (fitted) known.learn(fitted.slots);
    return { known, fit: fitOf(from?.items ?? [], known.modules), stock: fitOf([], known.modules), refused: fitted?.problems ?? [] };
  }

  // ---- Looking at one ------------------------------------------------------------
  const opened = shallowRef<Opened | null>(null);
  const unread = ref<string | null>(null);
  let asked = 0;
  async function show(l: Loadout | null) {
    const mine = ++asked;
    unread.value = null;
    try {
      const { known, fit, stock, refused } = await read(l);
      if (mine === asked) opened.value = { tree: known.resolve(fit), stock: known.resolve(stock), refused };
    } catch (e) {
      if (mine !== asked) return;
      opened.value = null;
      unread.value = String(e);
    }
  }

  // ---- Editing -----------------------------------------------------------------
  const draft = computed(() => drafts.get(ship.id) ?? null);
  /** Opens a loadout, a copy of one, or the ship as it comes. */
  const edit = (from: Loadout | null, copy = false) =>
    run(async () => {
      const { known, fit, refused } = await read(from);
      const name = from && !copy ? from.name : "";
      drafts.set(ship.id, reactive({ id: from && !copy ? from.id : null, name, savedName: name, fit, saved: fit, known: markRaw(known), refused }) as Draft);
    });
  const close = () => drafts.delete(ship.id);

  /** Counts what the draft learns of parts, which the maps in it don't tell. */
  const learned = ref(0);
  const tree = computed(() => (learned.value, draft.value ? draft.value.known.resolve(draft.value.fit) : []));
  const savedTree = computed(() => (learned.value, draft.value ? draft.value.known.resolve(draft.value.saved) : []));
  const sections = computed(() => sectionsOf(tree.value));
  const refused = computed(() => (draft.value ? stillRefused(draft.value.refused, draft.value.fit) : []));
  const before = computed(() => new Map(everyPlace(savedTree.value).map((p) => [p.path, p])));
  const isChanged = (p: Place) => {
    const was = before.value.get(p.path);
    return was?.part?.id !== p.part?.id || was?.crafted !== p.crafted;
  };
  const changed = computed(() => !!draft.value && (draft.value.name.trim() !== draft.value.savedName || everyPlace(tree.value).some(isChanged) || everyPlace(savedTree.value).length !== everyPlace(tree.value).length));

  /** What was put into a slot from the hull down: what came with a part is not told again. */
  const swaps = computed(() => {
    const found = new Map<string, Swap>();
    const walk = (places: Place[]) => {
      for (const now of places) {
        if (!isChanged(now)) {
          walk(now.below);
          continue;
        }
        const was = before.value.get(now.path);
        const key = JSON.stringify([was?.part?.id, was?.crafted, now.part?.id, now.crafted, now.slot.category]);
        const alike = found.get(key);
        if (alike) alike.places.push(now);
        else found.set(key, { was, now, places: [now] });
      }
    };
    walk(tree.value);
    return [...found.values()];
  });
  function undo(swap: Swap) {
    const d = draft.value;
    if (d) d.fit = swap.places.reduce((fit, p) => revert(fit, d.saved, p.path), d.fit);
  }

  const same = (place: Place) => alike(tree.value, place);
  function fitPart(places: Place[], option: Option | null) {
    const d = draft.value;
    if (!d) return;
    for (const place of places) {
      if (option) d.known.learnOption(place.path, option);
      d.fit = put(d.fit, place, option?.component.id ?? null);
    }
    learned.value++;
  }
  function fitModule(place: Place, id: string | null) {
    if (draft.value) draft.value.fit = put(draft.value.fit, place, id);
  }

  /** The saved loadout's id, or null. The editor stays open: it has to tell the id first. */
  async function save(): Promise<string | null> {
    let id: string | null = null;
    await run(async () => {
      const d = draft.value;
      if (!d) return;
      const items = itemsOf(d.fit, tree.value, new Set(refused.value.map((r) => r.slotPath)));
      if (!d.id) d.created = true;
      const saved = await invoke<Loadout>("ship_loadout_save", { vehicleId: ship.id, loadoutId: d.id, loadout: { name: d.name.trim(), items } });
      // Kept in case the next step fails: saving again must not create another.
      d.id = saved.id;
      // A first loadout is flown, as on the website; it never takes the place of another by itself.
      if (d.created && loadouts.value && !loadouts.value.some((l) => l.active)) await invoke("ship_loadout_fly", { vehicleId: ship.id, loadoutId: saved.id, on: true });
      id = saved.id;
      await load();
    });
    return id;
  }

  return {
    loadouts, problem, busy, load, opened, unread, show, draft, edit, close, tree, savedTree, sections, refused, changed, isChanged, swaps, undo, same, fitPart, fitModule, save,
    fly: (l: Loadout, on: boolean) => change("ship_loadout_fly", { loadoutId: l.id, on }),
    remove: (l: Loadout) => change("ship_loadout_delete", { loadoutId: l.id }),
  };
}
