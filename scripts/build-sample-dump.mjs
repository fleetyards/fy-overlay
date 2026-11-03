#!/usr/bin/env node
// Builds a sample overlay data dump from the public Fleetyards API.
//
// This is a stand-in for the export Fleetyards will publish whenever the
// live/PTU data change, and the reference for its format (see issue #1):
//
//   <out>/<channel>/manifest.json
//   <out>/<channel>/items.<sha256>.json.gz
//
// Usage: node scripts/build-sample-dump.mjs [--out dist-data] [--channel live]
//        [--limit N]   (detail requests per kind, for quick tests)

import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdir, writeFile, readFile, readdir, unlink } from "node:fs/promises";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

const API = "https://api.fleetyards.net/v1";
const SCHEMA = 1;
const CONCURRENCY = 4;

const args = Object.fromEntries(
  process.argv.slice(2).reduce((acc, arg, i, all) => {
    if (arg.startsWith("--")) acc.push([arg.slice(2), all[i + 1]]);
    return acc;
  }, []),
);
const outDir = args.out ?? "dist-data";
const channel = args.channel ?? "live";
const limit = args.limit ? Number(args.limit) : Infinity;

// Fields that describe the item rather than measure it; everything else in a
// detail record is kept as a stat.
const META = new Set([
  "id", "slug", "scKey", "scRef", "name", "manufacturer", "category", "type",
  "subType", "size", "grade", "gradeLabel", "media", "storeImage", "description",
  "createdAt", "updatedAt", "lastUpdatedAt", "lastUpdatedAtLabel", "hidden",
  "catalogued", "availability", "tags", "requiredTags", "retired",
  "equipmentType", "equipmentTypeLabel", "itemType", "itemTypeLabel",
  "subTypeLabel", "classification", "classificationLabel", "links", "brochure",
  "holo", "holoToScale", "hasImages", "hasVideos", "hasModules", "hasPaints",
  "hasUpgrades", "pledgePrice", "pledgePriceLabel", "price", "priceLabel",
  "onSale", "rsiId", "rsiName", "rsiSlug", "adiMap", "erkulIdentifier",
  "scIdentifier", "loaners", "fociLabels",
]);

// Responses are cached under .cache/api so an interrupted run resumes where it
// stopped. The public API allows 5000 requests per hour; when they are used up
// the script waits for x-ratelimit-reset instead of failing.
const CACHE = join(".cache", "api");
const cachable = (path) => !path.includes("?");

async function get(path, attempt = 1) {
  const cacheFile = join(CACHE, path.replace(/[^a-z0-9._-]+/gi, "_") + ".json");
  if (cachable(path) && existsSync(cacheFile)) return JSON.parse(await readFile(cacheFile, "utf8"));
  const res = await fetch(`${API}/${path}`, { headers: { accept: "application/json" } });
  if (res.status === 429 || res.status >= 500) {
    if (attempt > 10) throw new Error(`${path}: HTTP ${res.status}`);
    const reset = Date.parse(res.headers.get("x-ratelimit-reset") ?? "");
    const wait = res.status === 429 && reset > Date.now() ? reset - Date.now() + 2000 : Math.min(30000, 1000 * 2 ** attempt);
    if (wait > 60000 && !waiting) console.log(`  rate limit reached, waiting ${Math.round(wait / 60000)} min`);
    await sleepUntil(wait);
    return get(path, attempt + 1);
  }
  if (!res.ok) throw new Error(`${path}: HTTP ${res.status}`);
  const data = await res.json();
  if (cachable(path)) {
    await mkdir(CACHE, { recursive: true });
    await writeFile(cacheFile, JSON.stringify(data));
  }
  return data;
}

// All workers hit the limit together; share one wait so they resume together.
let waiting = null;
function sleepUntil(ms) {
  waiting ??= new Promise((r) => setTimeout(() => { waiting = null; r(); }, ms));
  return waiting;
}

async function list(endpoint, perPage) {
  const items = [];
  for (let page = 1; ; page++) {
    const data = await get(`${endpoint}?perPage=${perPage}&page=${page}`);
    items.push(...data.items);
    if (page >= data.meta.pagination.totalPages) return items;
  }
}

async function pool(items, fn) {
  const out = new Array(items.length);
  let next = 0, done = 0;
  async function worker() {
    while (next < items.length) {
      const i = next++;
      try {
        out[i] = await fn(items[i]);
      } catch (err) {
        console.warn(`  skip ${items[i].slug}: ${err.message}`);
      }
      if (++done % 250 === 0) console.log(`  ${done}/${items.length}`);
    }
  }
  await Promise.all(Array.from({ length: CONCURRENCY }, worker));
  return out.filter(Boolean);
}

// Recursively drop label duplicates ("lengthLabel" next to "length"), signed
// blob ids and empty values so the dump stays small.
function clean(value) {
  if (Array.isArray(value)) {
    const arr = value.map(clean).filter((v) => v !== undefined);
    return arr.length ? arr : undefined;
  }
  if (value && typeof value === "object") {
    const obj = {};
    for (const [k, v] of Object.entries(value)) {
      if (k === "signedId") continue;
      if (k.endsWith("Label") && k.slice(0, -5) in value) continue;
      const c = clean(v);
      if (c !== undefined) obj[k] = c;
    }
    return Object.keys(obj).length ? obj : undefined;
  }
  return value === null || value === "" ? undefined : value;
}

function image(rec) {
  const img = rec.media?.storeImage ?? rec.storeImage ?? rec.media?.angledView;
  return img?.mediumUrl ?? img?.smallUrl ?? img?.url;
}

function normalize(kind, rec) {
  const stats = {};
  for (const [k, v] of Object.entries(rec)) if (!META.has(k)) stats[k] = v;
  return clean({
    kind,
    id: rec.id,
    slug: rec.slug,
    scKey: rec.scKey,
    name: rec.name,
    manufacturer: rec.manufacturer && { name: rec.manufacturer.name, code: rec.manufacturer.code },
    category: rec.category ?? rec.equipmentType ?? rec.classification,
    type: rec.type ?? rec.itemType,
    typeLabel: rec.itemTypeLabel ?? rec.equipmentTypeLabel ?? rec.classificationLabel,
    subType: rec.subType,
    size: rec.size,
    grade: rec.gradeLabel,
    image: image(rec),
    url: `https://fleetyards.net/${kind === "model" ? "ships" : kind === "component" ? "components" : "equipment"}/${rec.slug}`,
    stats,
  });
}

async function main() {
  console.log("listing components, equipment, models");
  const [components, equipment, models] = await Promise.all([
    list("components", 240),
    list("equipment", 96),
    list("models", 240),
  ]);
  console.log(`  ${components.length} components, ${equipment.length} equipment, ${models.length} models`);

  const visible = (i) => !i.hidden && i.category !== "paints";
  console.log("fetching component details");
  const compDetails = await pool(
    components.filter(visible).slice(0, limit),
    (i) => get(`components/${i.slug}`),
  );
  console.log("fetching equipment details");
  const equipDetails = await pool(equipment.slice(0, limit), (i) => get(`equipment/${i.slug}`));

  const items = [
    ...compDetails.map((r) => normalize("component", r)),
    ...equipDetails.map((r) => normalize("equipment", r)),
    ...models.slice(0, limit).map((r) => normalize("model", r)),
  ];

  const body = gzipSync(Buffer.from(JSON.stringify({ schema: SCHEMA, items })), { level: 9 });
  const sha = createHash("sha256").update(body).digest("hex");
  const dir = join(outDir, channel);
  await mkdir(dir, { recursive: true });
  for (const f of await readdir(dir)) if (/^items\..*\.json\.gz$/.test(f)) await unlink(join(dir, f));
  const file = `items.${sha.slice(0, 16)}.json.gz`;
  await writeFile(join(dir, file), body);
  const manifest = {
    schema: SCHEMA,
    channel,
    gameVersion: "sample (public API)",
    generatedAt: new Date().toISOString(),
    file,
    sha256: sha,
    count: items.length,
  };
  await writeFile(join(dir, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");
  console.log(`wrote ${join(dir, file)} (${(body.length / 1e6).toFixed(2)} MB, ${items.length} items)`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
