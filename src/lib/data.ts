import { invoke } from "@tauri-apps/api/core";

export type Channel = "live" | "ptu";
export type Kind = "component" | "equipment" | "model";

export interface Item {
  kind: Kind;
  id: string;
  slug: string;
  scKey?: string;
  name: string;
  manufacturer?: { name?: string; code?: string };
  category?: string;
  type?: string;
  typeLabel?: string;
  subType?: string;
  size?: string;
  grade?: string;
  image?: string;
  /** Small version of `image` for result lists; falls back to `image`. */
  thumb?: string;
  url: string;
  stats?: Record<string, unknown>;
}

export interface Manifest {
  schema: number;
  channel: Channel;
  gameVersion: string;
  generatedAt: string;
  file: string;
  sha256: string;
  count: number;
}

export interface Dataset {
  manifest: Manifest;
  items: Item[];
  source: string;
  warning?: string;
}

interface Loaded {
  manifest: Manifest;
  itemsJson: string;
  source: string;
  warning?: string | null;
}

export async function loadDataset(channel: Channel): Promise<Dataset> {
  const loaded = await invoke<Loaded>("load_data", { channel });
  const { items } = JSON.parse(loaded.itemsJson) as { items: Item[] };
  return {
    manifest: loaded.manifest,
    items,
    source: loaded.source,
    warning: loaded.warning ?? undefined,
  };
}

/** Whether the PTU is open: its build is newer than LIVE's. */
export function ptuAvailable(): Promise<boolean> {
  return invoke<boolean>("ptu_available");
}

export function dataSource(): Promise<string> {
  return invoke<string>("data_source");
}

/** Items that can sensibly be compared share this key (e.g. two ship guns, two helmets). */
export function compareGroup(item: Item): string {
  if (item.kind === "model") return "model";
  return `${item.kind}:${item.category ?? ""}:${item.type ?? ""}`;
}

/** Short type line for result lists and cards: "S2 · A · Weapons · Gun". */
export function describe(item: Item): string {
  const parts: string[] = [];
  if (item.size && item.kind !== "model") parts.push(`S${item.size}`);
  if (item.grade && item.kind === "component") parts.push(item.grade);
  if (item.kind === "model") parts.push("Ship");
  const label = item.typeLabel ?? item.category ?? item.type;
  if (label) parts.push(humanize(label));
  if (item.subType && item.subType !== label) parts.push(humanize(item.subType));
  return parts.join(" · ");
}

export function humanize(key: string): string {
  return key
    .replace(/_/g, " ")
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/\b\w/g, (c) => c.toUpperCase());
}
