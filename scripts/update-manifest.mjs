// Writes latest.json, which tells installed overlays about a release.
// node scripts/update-manifest.mjs <version> <download folder URL> <out file> <platform>=<file>…
// Each file's signature is next to it, as <file>.sig.
import { readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";

const [version, base, out, ...files] = process.argv.slice(2);
const config = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const pubkey = process.env.UPDATE_PUBKEY || config.plugins.updater.pubkey;

// Both are base64 of a minisign file; its second line starts with a 2-byte
// algorithm and the 8-byte id of the key. Overlays released with the wrong
// public key could never update again, so stop here if the two don't match.
const keyId = (text) => Buffer.from(Buffer.from(text, "base64").toString().split("\n")[1], "base64").subarray(2, 10).toString("hex");

const platforms = {};
for (const entry of files) {
  const [platform, file] = entry.split("=");
  const signature = readFileSync(`${file}.sig`, "utf8").trim();
  if (keyId(signature) !== keyId(pubkey)) {
    console.error(`${file} was signed with another key than the one in tauri.conf.json.`);
    process.exit(1);
  }
  platforms[platform] = { signature, url: `${base}/${basename(file)}` };
}
if (!files.length) throw new Error("no files given");

writeFileSync(out, JSON.stringify({ version, pub_date: new Date().toISOString(), platforms }, null, 2) + "\n");
