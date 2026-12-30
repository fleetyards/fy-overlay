// The dashboard's layout: which panels there are, where the player put them,
// how large they are and what they show.
//
// A panel has a column and a width in twelfths, and falls up until it meets the
// ones before it in the list. So a panel that grows pushes others down, never
// sideways.
//
// A board that fits the screen gives every panel a share of its height instead,
// so nothing has to scroll.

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
export const slotsFor = (height: number) => SLOTS.filter((s) => height > 1400 || s.share >= 4);
const MIN_WIDTH = 220;

export const TILES = ["Speed", "Altitude", "Vertical", "Heading", "G-force", "Mode"];
/** The metrics in their place while the player is out of a ship. */
export const FOOT_TILES = ["Pulse", "Body", "Outside", "Gravity", "Radiation", "Stance"];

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
  { id: "holo", title: "Hologram", x: 0, items: [], empty: PICTURE },
  { id: "body", title: "Body", x: 0, items: [], empty: "Shows up while you're out of a ship." },
  { id: "ship", title: "Ship", x: 0, items: ["Hull", "Shields", "Shield sides", "Warnings", "Gear", "Doors", "Lights"], empty: SHIP },
  { id: "power", title: "Power", x: 0, items: [], empty: SHIP },
  { id: "weapons", title: "Weapons", x: 0, items: ["Guns", "Countermeasures"], empty: "Shows up in a ship with weapons." },
  { id: "quantum", title: "Quantum travel", x: 4, items: ["Arrival in", "Distance", "Spool", "Calibration"], empty: "Shows up in a ship with a quantum drive." },
  { id: "fuel", title: "Fuel and boost", x: 4, items: ["Hydrogen", "Quantum fuel", "Boost"], empty: SHIP },
  { id: "pulse", title: "Heartbeat", x: 4, items: [], empty: GAME },
  { id: "location", title: "Location", x: 4, items: ["Path", "Jurisdiction", "Armistice zone"], empty: GAME },
  { id: "you", title: "You", x: 8, items: ["Health", "Oxygen", "Food", "Water", "Injuries", "Outside", "Intoxication", "Crime stat"], empty: GAME },
  { id: "contract", title: "Contracts", x: 8, items: ["Current objective", "Objectives", "Time left", "Rewards", "Other contracts", "Finished"], empty: "Shows up once you accept a contract in the game." },
  { id: "fleet-contracts", title: "Fleet contracts", x: 8, items: ["Yours", "Open"], empty: "Shows up while your fleets on Fleetyards have contracts. Needs a connected account with up-to-date permissions." },
  { id: "performance", title: "Performance", x: 4, items: ["FPS", "Frame time", "Server FPS", "Ping", "Packet loss", "Video memory"], empty: GAME },
  ...VIEWS.map((v) => ({ ...v, items: [], empty: PICTURE })),
] as const satisfies readonly { id: string; title: string; x: number; items: readonly string[]; empty: string }[];

export type PanelId = (typeof PANELS)[number]["id"];

const isView = (id: PanelId) => VIEWS.some((v) => v.id === id);
/** A picture of the ship, which can do without the panel around it. */
export const isPicture = (id: PanelId) => id === "holo" || id === "body" || isView(id);
export const isHolo = (id: PanelId) => id === "holo" || id === "body";

export interface Cell {
  id: PanelId;
  x: number;
  w: number;
  /** In pixels; null is as high as the content. */
  h: number | null;
  /** Its height on a board that fits the screen, one of [`SLOTS`]. */
  share: number;
  hidden: boolean;
  /** Without a heading and a background. */
  bare: boolean;
  /** The side the hologram shows first; null: the default view. */
  view: View | null;
  /** The hologram turns by itself. Off, it holds still until dragged. */
  spin: boolean;
  /** The items that are switched off. */
  off: string[];
}

export interface Board {
  /** The panels are as high as their content or as pulled. Otherwise they fill the height of the screen, by their shares. */
  free: boolean;
  tilesOff: string[];
  cells: Cell[];
}

export interface Box { x: number; w: number; y: number; h: number }

const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v));
const whole = (v: unknown, fallback: number) => (typeof v === "number" && Number.isFinite(v) ? Math.round(v) : fallback);

const TALL: readonly PanelId[] = ["holo", "body", "ship", "you", "contract"];

export const defaultBoard = (): Board => ({
  free: false,
  tilesOff: [],
  cells: PANELS.map(({ id, x }) => ({ id, x, w: 4, h: null, share: TALL.includes(id) ? 6 : 4, hidden: isView(id), bare: false, view: null, spin: false, off: [] })),
});

/** A saved layout. What it doesn't know, such as a panel added since, is as in the default one. */
export function readBoard(json: string | null): Board {
  const board = defaultBoard();
  let saved: { free?: unknown; fit?: unknown; tilesOff?: unknown; cells?: unknown } | null = null;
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
      bare: c.bare === true && isPicture(panel.id),
      view: (panel.id === "holo" && VIEWS.find((v) => v.view === c.view)?.view) || null,
      spin: c.spin === true && isHolo(panel.id),
      off: known(c.off, panel.items),
    });
  }
  // Up to 0.16.0, `fit` was off unless asked for: only heights the player pulled show that they want it so.
  const free = typeof saved.free === "boolean" ? saved.free : saved.fit !== true && cells.some((c) => c.h !== null);
  return { free, tilesOff: known(saved.tilesOff, [...TILES, ...FOOT_TILES]), cells: [...cells, ...board.cells.filter((c) => !cells.some((o) => o.id === c.id))] };
}

/** Layouts made for one screen, picked in the customize bar. */
export const PRESETS = [
  { id: "edge-wide", title: "Xeneon Edge, wide", shape: "wide" },
  { id: "edge-tall", title: "Xeneon Edge, tall", shape: "tall" },
] as const;
export type Preset = (typeof PRESETS)[number]["id"];

/**
 * A layout for a CORSAIR Xeneon Edge, 2560×720, that fills it without scrolling.
 * Wide, six columns stand side by side, the hologram or the body on the left; on
 * foot the ship's columns drop out and the rest share the width. Tall, the
 * hologram or the body is on top and the rest stand in two columns under it.
 */
export function presetBoard(preset: Preset): Board {
  const board = defaultBoard();
  const layout: [PanelId, number, number, number][] =
    preset === "edge-wide"
      ? [
          ["holo", 0, 2, 12],
          ["body", 0, 2, 12],
          ["ship", 2, 2, 8],
          ["power", 2, 2, 4],
          ["quantum", 4, 2, 4],
          ["fuel", 4, 2, 4],
          ["weapons", 4, 2, 4],
          ["pulse", 6, 2, 6],
          ["location", 6, 2, 6],
          ["you", 8, 2, 6],
          ["fleet-contracts", 8, 2, 6],
          ["contract", 10, 2, 12],
        ]
      : [
          ["holo", 0, 12, 6],
          ["body", 0, 12, 6],
          ["ship", 0, 6, 2],
          ["power", 0, 6, 2],
          ["weapons", 0, 6, 2],
          ["pulse", 0, 6, 2],
          ["location", 0, 6, 2],
          ["you", 6, 6, 3],
          ["quantum", 6, 6, 2],
          ["fuel", 6, 6, 2],
          ["contract", 6, 6, 3],
          ["fleet-contracts", 6, 6, 2],
        ];
  const cells: Cell[] = layout.map(([id, x, w, share]) => ({ ...board.cells.find((c) => c.id === id)!, x, w, share }));
  // Performance and the ship's pictures stay hidden, last.
  const rest = board.cells.filter((c) => !cells.some((o) => o.id === c.id)).map((c) => ({ ...c, hidden: true }));
  return { free: false, tilesOff: [], cells: [...cells, ...rest] };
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
 * isn't `there` right now leaves its share to the others. Lower than
 * [`MIN_HEIGHT`] none gets, and the board scrolls after all.
 */
export function placeSlots(cells: Cell[], height: number, there: (c: Cell) => boolean): Map<PanelId, Box> {
  // The hologram and the body take turns in one place.
  const twin = (c: Cell) => isHolo(c.id) && !there(c) && cells.some((o) => o !== c && isHolo(o.id) && there(o));
  const all = cells.filter((c) => !twin(c));
  /** The longest pile of shares over or under a cell. */
  const pile = (c: Cell, among: Cell[], by: -1 | 1): number => {
    const next = by < 0 ? among.slice(0, among.indexOf(c)) : among.slice(among.indexOf(c) + 1);
    return next.reduce((most, o) => (meet(o, c) ? Math.max(most, o.share + pile(o, among, by)) : most), 0);
  };
  const present = all.filter(there);
  const unit = (height + GAP) / SHARES;
  const bottom = new Array<number>(COLUMNS).fill(0);
  const boxes = new Map<PanelId, Box>();
  for (const c of present) {
    const y = Math.max(...bottom.slice(c.x, c.x + c.w));
    const end = Math.min(SHARES, pile(c, all, -1) + c.share + pile(c, all, 1)) * unit;
    const h = Math.max(MIN_HEIGHT, Math.round(((end - y) * c.share) / (c.share + pile(c, present, 1))) - GAP);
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
