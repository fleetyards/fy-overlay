// The dashboard's layout: which panels there are, where the player put them,
// how large they are and what they show.
//
// A panel has a column and a width in twelfths, and falls up until it meets the
// ones before it in the list. So a panel that grows pushes others down, never
// sideways.

export const COLUMNS = 12;
export const GAP = 21;
export const MIN_HEIGHT = 110;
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
  tilesOff: string[];
  cells: Cell[];
}

export interface Box { x: number; w: number; y: number; h: number }

const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v));
const whole = (v: unknown, fallback: number) => (typeof v === "number" && Number.isFinite(v) ? Math.round(v) : fallback);

export const defaultBoard = (): Board => ({
  tilesOff: [],
  cells: PANELS.map(({ id, x }) => ({ id, x, w: 4, h: null, hidden: isView(id), bare: false, view: null, spin: false, off: [] })),
});

/** A saved layout. What it doesn't know, such as a panel added since, is as in the default one. */
export function readBoard(json: string | null): Board {
  const board = defaultBoard();
  let saved: { tilesOff?: unknown; cells?: unknown } | null = null;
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
      hidden: c.hidden === true,
      bare: c.bare === true && isPicture(panel.id),
      view: (panel.id === "holo" && VIEWS.find((v) => v.view === c.view)?.view) || null,
      spin: c.spin === true && isHolo(panel.id),
      off: known(c.off, panel.items),
    });
  }
  return { tilesOff: known(saved.tilesOff, [...TILES, ...FOOT_TILES]), cells: [...cells, ...board.cells.filter((c) => !cells.some((o) => o.id === c.id))] };
}

/** Layouts made for one screen, picked in the customize bar. */
export const PRESETS = [
  { id: "edge-wide", title: "Xeneon Edge, wide", shape: "wide" },
  { id: "edge-tall", title: "Xeneon Edge, tall", shape: "tall" },
] as const;
export type Preset = (typeof PRESETS)[number]["id"];

/** Above the panels: the heading, the metrics row and the margins, in a wide window. */
const CHROME = 186;

/**
 * A layout for a CORSAIR Xeneon Edge, 2560×720. `height` is the screen's, in
 * CSS pixels. Wide, every panel stands in one row the height of the screen, the
 * hologram or the body on the left; on foot the ship's columns drop out and the
 * rest share the width. Tall, the hologram or the body is on top and the rest
 * fall into two columns under it.
 */
export function presetBoard(preset: Preset, height: number): Board {
  const board = defaultBoard();
  const fill = Math.max(MIN_HEIGHT, Math.round(height - CHROME));
  const layout: [PanelId, number, number, number | null][] =
    preset === "edge-wide"
      ? [
          ["holo", 0, 3, fill],
          ["body", 0, 3, fill],
          ["ship", 3, 2, null],
          ["power", 3, 2, null],
          ["weapons", 5, 2, null],
          ["quantum", 5, 2, null],
          ["fuel", 5, 2, null],
          ["pulse", 7, 2, null],
          ["location", 7, 2, null],
          ["you", 9, 3, null],
          ["contract", 9, 3, null],
          ["fleet-contracts", 9, 3, null],
        ]
      : [
          ["holo", 0, 12, 960],
          ["body", 0, 12, 1100],
          ["ship", 0, 6, null],
          ["power", 0, 6, null],
          ["weapons", 0, 6, null],
          ["pulse", 0, 6, null],
          ["quantum", 6, 6, null],
          ["fuel", 6, 6, null],
          ["you", 6, 6, null],
          ["location", 6, 6, null],
          ["contract", 6, 6, null],
          ["fleet-contracts", 0, 6, null],
        ];
  const cells: Cell[] = layout.map(([id, x, w, h]) => ({ ...board.cells.find((c) => c.id === id)!, x, w, h }));
  // Performance and the ship's pictures stay hidden, last.
  const rest = board.cells.filter((c) => !cells.some((o) => o.id === c.id)).map((c) => ({ ...c, hidden: true }));
  return { tilesOff: [], cells: [...cells, ...rest] };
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

const meet = (a: { x: number; w: number }, b: { x: number; w: number }) => a.x < b.x + b.w && b.x < a.x + a.w;

/** Puts a cell where it was dropped: before the first one in its way whose middle is below `top`. Only the ones on the board can be in its way. */
export function drop(cells: Cell[], id: PanelId, x: number, top: number, height: (c: Cell) => number, onBoard: (c: Cell) => boolean): Cell[] {
  const old = cells.find((c) => c.id === id)!;
  const moved = { ...old, x: clamp(x, 0, COLUMNS - old.w) };
  const others = cells.filter((c) => c.id !== id);
  const shown = others.filter(onBoard);
  const boxes = place(shown, height);
  const inWay = shown.filter((c) => meet(c, moved));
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
