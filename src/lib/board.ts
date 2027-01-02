// The dashboard's layout: which panels there are, where the player put them,
// how large they are and what they show.
//
// A panel has a column and a width in twelfths, and falls up until it meets the
// ones before it in the list. So a panel that grows pushes others down, never
// sideways.
//
// A board that fits the screen gives every panel a share of its height instead,
// so nothing has to scroll.

import type { TileName } from "../components/TileIcon.vue";
import { DEFAULT_FOOT_TILES, FOOT_TILES, type FootTile } from "./footActions";
import { DEFAULT_TILES, TILES } from "./shipActions";

export const COLUMNS = 12;
export const GAP = 21;
export const MIN_HEIGHT = 110;
/** The heights of a board that fits the screen, in twelfths of it. The low ones are for an upright screen. */
export const SLOTS = [
  { share: 2, title: "Sixth" },
  { share: 3, title: "Quarter" },
  { share: 4, title: "Third" },
  { share: 6, title: "Half" },
  { share: 8, title: "Two thirds" },
  { share: 12, title: "Full" },
] as const;
const SHARES = 12;
/** Panels with a line or two of figures stay this low on a board that fits the screen, and leave the room to the others. */
const LOW: Partial<Record<PanelId, number>> = { surroundings: 76, performance: 156 };
export const isLow = (id: PanelId) => LOW[id] !== undefined;
export const slotsFor = (height: number) => SLOTS.filter((s) => height > 1400 || s.share >= 4);
const MIN_WIDTH = 220;

/** Pictures of the ship come from Fleetyards. */
const PICTURE = "Shows up while you're in a ship that Fleetyards has a picture of.";
const SHIP = "Shows up while you're in a ship.";
const GAME = "Shows up while you're in game.";

/** The sides a ship can be seen from, as src-tauri/src/holo.rs calls them. */
export const VIEWS = [
  { view: "angled", id: "view-angled", title: "Angled view", x: 0 },
  { view: "angled-rear", id: "view-angled-rear", title: "Angled rear", x: 0 },
  { view: "top", id: "view-top", title: "Top view", x: 0 },
  { view: "bottom", id: "view-bottom", title: "Bottom view", x: 0 },
  { view: "side", id: "view-side", title: "Side view", x: 0 },
  { view: "front", id: "view-front", title: "Front view", x: 0 },
  { view: "rear", id: "view-rear", title: "Rear view", x: 0 },
] as const;
export type View = (typeof VIEWS)[number]["view"];

/** `items` can be switched off one by one; `empty` says when there is something to show. */
export const PANELS = [
  { id: "flight", title: "Flight", x: 4, items: ["Heading", "Speed", "Height", "Vertical", "G-force", "Boost"], empty: SHIP },
  { id: "lights", title: "Warnings", x: 8, items: [], empty: GAME },
  { id: "holo", title: "Hologram", x: 0, items: ["Shield ring", "Hull and shields", "Follow the flight"], empty: PICTURE },
  { id: "body", title: "Body", x: 0, items: [], empty: "Shows up while you're out of a ship." },
  { id: "ship", title: "Ship", x: 0, items: ["Hull", "Shields", "Shield sides"], empty: SHIP },
  { id: "actions", title: "Actions", x: 0, items: [], empty: "Shows up while you're in game and it offers any of the buttons you picked." },
  { id: "power", title: "Power", x: 0, items: [], empty: SHIP },
  { id: "weapons", title: "Weapons", x: 0, items: ["Guns", "Countermeasures"], empty: "Shows up in a ship with weapons." },
  { id: "quantum", title: "Quantum travel", x: 4, items: ["Arrival in", "Distance", "Spool", "Calibration", "Fuel"], empty: "Takes the place of the fuel while a route is set." },
  { id: "fuel", title: "Fuel", x: 4, items: ["Hydrogen", "Quantum fuel", "Boost"], empty: "Shows up while you're in a ship. A route takes its place if Quantum travel is on the board." },
  { id: "pulse", title: "Heartbeat", x: 4, items: [], empty: "Shows up while you're in game. Without it, your heartbeat is in the You panel." },
  { id: "surroundings", title: "Surroundings", x: 0, items: ["Air", "Body", "Outside", "Pressure", "Gravity", "Radiation"], empty: GAME },
  { id: "location", title: "Location", x: 4, items: ["Path", "Jurisdiction", "Armistice zone"], empty: GAME },
  { id: "you", title: "You", x: 4, items: ["Health", "Oxygen", "Food", "Water", "Heartbeat", "Injuries", "Outside", "Intoxication", "Crime stat"], empty: GAME },
  { id: "contract", title: "Contracts", x: 8, items: ["Current objective", "Objectives", "Time left", "Rewards", "Other contracts", "Finished"], empty: "Shows up once you accept a contract in the game." },
  { id: "fleet-contracts", title: "Fleet contracts", x: 8, items: ["Yours", "Open"], empty: "Shows up while your fleets on Fleetyards have contracts. Needs a connected account with up-to-date permissions." },
  { id: "markers", title: "Markers", x: 8, items: ["New marker", "Your markers"], empty: "Your markers, and a form for a new one." },
  { id: "performance", title: "Performance", x: 4, items: ["FPS", "Frame time", "Server FPS", "Ping", "Packet loss", "Video memory"], empty: GAME },
  ...VIEWS.map((v) => ({ ...v, items: [], empty: PICTURE })),
] as const satisfies readonly { id: string; title: string; x: number; items: readonly string[]; empty: string }[];

export type PanelId = (typeof PANELS)[number]["id"];

const isView = (id: PanelId) => VIEWS.some((v) => v.id === id);
/** A picture of the ship or the player. */
export const isPicture = (id: PanelId) => id === "holo" || id === "body" || isView(id);
/** Shows what it is without a frame and a heading, so it comes without. */
const isPlain = (id: PanelId) => id === "flight" || id === "surroundings" || id === "lights" || isHolo(id);
/** Can do without a frame. */
export const hasFrameChoice = (id: PanelId) => isPlain(id) || isView(id);
export const isHolo = (id: PanelId) => id === "holo" || id === "body";

/** When a panel is there: src/Dashboard.vue tells a ship from everywhere else. */
export const WHENS = [
  { id: "always", title: "Always" },
  { id: "ship", title: "In a ship" },
  { id: "foot", title: "On foot" },
] as const;
export type When = (typeof WHENS)[number]["id"];
/** The panels that have something to show in a ship and out of one. */
const BOTH: readonly PanelId[] = ["pulse", "surroundings", "location", "you", "contract", "fleet-contracts", "markers", "performance", "actions"];
export const isBoth = (id: PanelId) => BOTH.includes(id);
export const isNow = (c: Pick<Cell, "when">, inShip: boolean) => c.when === "always" || (c.when === "ship") === inShip;

/** Panels that take turns in one place. */
const TURNS: readonly (readonly PanelId[])[] = [["holo", "body"], ["quantum", "fuel"]];

export type Tile = TileName | FootTile;
/** The panels with buttons to pick from. */
const BUTTONS: Partial<Record<PanelId, { all: readonly Tile[]; usual: readonly Tile[] }>> = {
  ship: { all: TILES, usual: DEFAULT_TILES },
  actions: { all: FOOT_TILES, usual: DEFAULT_FOOT_TILES },
};
export const buttonsOf = (id: PanelId): readonly Tile[] => BUTTONS[id]?.all ?? [];

export interface Cell {
  id: PanelId;
  x: number;
  w: number;
  /** In pixels; null is as high as the content. */
  h: number | null;
  /** Its height on a board that fits the screen, one of [`SLOTS`]. */
  share: number;
  hidden: boolean;
  when: When;
  /** With a heading and a background. */
  framed: boolean;
  /** The side the hologram shows first; null: the default view. */
  view: View | null;
  /** The hologram turns by itself. Off, it holds still until dragged. */
  spin: boolean;
  /** The items that are switched off. */
  off: string[];
  /** The buttons of the ship and the actions panel, in their order; none in the others. */
  tiles: Tile[];
}

export interface Board {
  /** Which overlay saved it: 2 since 0.22, when the surroundings went on top without a frame. */
  version: 2;
  /** The panels are as high as their content or as pulled. Otherwise they fill the height of the screen, by their shares. */
  free: boolean;
  cells: Cell[];
}

export interface Box { x: number; w: number; y: number; h: number }

const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v));
const whole = (v: unknown, fallback: number) => (typeof v === "number" && Number.isFinite(v) ? Math.round(v) : fallback);

type Row = [id: PanelId, x: number, w: number, share: number, more?: Partial<Cell>];

const tilesOf = (id: PanelId): Tile[] => [...(BUTTONS[id]?.usual ?? [])];

/** A saved choice of tiles. Up to 0.19 they were items like the others, and only the ones switched off were kept. */
function readTiles(id: PanelId, tiles: unknown, off: unknown): Tile[] {
  if (!Array.isArray(tiles)) return tilesOf(id).filter((t) => !(Array.isArray(off) && off.includes(t)));
  return [...new Set(tiles)].filter((t): t is Tile => buttonsOf(id).includes(t));
}

/** The panels of a layout from top to bottom; the ones it doesn't name are hidden, last. */
function build(rows: Row[]): Board {
  const cell = (id: PanelId, x: number, w = 4, share = 4): Cell => ({ id, x, w, h: null, share, hidden: false, when: "always", framed: !isPlain(id), view: null, spin: false, off: [], tiles: tilesOf(id) });
  const cells = rows.map(([id, x, w, share, more]) => ({ ...cell(id, x, w, share), ...more }));
  const rest = PANELS.filter((p) => !cells.some((c) => c.id === p.id)).map((p) => ({ ...cell(p.id, p.x), hidden: true }));
  return { version: 2, free: false, cells: [...cells, ...rest] };
}

/** The hologram has them already. */
const STATES_ONLY: Partial<Cell> = { off: ["Hull", "Shields", "Shield sides"] };
/** The flight panel has the boost. */
const TANKS_ONLY: Partial<Cell> = { off: ["Boost"] };
const FOOT: Partial<Cell> = { when: "foot" };

export const defaultBoard = (): Board =>
  build([
    ["surroundings", 0, 4, 2],
    ["holo", 0, 4, 6],
    ["body", 0, 4, 6],
    ["ship", 0, 4, 6, STATES_ONLY],
    ["actions", 0, 4, 4, FOOT],
    ["performance", 0, 4, 4, FOOT],
    ["flight", 4, 4, 6],
    ["you", 4, 4, 4],
    ["location", 4, 4, 2, FOOT],
    ["quantum", 4, 4, 4],
    ["fuel", 4, 4, 4, TANKS_ONLY],
    ["lights", 8, 4, 4],
    ["weapons", 8, 4, 4],
    ["contract", 8, 4, 4],
    ["fleet-contracts", 8, 4, 4],
  ]);

/** The layouts the overlay came with up to 0.16.0, before the flight panel: `panel:column+width/height`. */
const FORMER: Record<"default" | "edge-wide" | "edge-tall", string> = {
  default:
    "holo:0+4/6 body:0+4/6 ship:0+4/6 power:0+4/4 weapons:0+4/4 quantum:4+4/4 fuel:4+4/4 pulse:4+4/4 location:4+4/4 you:8+4/6 contract:8+4/6 fleet-contracts:8+4/4 performance:4+4/4",
  "edge-wide":
    "holo:0+2/12 body:0+2/12 ship:2+2/8 power:2+2/4 quantum:4+2/4 fuel:4+2/4 weapons:4+2/4 pulse:6+2/6 location:6+2/6 you:8+2/6 fleet-contracts:8+2/6 contract:10+2/12",
  "edge-tall":
    "holo:0+12/6 body:0+12/6 ship:0+6/2 power:0+6/2 weapons:0+6/2 pulse:0+6/2 location:0+6/2 you:6+6/3 quantum:6+6/2 fuel:6+6/2 contract:6+6/3 fleet-contracts:6+6/2",
};

/** The ones from 0.17 to 0.21, with the surroundings in the middle column. */
const SINCE_FLIGHT: typeof FORMER = {
  default:
    "holo:0+4/6 body:0+4/6 ship:0+4/6 location:0+4/4 performance:0+4/4 flight:4+4/6 pulse:4+4/6 quantum:4+4/4 fuel:4+4/4 weapons:4+4/4 surroundings:4+4/6 lights:8+4/4 you:8+4/4 contract:8+4/4 fleet-contracts:8+4/4",
  "edge-wide":
    "holo:0+2/12 body:0+2/12 flight:2+4/12 pulse:2+4/6 surroundings:2+4/6 lights:6+2/4 ship:6+2/8 location:6+2/4 performance:6+2/4 quantum:8+2/6 fuel:8+2/6 weapons:8+2/6 you:10+2/6 contract:10+2/6 fleet-contracts:10+2/4",
  "edge-tall":
    "flight:0+12/3 pulse:0+12/2 holo:0+6/3 body:0+6/4 ship:6+6/3 surroundings:6+6/4 quantum:0+6/2 fuel:0+6/2 lights:6+6/2 weapons:6+6/2 you:0+6/2 location:0+6/2 contract:6+6/2 fleet-contracts:0+6/2",
};

/** Which of the layouts it still is, if nobody arranged it. */
function formerOf(cells: Cell[], layouts: typeof FORMER) {
  // The actions came later, and were added to what was saved.
  const print = cells.filter((c) => !c.hidden && c.id !== "actions").map((c) => `${c.id}:${c.x}+${c.w}/${c.share}`).join(" ");
  return (Object.keys(layouts) as (keyof typeof FORMER)[]).find((k) => layouts[k] === print);
}
const layoutNow = (former: keyof typeof FORMER) => (former === "default" ? defaultBoard() : presetBoard(former));

const NEW: readonly PanelId[] = ["flight", "lights", "surroundings"];

/** Takes a layout from before the flight panel along: one nobody arranged becomes what it is now. */
function renew(board: Board): Board {
  const old = board.cells.filter((c) => !NEW.includes(c.id));
  const former = formerOf(old, FORMER);
  if (former && !board.free) {
    const now = layoutNow(former);
    // What they chose for the holograms stays.
    return { ...now, cells: now.cells.map((c) => { const o = old.find((p) => p.id === c.id); return o ? { ...c, view: o.view, spin: o.spin } : c; }) };
  }
  // An arranged one gets the instruments on top of their column, where the row of figures was.
  const added = NEW.map((id) => ({ ...board.cells.find((c) => c.id === id)!, hidden: false }));
  return {
    ...board,
    cells: [...added, ...old.map((c) => (c.id === "holo" ? { ...c, off: ["Hull and shields"] } : c))],
  };
}

/** Takes a layout from 0.17 to 0.21 along: in one nobody arranged, the surroundings go to the top. What the panels show stays as chosen. */
function raise(board: Board): Board {
  // They couldn't be without a frame, so that they have one tells nothing.
  const cells = board.cells.map((c) => (c.id === "surroundings" ? { ...c, framed: false } : c));
  const former = formerOf(cells, SINCE_FLIGHT);
  if (!former || board.free) return { ...board, cells };
  return {
    ...board,
    cells: layoutNow(former).cells.map((c) => {
      const { framed, view, spin, off, tiles } = cells.find((o) => o.id === c.id)!;
      return { ...c, framed, view, spin, off, tiles };
    }),
  };
}

/** A saved layout. What it doesn't know, such as a panel added since, is as in the default one. */
export function readBoard(json: string | null): Board {
  const board = defaultBoard();
  let saved: { version?: unknown; free?: unknown; fit?: unknown; cells?: unknown } | null = null;
  try {
    saved = JSON.parse(json ?? "null");
  } catch {
    /* as if there were none */
  }
  if (!saved || typeof saved !== "object") return board;
  const known = (v: unknown, all: readonly string[]) => (Array.isArray(v) ? all.filter((i) => v.includes(i)) : []);
  const cells: Cell[] = [];
  for (const c of Array.isArray(saved.cells) ? saved.cells : []) {
    const panel = PANELS.find((p) => p.id === c?.id);
    if (!panel || cells.some((o) => o.id === panel.id)) continue;
    const w = clamp(whole(c.w, 4), 1, COLUMNS);
    cells.push({
      id: panel.id,
      w,
      x: clamp(whole(c.x, panel.x), 0, COLUMNS - w),
      h: typeof c.h === "number" ? Math.max(MIN_HEIGHT, whole(c.h, MIN_HEIGHT)) : null,
      share: SLOTS.find((s) => s.share === c.share)?.share ?? board.cells.find((o) => o.id === panel.id)!.share,
      hidden: c.hidden === true,
      when: (isBoth(panel.id) && WHENS.find((v) => v.id === c.when)?.id) || "always",
      // Up to 0.16.0 only `bare` was kept, and off unless asked for: that tells nothing about the ones that now come without.
      framed: !hasFrameChoice(panel.id) || (typeof c.framed === "boolean" ? c.framed : !isPlain(panel.id) && c.bare !== true),
      view: (panel.id === "holo" && VIEWS.find((v) => v.view === c.view)?.view) || null,
      spin: c.spin === true && isHolo(panel.id),
      off: known(c.off, panel.items),
      tiles: readTiles(panel.id, c.tiles, c.off),
    });
  }
  // Up to 0.16.0, `fit` was off unless asked for: only heights the player pulled show that they want it so.
  const free = typeof saved.free === "boolean" ? saved.free : saved.fit !== true && cells.some((c) => c.h !== null);
  const read: Board = { version: 2, free, cells: [...cells, ...board.cells.filter((c) => !cells.some((o) => o.id === c.id))] };
  if (cells.length && !cells.some((c) => c.id === "flight")) return renew(read);
  return saved.version === 2 ? read : raise(read);
}

/** Layouts made for one screen, picked in the customize bar. */
export const PRESETS = [
  { id: "edge-wide", title: "Xeneon Edge, wide", shape: "wide" },
  { id: "edge-tall", title: "Xeneon Edge, tall", shape: "tall" },
] as const;
export type Preset = (typeof PRESETS)[number]["id"];

/**
 * A layout for a CORSAIR Xeneon Edge, 2560×720, that fills it without scrolling.
 * Wide, the flight instruments stand between the hologram and the warning lights. Tall, they are on top and the rest
 * stand in two columns under them.
 */
export function presetBoard(preset: Preset): Board {
  return build(
    preset === "edge-wide"
      ? [
          ["surroundings", 0, 2, 2],
          ["holo", 0, 2, 12],
          ["body", 0, 2, 12],
          ["flight", 2, 4, 12],
          ["lights", 6, 2, 4],
          ["ship", 6, 2, 8, STATES_ONLY],
          ["actions", 6, 2, 8, FOOT],
          ["performance", 6, 2, 4, FOOT],
          ["location", 8, 2, 4, FOOT],
          ["quantum", 8, 2, 4],
          ["fuel", 8, 2, 4, TANKS_ONLY],
          ["weapons", 8, 2, 4],
          ["contract", 8, 2, 4],
          ["you", 10, 2, 8],
          ["fleet-contracts", 10, 2, 4],
        ]
      : [
          ["flight", 0, 12, 3],
          ["surroundings", 0, 12, 2],
          ["holo", 0, 6, 3],
          ["body", 0, 6, 4],
          ["ship", 6, 6, 3, STATES_ONLY],
          ["actions", 6, 6, 3, FOOT],
          ["location", 6, 6, 2, FOOT],
          ["quantum", 0, 6, 2],
          ["fuel", 0, 6, 2, TANKS_ONLY],
          ["lights", 6, 6, 2],
          ["weapons", 6, 6, 2],
          ["you", 0, 6, 3],
          ["contract", 6, 6, 2],
          ["fleet-contracts", 0, 6, 2],
        ],
  );
}

/** What there is before the player arranges anything, by the Xeneon Edge it is on, if any. */
export const startBoard = (edge: "wide" | "tall" | null): Board => (edge ? presetBoard(PRESETS.find((p) => p.shape === edge)!.id) : defaultBoard());

/** The player never arranged anything. */
export function isUntouched(board: Board): boolean {
  // Both read back, so the fields stand in the same order.
  const [own, untouched] = [board, defaultBoard()].map((b) => JSON.stringify(readBoard(JSON.stringify(b))));
  return own === untouched;
}

export type Size = "wide" | "medium" | "narrow";
export const sizeOf = (width: number): Size => (width >= 942 ? "wide" : width >= 621 ? "medium" : "narrow");

/** The fewest columns a panel is still readable in. */
export const minColumns = (width: number) => clamp(Math.ceil((MIN_WIDTH + GAP) / ((width + GAP) / COLUMNS)), 1, COLUMNS);

/** The cells as they fit the width: as saved, in two halves, or one below the other. */
export function fit(cells: Cell[], width: number): Cell[] {
  const size = sizeOf(width);
  const min = minColumns(width);
  return cells.map((c) => {
    if (size === "narrow") return { ...c, x: 0, w: COLUMNS };
    if (size === "medium") return c.w > 6 ? { ...c, x: 0, w: COLUMNS } : { ...c, x: c.x + c.w / 2 < 6 ? 0 : 6, w: 6 };
    const w = Math.max(c.w, min);
    return { ...c, w, x: Math.min(c.x, COLUMNS - w) };
  });
}

/** Takes out the columns nobody uses, so the others share the whole width. */
export function squeeze(cells: Cell[]): { cells: Cell[]; columns: number } {
  const used = Array.from({ length: COLUMNS }, (_, i) => cells.some((c) => i >= c.x && i < c.x + c.w));
  const columns = used.filter(Boolean).length;
  if (!columns) return { cells, columns: COLUMNS };
  return { cells: cells.map((c) => ({ ...c, x: used.slice(0, c.x).filter(Boolean).length })), columns };
}

/** Where every cell ends up, `y` and `h` in pixels. */
export function place(cells: Cell[], height: (c: Cell) => number): Map<PanelId, Box> {
  const bottom = new Array<number>(COLUMNS).fill(0);
  const boxes = new Map<PanelId, Box>();
  for (const c of cells) {
    const y = Math.max(...bottom.slice(c.x, c.x + c.w));
    const h = height(c);
    bottom.fill(y + h + GAP, c.x, c.x + c.w);
    boxes.set(c.id, { x: c.x, w: c.w, y, h });
  }
  return boxes;
}

/**
 * The same on a board that fits the screen, `height` high. The panels over and
 * under each other share it: more than fits makes them all lower, and one that
 * isn't `there` right now leaves its share to the others. The low ones only take
 * what they need. Lower than
 * [`MIN_HEIGHT`] none gets, and the board scrolls after all.
 */
export function placeSlots(cells: Cell[], height: number, there: (c: Cell) => boolean): Map<PanelId, Box> {
  const twin = (c: Cell) => !there(c) && cells.some((o) => o !== c && there(o) && TURNS.some((t) => t.includes(c.id) && t.includes(o.id)));
  const all = cells.filter((c) => !twin(c));
  /** The longest pile of shares over or under a cell. */
  const pile = (c: Cell, among: Cell[], by: -1 | 1): number => {
    const next = by < 0 ? among.slice(0, among.indexOf(c)) : among.slice(among.indexOf(c) + 1);
    return next.reduce((most, o) => (meet(o, c) ? Math.max(most, o.share + pile(o, among, by)) : most), 0);
  };
  /** The same for the ones that are there: the shares in that pile, and the pixels of the low ones in it. */
  const under = (c: Cell): { shares: number; fixed: number } =>
    present.slice(present.indexOf(c) + 1).reduce(
      (most, o) => {
        if (!meet(o, c)) return most;
        const rest = under(o);
        const low = LOW[o.id];
        const all = low ? { shares: rest.shares, fixed: rest.fixed + low + GAP } : { shares: rest.shares + o.share, fixed: rest.fixed };
        return all.shares * unit + all.fixed > most.shares * unit + most.fixed ? all : most;
      },
      { shares: 0, fixed: 0 },
    );
  const present = all.filter(there);
  const unit = (height + GAP) / SHARES;
  const bottom = new Array<number>(COLUMNS).fill(0);
  const boxes = new Map<PanelId, Box>();
  for (const c of present) {
    const y = Math.max(...bottom.slice(c.x, c.x + c.w));
    const end = Math.min(SHARES, pile(c, all, -1) + c.share + pile(c, all, 1)) * unit;
    const { shares, fixed } = under(c);
    const h = LOW[c.id] ?? Math.max(MIN_HEIGHT, Math.round(((end - y - fixed) * c.share) / (c.share + shares)) - GAP);
    bottom.fill(y + h + GAP, c.x, c.x + c.w);
    boxes.set(c.id, { x: c.x, w: c.w, y, h });
  }
  return boxes;
}

const meet = (a: { x: number; w: number }, b: { x: number; w: number }) => a.x < b.x + b.w && b.x < a.x + a.w;

/** Puts a cell where it was dropped: before the first one in its way whose middle is below `top`. Only the ones on the board can be in its way. */
export function drop(cells: Cell[], id: PanelId, x: number, top: number, boxesOf: (cells: Cell[]) => Map<PanelId, Box>, onBoard: (c: Cell) => boolean): Cell[] {
  const old = cells.find((c) => c.id === id)!;
  const moved = { ...old, x: clamp(x, 0, COLUMNS - old.w) };
  const others = cells.filter((c) => c.id !== id);
  const shown = others.filter(onBoard);
  const boxes = boxesOf(others);
  const inWay = shown.filter((c) => boxes.has(c.id) && meet(c, moved));
  const next = inWay.find((c) => {
    const b = boxes.get(c.id)!;
    return top < b.y + b.h / 2;
  });
  const last = inWay.at(-1);
  const at = next ? others.indexOf(next) : last ? others.indexOf(last) + 1 : others.length;
  return [...others.slice(0, at), moved, ...others.slice(at)];
}

/** One step up or down, past the next cell in its way. */
export function shift(cells: Cell[], id: PanelId, by: -1 | 1, onBoard: (c: Cell) => boolean): Cell[] {
  const from = cells.findIndex((c) => c.id === id);
  let to = from + by;
  while (cells[to] && (!onBoard(cells[to]) || !meet(cells[to], cells[from]))) to += by;
  if (!cells[to]) return cells;
  const next = [...cells];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}
