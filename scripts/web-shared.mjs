#!/usr/bin/env node
// Keeps what the overlay shares with the web app (fleetyards/fleetyards) the same.
//
// web-shared.json lists three kinds of its files:
//   copied   in src/web, byte for byte. Never edit them here: change them in the web app, then --update.
//   parts    the same, but of a large JSON file only the keys named here.
//   adapted  written anew here, as they depend on the web app's surroundings. Only watched: when one
//            changes there, look at the change, carry it over, then --seen.
//
//   node scripts/web-shared.mjs            check: exits with 1 if anything differs
//   node scripts/web-shared.mjs --local    only that nobody edited the copies (offline)
//   node scripts/web-shared.mjs --update   take the copied files from the web app
//   node scripts/web-shared.mjs --seen     the adapted files are carried over
//
// --from <folder> reads a local clone (its origin/main) in place of GitHub. --ref <branch> another branch.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const home = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const file = join(home, "web-shared.json");
const list = JSON.parse(readFileSync(file, "utf8"));
const args = process.argv.slice(2);
const has = (flag) => args.includes(flag);
const value = (flag) => (has(flag) ? args[args.indexOf(flag) + 1] : undefined);
const from = value("--from");
const ref = value("--ref") ?? list.ref;

// As git names a file's content, so a hash can be looked up in the web app's history.
const sha = (bytes) => createHash("sha1").update(`blob ${bytes.length}\0`).update(bytes).digest("hex");
const git = (...command) => execFileSync("git", ["-C", from, ...command], { maxBuffer: 64 * 1024 * 1024 });

async function get(url, kind) {
  const token = process.env.GITHUB_TOKEN;
  const api = url.startsWith("https://api.github.com/");
  const res = await fetch(url, { headers: api && token ? { authorization: `Bearer ${token}` } : {}, signal: AbortSignal.timeout(30_000) });
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return kind === "json" ? res.json() : Buffer.from(await res.arrayBuffer());
}

/** The commit looked at, the hash of each of its files, and how to read one. */
async function upstream() {
  if (from) {
    const at = value("--ref") ?? `origin/${list.ref}`;
    const commit = git("rev-parse", at).toString().trim();
    const files = git("ls-tree", "-r", "-z", commit, `${list.root}/`).toString().split("\0").filter(Boolean);
    const hashes = new Map(files.map((line) => [line.slice(line.indexOf("\t") + 1).slice(list.root.length + 1), line.split(/[ \t]/)[2]]));
    return { commit, hashes, read: async (path) => git("show", `${commit}:${list.root}/${path}`) };
  }
  const { sha: commit } = await get(`https://api.github.com/repos/${list.repo}/commits/${ref}`, "json");
  const paths = [list.copied, list.parts, list.adapted].flatMap(Object.keys);
  const read = (path) => get(`https://raw.githubusercontent.com/${list.repo}/${commit}/${list.root}/${path}`);
  const found = await Promise.all(paths.map(async (path) => [path, await read(path).then(sha, (e) => (String(e).includes("HTTP 404") ? undefined : Promise.reject(e)))]));
  return { commit, hashes: new Map(found), read };
}

/** Of a JSON file what the keys name, in the file's own shape. */
function cut(bytes, keys) {
  const all = JSON.parse(bytes.toString("utf8"));
  const out = {};
  for (const key of keys) {
    const steps = key.split(".");
    const last = steps.pop();
    let from = all;
    let to = out;
    for (const step of steps) [from, to] = [from?.[step], (to[step] ??= {})];
    if (from?.[last] === undefined) problems.push(`gone from the web app: ${key}`);
    else to[last] = from[last];
  }
  return Buffer.from(`${JSON.stringify(out, null, 2)}\n`);
}

const local = (path) => join(home, "src/web", path);
const walk = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)]));
const save = () => writeFileSync(file, `${JSON.stringify(list, null, 2)}\n`);
const problems = [];

if (has("--update") || has("--seen")) {
  const web = await upstream();
  if (has("--update")) {
    for (const path of Object.keys(list.copied)) {
      const now = web.hashes.get(path);
      if (!now) {
        problems.push(`gone from the web app: ${path}`);
        continue;
      }
      if (now !== list.copied[path] || !existsSync(local(path))) console.log(`updated ${path}`);
      mkdirSync(dirname(local(path)), { recursive: true });
      writeFileSync(local(path), await web.read(path));
      list.copied[path] = now;
    }
    for (const [path, part] of Object.entries(list.parts)) {
      const bytes = cut(await web.read(path), part.keys);
      if (sha(bytes) !== part.sha) console.log(`updated ${path}`);
      mkdirSync(dirname(local(path)), { recursive: true });
      writeFileSync(local(path), bytes);
      part.sha = sha(bytes);
    }
    list.commit = web.commit;
  }
  if (has("--seen")) for (const path of Object.keys(list.adapted)) list.adapted[path].sha = web.hashes.get(path) ?? "";
  save();
}

const ours = { ...list.copied, ...Object.fromEntries(Object.entries(list.parts).map(([path, part]) => [path, part.sha])) };
const hashed = (path) => (existsSync(local(path)) ? sha(readFileSync(local(path))) : undefined);
for (const [path, was] of Object.entries(ours)) if (hashed(path) !== was) problems.push(`edited here, but belongs to the web app: src/web/${path}`);
for (const path of walk(join(home, "src/web"))) {
  const name = relative(join(home, "src/web"), path).replaceAll("\\", "/");
  if (!(name in ours)) problems.push(`not in web-shared.json: src/web/${name}`);
}
for (const { here } of Object.values(list.adapted)) if (!existsSync(join(home, here))) problems.push(`missing: ${here}`);

if (!has("--local")) {
  const { commit, hashes, read } = await upstream();
  const diff = `https://github.com/${list.repo}/compare/${list.commit.slice(0, 12)}...${commit.slice(0, 12)}`;
  for (const [path, was] of Object.entries(list.copied)) if (hashes.get(path) !== was) problems.push(`newer in the web app, run --update: ${path}`);
  for (const [path, { keys, sha: was }] of Object.entries(list.parts)) if (sha(cut(await read(path), keys)) !== was) problems.push(`newer in the web app, run --update: ${path}`);
  for (const [path, { here, sha: was }] of Object.entries(list.adapted)) if (hashes.get(path) !== was) problems.push(`changed in the web app, carry it over to ${here}: ${path}`);
  if (problems.length) console.log(diff);
}

for (const p of problems) console.error(`- ${p}`);
console.log(problems.length ? `${problems.length} differences from the web app` : "Same as the web app");
process.exitCode = problems.length ? 1 : 0;
