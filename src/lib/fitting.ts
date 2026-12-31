// What sits in the slots of a ship, and what a change to one does to the others. The rules
// are those of the editor on fleetyards.net (GPLv3, fleetyards/fleetyards).

export interface Part {
  id: string;
  name: string;
  slug?: string;
  category?: string;
  type?: string;
  subType?: string;
  size?: string;
  gradeLabel?: string;
  itemClassLabel?: string;
  typeData?: Record<string, any>;
  scKey?: string | null;
  /** What it looks like: src/lib/loadoutHolo.ts. */
  holoUrl?: string | null;
}
export interface Slot {
  name: string;
  hardpointId: string;
  category?: string;
  minSize?: number;
  maxSize?: number;
  types: string[];
  editable: boolean;
  /** False: only its stock part fits. */
  swappable?: boolean;
  stock?: Part;
  fitted?: Part;
  emptied?: boolean;
  docked?: { name: string };
  slots: Slot[];
}
interface Port {
  id: string;
  name: string;
  category?: string;
  minSize?: number;
  maxSize?: number;
  types?: string[];
  editable?: boolean;
  component?: Part & { hardpoints?: Port[] };
  hardpoints?: Port[];
}
export interface Module { id: string; name: string; slot?: string | null; stock?: boolean; scKey?: string | null; hardpoints?: Port[] }
export interface Option { component: Part; slots: Slot[] }

export interface Crafted { blueprintId: string; qualities: { position: number; quality: number }[] }
export interface Item { slotPath: string; itemType: "Component" | "ModelModule" | "Empty"; itemId?: string; crafted?: Crafted }

/** By slot path: the names of the slots from the hull down. */
export interface Fit {
  modules: Record<string, string>;
  /** "" for a stock part taken out. Slots left alone keep their stock part and are not in here. */
  parts: Record<string, string>;
  crafted: Record<string, Crafted>;
}
/** A slot as it is now. */
export interface Place { path: string; slot: Slot; part?: Part; crafted: boolean; below: Place[] }

const TAKEN_OUT = "";
const MODULE = "module";

export function fitOf(items: Item[], modules: Module[]): Fit {
  const fit: Fit = { modules: Object.fromEntries(modules.flatMap((m) => (m.stock && m.slot ? [[m.slot, m.id]] : []))), parts: {}, crafted: {} };
  for (const i of items) {
    if (i.itemType === "ModelModule") {
      if (i.itemId) fit.modules[i.slotPath] = i.itemId;
    } else fit.parts[i.slotPath] = i.itemId ?? TAKEN_OUT;
    if (i.crafted) fit.crafted[i.slotPath] = { blueprintId: i.crafted.blueprintId, qualities: i.crafted.qualities.map(({ position, quality }) => ({ position, quality })) };
  }
  return fit;
}

const dropBelow = <T>(all: Record<string, T>, path: string) => Object.fromEntries(Object.entries(all).filter(([p]) => !p.startsWith(`${path}/`)));
const drop = <T>(all: Record<string, T>, path: string) => Object.fromEntries(Object.entries(dropBelow(all, path)).filter(([p]) => p !== path));

/** What sat in the old part goes with it. */
export function put(fit: Fit, { path, slot, part }: Place, id: string | null): Fit {
  if ((id ?? undefined) === part?.id) return fit;
  const next: Fit = { modules: { ...fit.modules }, parts: dropBelow(fit.parts, path), crafted: drop(fit.crafted, path) };
  if (slot.category === MODULE) {
    if (id) next.modules[path] = id;
    else delete next.modules[path];
  } else if (id && id !== slot.stock?.id) next.parts[path] = id;
  else if (!id && slot.stock) next.parts[path] = TAKEN_OUT;
  else delete next.parts[path];
  return next;
}

/** A slot and all that sits in it as they were in another fit. */
export function revert(fit: Fit, to: Fit, path: string): Fit {
  const here = (p: string) => p === path || p.startsWith(`${path}/`);
  const mix = <T>(now: Record<string, T>, was: Record<string, T>) => Object.fromEntries([...Object.entries(now).filter(([p]) => !here(p)), ...Object.entries(was).filter(([p]) => here(p))]);
  return { modules: mix(fit.modules, to.modules), parts: mix(fit.parts, to.parts), crafted: mix(fit.crafted, to.crafted) };
}

/** What is known of the ship: each part, and the slots each brings where it sits. */
export class Known {
  private parts = new Map<string, Part>();
  private brings = new Map<string, Slot[]>();
  constructor(
    readonly hull: Slot[],
    readonly modules: Module[],
  ) {
    this.learn(hull);
    for (const m of modules) {
      this.parts.set(m.id, { id: m.id, name: m.name, category: MODULE, type: "Module", scKey: m.scKey });
      if (m.slot) this.below(m.slot, m.id, (m.hardpoints ?? []).map((p) => this.slotOf(p)));
    }
  }

  private below(path: string, part: string, slots: Slot[]) {
    this.brings.set(`${path}\n${part}`, slots);
  }

  private slotOf(p: Port): Slot {
    if (p.component) this.parts.set(p.component.id, p.component);
    const inside = p.hardpoints?.length ? p.hardpoints : (p.component?.hardpoints ?? []);
    return { name: p.name, hardpointId: p.id, category: p.category, minSize: p.minSize, maxSize: p.maxSize, types: p.types ?? [], editable: p.editable !== false, stock: p.component, slots: inside.map((c) => this.slotOf(c)) };
  }

  /** The slots of the hull or of a saved loadout. */
  learn(slots: Slot[], above = "") {
    for (const s of slots) {
      const path = above + s.name;
      for (const p of [s.stock, s.fitted]) if (p && !this.parts.has(p.id)) this.parts.set(p.id, p);
      const part = s.emptied ? undefined : (s.fitted ?? s.stock);
      if (part) this.below(path, part.id, s.slots);
      this.learn(s.slots, `${path}/`);
    }
  }

  /** An option only names its empty ports: what is known of the part in this slot is worth more. */
  learnOption(path: string, { component, slots }: Option) {
    this.parts.set(component.id, component);
    for (const s of slots) if (s.stock) this.parts.set(s.stock.id, s.stock);
    if (!this.brings.has(`${path}\n${component.id}`)) this.below(path, component.id, slots);
  }

  resolve(fit: Fit, slots = this.hull, above = ""): Place[] {
    return slots.map((slot) => {
      const path = above + slot.name;
      const id = fit.modules[path] ?? fit.parts[path] ?? slot.stock?.id;
      const part = id ? this.parts.get(id) : undefined;
      const inside = slot.docked ? slot.slots : id ? (this.brings.get(`${path}\n${id}`) ?? []) : [];
      return { path, slot, part, crafted: !!part && path in fit.crafted, below: this.resolve(fit, inside, `${path}/`) };
    });
  }
}

export const everyPlace = (places: Place[]): Place[] => places.flatMap((p) => [p, ...everyPlace(p.below)]);

/** As Fleetyards takes it. What sits in a slot that is gone with the part above it is left out, or it would refuse all of it. */
export function itemsOf(fit: Fit, tree: Place[], refused: Set<string>): Item[] {
  const places = new Map(everyPlace(tree).map((p) => [p.path, p]));
  const reached = (path: string) => places.has(path) || Object.keys(fit.modules).some((m) => path.startsWith(`${m}/`));
  const items: Item[] = [
    ...Object.entries(fit.modules).map(([slotPath, itemId]): Item => ({ slotPath, itemType: "ModelModule", itemId })),
    ...Object.entries(fit.parts)
      .filter(([path]) => reached(path))
      .map(([slotPath, itemId]): Item => (itemId === TAKEN_OUT ? { slotPath, itemType: "Empty" } : { slotPath, itemType: "Component", itemId, crafted: fit.crafted[slotPath] })),
  ];
  return items.filter((i) => !refused.has(i.slotPath));
}

export interface Refused { slotPath: string; itemType: Item["itemType"]; itemId?: string; itemName?: string; code: string }
export const REASONS: Record<string, string> = {
  slot_unknown: "the ship no longer has this slot",
  parent_not_fitted: "what it sat in is gone",
  module_not_in_slot: "the module no longer fits this slot",
  component_not_in_slot: "no longer fits this slot",
  slot_not_editable: "the ship now fixes this slot",
  nothing_to_empty: "the slot no longer holds a part to take out",
};
/** Those still in the fit: another pick for the slot settles one. */
export const stillRefused = (all: Refused[], fit: Fit) =>
  all.filter((r) => (r.itemType === "ModelModule" ? fit.modules[r.slotPath] === r.itemId : fit.parts[r.slotPath] === (r.itemType === "Empty" ? TAKEN_OUT : r.itemId)));

// ---- How the slots are listed ---------------------------------------------------
export interface Group { id: string; title: string; places: Place[] }
const GROUPS: { id: string; title: string; categories: string[] }[] = [
  { id: "weapons", title: "Weapons", categories: ["weapons", "weapon_mounts", "turret", "mining_lasers"] },
  { id: "missiles", title: "Missiles and bombs", categories: ["missile_racks", "missiles", "bombs"] },
  { id: "shields", title: "Shields", categories: ["shieldgenerator"] },
  { id: "power", title: "Power plants", categories: ["powerplant"] },
  { id: "coolers", title: "Coolers", categories: ["cooler"] },
  { id: "quantum", title: "Quantum drive", categories: ["quantumdrive"] },
  { id: "radar", title: "Radar", categories: ["radar"] },
  { id: "life", title: "Life support", categories: ["lifesupport"] },
  { id: "blades", title: "Flight blade", categories: ["controller"] },
  { id: "auxiliary", title: "Tractor beams and pods", categories: ["tractor_beams", "ore_pods"] },
];
const FITTED_TYPES = new Set("WeaponGun WeaponMining Turret TurretBase UtilityTurret MissileLauncher BombLauncher Missile Bomb Shield PowerPlant Cooler QuantumDrive JumpDrive Radar LifeSupportGenerator FlightController Module EMP QuantumInterdictionGenerator TractorBeam".split(" "));
const FITTED_CATEGORIES = new Set([...GROUPS.flatMap((g) => g.categories), "jumpdrive", MODULE]);
const HELD: Record<string, string> = { WeaponMining: "mining_lasers", TractorBeam: "tractor_beams", TowingBeam: "tractor_beams", Bomb: "bombs", Missile: "missiles", WeaponGun: "weapons" };

function takesAPart({ category, types }: Slot) {
  if (category === "ore_pods") return true;
  const named = types.filter(Boolean);
  return named.length ? named.some((t) => FITTED_TYPES.has(t)) : !!category && FITTED_CATEGORIES.has(category);
}
const listed = (p: Place): boolean => takesAPart(p.slot) || p.below.some(listed);
const trim = (p: Place): Place => ({ ...p, below: p.below.filter(listed).map(trim) });

/** The game files call several tractor beams salvage heads. */
const typeOf = (p: Part) => (p.type === "SalvageHead" && !p.scKey?.startsWith("salvage_head") ? "TractorBeam" : p.type);

/** A mount goes by what it carries: one with a tractor beam and no gun is no weapon. */
function filedUnder({ slot, below }: Place): string | undefined {
  const held = everyPlace(below).flatMap((p) => (p.part ? (typeOf(p.part) ?? []) : []));
  if (slot.category && !GROUPS.some((g) => g.categories.includes(slot.category!))) return HELD[held.find((t) => HELD[t]) ?? ""] ?? slot.category;
  if (!["turret", "weapon_mounts", "weapons"].includes(slot.category ?? "")) return slot.category;
  const beams = held.some((t) => t === "TractorBeam" || t === "TowingBeam");
  return beams && !held.some((t) => ["WeaponGun", "Missile", "Bomb"].includes(t)) ? "tractor_beams" : slot.category;
}

export function groupsOf(tree: Place[]): Group[] {
  // What a module or a docked vehicle brings is listed with the ship's own.
  const roots = (places: Place[]): Place[] => places.flatMap((p) => (p.slot.category === MODULE || p.slot.docked ? roots(p.below) : [p]));
  const all = roots(tree).filter(listed).map(trim);
  const modules = tree.filter((p) => p.slot.category === MODULE).map((p) => ({ ...p, below: [] }));
  return [{ id: "modules", title: "Modules", places: modules }, ...GROUPS.map(({ id, title, categories }) => ({ id, title, places: all.filter((p) => categories.includes(filedUnder(p) ?? "")) }))].filter((g) => g.places.length);
}

/** `one` names a slot of the group, `colour` marks it, and `holo` is that on the website's hologram. */
export interface Kind { one: string; colour: string; holo?: string }
export const KINDS: Record<string, Kind> = {
  modules: { one: "Module", colour: "#6ea9dc" },
  weapons: { one: "Weapon", colour: "#d9716d", holo: "#c25450" },
  missiles: { one: "Missiles and bombs", colour: "#d88a50", holo: "#c9783f" },
  shields: { one: "Shield generator", colour: "#a797f3", holo: "#9a86f0" },
  power: { one: "Power plant", colour: "#c9a83a", holo: "#c9a83a" },
  coolers: { one: "Cooler", colour: "#46a9b8", holo: "#46a9b8" },
  quantum: { one: "Quantum drive", colour: "#d07fd2", holo: "#c25ec4" },
  radar: { one: "Radar", colour: "#5fb57a", holo: "#4f9e66" },
  life: { one: "Life support", colour: "#d287b0", holo: "#c06a96" },
  blades: { one: "Flight blade", colour: "#a8b3c2", holo: "#a8b3c2" },
  auxiliary: { one: "Tractor beams and pods", colour: "#8fae4a", holo: "#8fae4a" },
};
/** The group of each slot, by path. One that has none by itself belongs to what it sits in: a missile to its rack. */
export function kindsOf(places: Place[], above?: string, found = new Map<string, string>()): Map<string, string> {
  for (const p of places) {
    const category = filedUnder(p) ?? "";
    const kind = isModule(p) ? "modules" : (GROUPS.find((g) => g.categories.includes(category))?.id ?? above);
    if (kind) found.set(p.path, kind);
    kindsOf(p.below, kind === "modules" ? undefined : kind, found);
  }
  return found;
}

const SECTIONS: { id: string; title: string; groups: string[] }[] = [
  { id: "modules", title: "Modules", groups: ["modules"] },
  { id: "travel", title: "Travel and sensors", groups: ["quantum", "radar"] },
  { id: "weapons", title: "Weapons", groups: ["weapons", "auxiliary"] },
  { id: "systems", title: "Shield, power and cooling", groups: ["shields", "coolers", "power", "life", "blades"] },
  { id: "missiles", title: "Missiles and bombs", groups: ["missiles"] },
];
/** The groups that are shown together. */
export function sectionsOf(tree: Place[]): Group[] {
  const groups = groupsOf(tree);
  return SECTIONS.map(({ id, title, groups: held }) => ({ id, title, places: held.flatMap((h) => groups.find((g) => g.id === h)?.places ?? []) })).filter((s) => s.places.length);
}

/** Slots shown as one: the same room with the same in it. `holds`: a mount, listed below what it carries. */
export interface Row { place: Place; places: Place[]; holds: boolean; /** The mount on the hull it is on. */ on?: Place[] }
export function clusters(places: Place[]): Place[][] {
  const found = new Map<string, Place[]>();
  for (const p of places) {
    const key = JSON.stringify(whole(p));
    found.set(key, [...(found.get(key) ?? []), p]);
  }
  return [...found.values()];
}
const MOUNTS = new Set(["Turret", "TurretBase", "UtilityTurret", "MissileLauncher", "BombLauncher"]);
export function rowsOf(places: Place[], on?: Place[]): Row[] {
  const [place] = places;
  const mount = MOUNTS.has(place.part?.type ?? "");
  const inside = clusters(places.flatMap((p) => p.below)).flatMap((c) => rowsOf(c, mount ? (on ?? places) : undefined));
  const holds = mount && inside.some((r) => r.place.part);
  const self = { place, places, holds, on };
  return holds ? [...inside, self] : [self, ...inside];
}

export const locked = ({ slot }: Place) => !slot.editable || slot.swappable === false;
export const isModule = ({ slot }: Place) => slot.category === MODULE;
export const slotTitle = (name: string) =>
  name
    .replace(/^hardpoint_/, "")
    .replace(/_/g, " ")
    .trim()
    .replace(/\b\w/g, (c) => c.toUpperCase());
/** A gun goes by where its mount is: its own slot is the "class 2" of that. Of slots shown as one, what tells them apart is left out. */
export const rowTitle = ({ places, on }: Row) => {
  const all = on ?? places;
  const title = slotTitle(all[0].slot.name);
  return all.length < 2 ? title : title.replace(/\b(Left|Right|Port|Starboard|Attach|\d+)\b/g, "").replace(/\s+/g, " ").trim() || title;
};
export const slotSize = ({ minSize, maxSize }: Slot) => (maxSize === undefined ? "" : minSize !== undefined && minSize !== maxSize ? `S${minSize}–${maxSize}` : `S${maxSize}`);
export const partNote = (p: Part) => [p.size ? `S${p.size}` : null, p.itemClassLabel, p.gradeLabel ? `Grade ${p.gradeLabel}` : null].filter(Boolean).join(" · ");

const room = ({ slot, part }: Place) => [slot.category, [...slot.types].sort(), slot.minSize, slot.maxSize, slot.editable, slot.swappable, part?.name];
const whole = (p: Place): unknown => [room(p), p.crafted, p.below.map(whole)];

/** The slots that are the same as one, itself first: the same room for the same parts, with the same in them and in the same surroundings. */
export function alike(tree: Place[], place: Place): Place[] {
  const keys = new Map<string, Place[]>();
  let mine: Place[] = [];
  const walk = (places: Place[], above: unknown[]) => {
    for (const p of places) {
      const key = JSON.stringify([above, whole(p)]);
      const same = keys.get(key) ?? [];
      same.push(p);
      keys.set(key, same);
      if (p.path === place.path) mine = same;
      walk(p.below, [...above, room(p)]);
    }
  };
  walk(tree, []);
  return isModule(place) || locked(place) ? [place] : [place, ...mine.filter((p) => p.path !== place.path)];
}

/** The slots above one, from the hull down. */
export function above(tree: Place[], path: string): Place[] {
  const p = tree.find((p) => path.startsWith(`${p.path}/`));
  return p ? [p, ...above(p.below, path)] : [];
}
