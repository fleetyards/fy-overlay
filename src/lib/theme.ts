// How the overlay looks. A look is a shape and a colour, chosen apart from each
// other; theme.css has the styles of both. Everybody can use the looks marked
// `free`, all others are for those who support Fleetyards. What was chosen is
// kept by src-tauri/src/theme.rs, and stays when the support ends.
import { computed, ref, shallowRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Level } from "./ship";

export const SHAPES = [
  { id: "standard", title: "Standard" },
  { id: "drafting", title: "Drafting" },
  { id: "plate", title: "Plate" },
  { id: "hazard", title: "Hazard" },
  { id: "visor", title: "Visor" },
  { id: "capsule", title: "Capsule" },
  { id: "cut", title: "Cut" },
  { id: "slant", title: "Slant" },
] as const;
export type Shape = (typeof SHAPES)[number]["id"];

export const COLOURS = [
  { id: "fleetyards", title: "Fleetyards" },
  { id: "navy", title: "Navy" },
  { id: "drake", title: "Drake" },
  { id: "jade", title: "Jade" },
  { id: "violet", title: "Violet" },
  { id: "ice", title: "Ice" },
  { id: "brass", title: "Brass" },
  { id: "olive", title: "Olive" },
  { id: "copper", title: "Copper" },
  { id: "pearl", title: "Pearl" },
  { id: "sky", title: "Sky" },
] as const;
export type Colour = (typeof COLOURS)[number]["id"];

export interface Look {
  shape: Shape;
  colour: Colour;
}

/** Looks that go well together. The free ones are for everybody. */
export const LOOKS: (Look & { title: string; free?: boolean })[] = [
  { title: "Fleetyards", shape: "standard", colour: "fleetyards", free: true },
  { title: "Fleetyards Cut", shape: "cut", colour: "fleetyards", free: true },
  { title: "Shipyard", shape: "drafting", colour: "navy", free: true },
  { title: "Drake", shape: "plate", colour: "drake" },
  { title: "Tumbril", shape: "hazard", colour: "olive" },
  { title: "Aopoa", shape: "capsule", colour: "jade" },
  { title: "Esperia", shape: "cut", colour: "violet" },
  { title: "Crusader", shape: "slant", colour: "sky" },
  { title: "Heritage", shape: "standard", colour: "brass" },
  { title: "Clear view", shape: "visor", colour: "ice" },
];

/** For "Match my ship", by the code a ship's class name starts with. */
const MAKERS: Record<string, Look> = {
  AEGS: { shape: "cut", colour: "ice" },
  ANVL: { shape: "plate", colour: "olive" },
  ARGO: { shape: "hazard", colour: "drake" },
  BANU: { shape: "capsule", colour: "copper" },
  CNOU: { shape: "drafting", colour: "copper" },
  CRUS: { shape: "slant", colour: "sky" },
  DRAK: { shape: "plate", colour: "drake" },
  ESPR: { shape: "cut", colour: "violet" },
  GAMA: { shape: "capsule", colour: "violet" },
  GRIN: { shape: "hazard", colour: "drake" },
  KRIG: { shape: "plate", colour: "ice" },
  MISC: { shape: "standard", colour: "jade" },
  MRAI: { shape: "slant", colour: "violet" },
  ORIG: { shape: "standard", colour: "pearl" },
  RSI: { shape: "drafting", colour: "navy" },
  TMBL: { shape: "hazard", colour: "olive" },
  VNCL: { shape: "cut", colour: "violet" },
  XNAA: { shape: "capsule", colour: "jade" },
};

const DEFAULT: Look = LOOKS[0];

/** Mirrors theme::Theme in src-tauri/src/theme.rs. */
export interface Theme extends Look {
  matchShip: boolean;
  hud: boolean;
}
/** What theme.rs sends. The names may be from another version of the overlay. */
interface State {
  shape: string;
  colour: string;
  matchShip: boolean;
  hud: boolean;
  maker: string | null;
}

export const same = (a: Look, b: Look) => a.shape === b.shape && a.colour === b.colour;
export const isFree = (look: Look) => LOOKS.some((l) => l.free && same(l, look));

function known(state: State): Look {
  const shape = SHAPES.find((s) => s.id === state.shape)?.id;
  const colour = COLOURS.find((c) => c.id === state.colour)?.id;
  return { shape: shape ?? DEFAULT.shape, colour: colour ?? DEFAULT.colour };
}

const state = shallowRef<State>({ ...DEFAULT, matchShip: false, hud: true, maker: null });

/** What the player chose, also while a ship's look stands in for it. */
export const theme = computed<Theme>(() => ({ ...known(state.value), matchShip: state.value.matchShip, hud: state.value.hud }));

/** What shows now. */
export const look = computed<Look>(() => {
  const { matchShip, maker } = state.value;
  return (matchShip && maker && MAKERS[maker]) || known(state.value);
});

export async function setTheme(change: Partial<Theme>) {
  const now = await invoke<State | null>("theme_set", { theme: { ...theme.value, ...change } });
  if (now) state.value = now;
}

/** The colours for what is drawn by script. New ones after each change of the look. */
export const paint = ref<Record<Level | "tint" | "strong", string>>({ "": "#428bca", warn: "#fa6800", bad: "#dc3545", tint: "#92bce0", strong: "#eee" });

function show(window: string) {
  const root = document.documentElement;
  const { shape, colour } = (window === "vitals" || window === "squad") && !state.value.hud ? DEFAULT : look.value;
  root.dataset.colour = colour;
  // The settings only take the shape's lettering: they show other shapes too.
  if (window === "app") root.dataset.lettering = shape;
  else root.dataset.shape = shape;
  const style = getComputedStyle(root);
  const token = (name: string) => style.getPropertyValue(name).trim();
  paint.value = { "": token("--gauge"), warn: token("--color-warning"), bad: token("--color-danger"), tint: token("--color-primary-tint"), strong: token("--color-lifted") };
}

/**
 * Shows the look in this window, now and after every change. The map keeps the
 * default, and so do the notifications: they are the toasts of the website.
 */
export async function followTheme(window: string) {
  if (window === "map" || window === "toasts") return;
  const take = (now: State | null) => {
    if (now) state.value = now;
    show(window);
  };
  await listen<State>("theme", (e) => take(e.payload));
  take(await invoke<State | null>("theme_get"));
}
