// Writes latest.json, which tells installed overlays about a release.
// node scripts/update-manifest.mjs <installer.sig> <version> <installer URL> <out file>
import { readFileSync, writeFileSync } from "node:fs";

const [sigFile, version, url, out] = process.argv.slice(2);
const signature = readFileSync(sigFile, "utf8").trim();
const config = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const pubkey = process.env.UPDATE_PUBKEY || config.plugins.updater.pubkey;

// Both are base64 of a minisign file; its second line starts with a 2-byte
// algorithm and the 8-byte id of the key. Overlays released with the wrong
// public key could never update again, so stop here if the two don't match.
const keyId = (text) => Buffer.from(Buffer.from(text, "base64").toString().split("\n")[1], "base64").subarray(2, 10).toString("hex");
if (keyId(signature) !== keyId(pubkey)) {
  console.error("The installer was signed with another key than the one in tauri.conf.json.");
  process.exit(1);
}

const manifest = { version, pub_date: new Date().toISOString(), platforms: { "windows-x86_64": { signature, url } } };
writeFileSync(out, JSON.stringify(manifest, null, 2) + "\n");
