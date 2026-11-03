import Fuse from "fuse.js";
import type { Item } from "./data";

export function buildIndex(items: Item[]): Fuse<Item> {
  return new Fuse(items, {
    keys: [
      { name: "name", weight: 4 },
      { name: "manufacturer.name", weight: 1 },
      { name: "manufacturer.code", weight: 1 },
      { name: "scKey", weight: 1 },
      { name: "typeLabel", weight: 0.5 },
    ],
    threshold: 0.34,
    ignoreLocation: true,
    minMatchCharLength: 2,
  });
}

export function search(index: Fuse<Item>, query: string, filter?: (item: Item) => boolean, limit = 40): Item[] {
  const q = query.trim();
  if (!q) return [];
  const hits = index.search(q, { limit: filter ? limit * 10 : limit }).map((r) => r.item);
  return (filter ? hits.filter(filter) : hits).slice(0, limit);
}
