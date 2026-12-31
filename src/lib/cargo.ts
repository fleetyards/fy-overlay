// What a ship carries: its inventory on Fleetyards, as src-tauri/src/hangar.rs reads and changes it.
import { ref, shallowRef, watch, type Ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

export interface Crafted { blueprint: { id: string; name: string }; qualities: Record<string, unknown> }
export interface Placement { hold: string; x: number; y: number; z: number; rotated: boolean; size: number }
/** One lot: a position has one for each grade and each way it was crafted, all with the position's id. */
export interface Lot {
  id: string;
  slug: string;
  name: string;
  category: string;
  unit: Unit;
  quality?: number | null;
  netQuantity: number;
  volumeScu: number | null;
  item: { id: string; type: string; slug: string | null } | null;
  crafted?: Crafted;
  placements?: Placement[];
}
export interface LogEntry {
  id: string;
  name: string;
  category: string;
  quantity: number;
  unit: Unit;
  entryType: "deposit" | "withdrawal";
  quality: number | null;
  notes: string | null;
  transferId: string | null;
  createdAt: string;
}
export interface Cargo {
  inventory: { id: string | null; entriesCount: number; totalVolumeScu: number; unmeasuredCount: number };
  stock: Lot[];
  entries: LogEntry[];
}
export interface Goods { id: string; name: string; type: string; equipmentType: string | null; counted: boolean }
export interface NewEntry {
  name: string;
  category: string;
  quantity: number;
  unit: Unit;
  entryType: "deposit" | "withdrawal";
  quality: number | null;
  notes?: string;
  itemType?: string;
  itemId?: string;
  craftedBlueprintId?: string;
  craftedQualities?: Record<string, unknown>;
}
export type Unit = "scu" | "units";

export const CATEGORIES: Record<string, string> = {
  commodity: "Commodity",
  component: "Ship component",
  weapon: "Weapon",
  armor: "Armor",
  clothing: "Clothing",
  tool: "Tool",
  container: "Container",
  equipment: "Equipment",
  ammunition: "Ammunition",
  consumable: "Consumable",
  other: "Other",
};

/** The first category a type of equipment belongs to, as the website files it. */
const EQUIPMENT: [string, string[]][] = [
  ["weapon", ["weapon"]],
  ["armor", ["armor", "undersuit"]],
  ["clothing", ["clothing"]],
  ["tool", ["tool", "mining_gadget", "hacking_tool"]],
  ["container", ["container"]],
  ["ammunition", ["weapon_attachment"]],
  ["equipment", ["medical"]],
  ["consumable", ["sustenance", "medical"]],
  ["other", ["carryable", "flair"]],
];
export const categoryOf = (g: Goods, searched: string) =>
  g.type === "Equipment" ? (EQUIPMENT.find(([, types]) => types.includes(g.equipmentType ?? ""))?.[0] ?? "equipment") : searched;

/** Fleetyards refuses any other unit. */
export function unitsOf(category: string, counted = false): Unit[] {
  if (category === "other") return ["scu", "units"];
  if (category === "commodity") return counted ? ["scu", "units"] : ["scu"];
  return ["units"];
}

export const amount = (n: number, unit: Unit) => `${n.toLocaleString("en", { maximumFractionDigits: 4 })}${unit === "scu" ? " SCU" : ""}`;
export const lotKey = (l: Lot) => JSON.stringify([l.id, l.quality ?? null, l.crafted?.blueprint.id ?? null, Object.entries(l.crafted?.qualities ?? {}).sort(([a], [b]) => a.localeCompare(b))]);
export const lotNote = (l: Lot) => (l.crafted ? "Crafted" : l.quality != null && l.category === "commodity" ? `Quality ${l.quality}` : null);

/** A withdrawal names the lot it comes out of, or it would leave that lot as it is. */
export function withdrawal(l: Lot, quantity: number): NewEntry {
  const entry: NewEntry = { name: l.name, category: l.category, unit: l.unit, quantity, entryType: "withdrawal", quality: l.quality ?? null };
  if (l.crafted && l.item) {
    Object.assign(entry, { itemType: l.item.type, itemId: l.item.id, craftedBlueprintId: l.crafted.blueprint.id, craftedQualities: l.crafted.qualities });
  }
  return entry;
}

export function useCargo(vehicleId: Ref<string>) {
  const cargo = shallowRef<Cargo | null>(null);
  const problem = ref<string | null>(null);
  const busy = ref(false);
  let asked = 0;

  async function load() {
    const mine = ++asked;
    const id = vehicleId.value;
    try {
      const found = await invoke<Cargo>("ship_cargo", { vehicleId: id });
      if (mine === asked) cargo.value = found;
    } catch (e) {
      if (mine === asked) problem.value = String(e);
    }
  }

  async function change(cmd: string, args: Record<string, unknown> = {}): Promise<boolean> {
    if (busy.value) return false;
    busy.value = true;
    problem.value = null;
    const id = vehicleId.value;
    try {
      await invoke(cmd, { vehicleId: id, ...args });
      if (id === vehicleId.value) await load();
      return true;
    } catch (e) {
      if (id === vehicleId.value) problem.value = String(e);
      return false;
    } finally {
      busy.value = false;
    }
  }

  watch(
    vehicleId,
    () => {
      cargo.value = null;
      problem.value = null;
      load();
    },
    { immediate: true },
  );

  return {
    cargo,
    problem,
    busy,
    load,
    change,
    add: (entry: NewEntry) => change("ship_cargo_add", { entry }),
    undo: (entryId: string) => change("ship_cargo_undo", { entryId }),
    clear: () => change("ship_cargo_clear"),
  };
}
