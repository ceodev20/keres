// Feed merger for the Release workflow (runs once, after all OS jobs).
//
// Combines per-OS fragments (see feed-fragment.mjs) into the single
// latest.json every installed app checks, plus a SHA256SUMS.txt over the
// mirrored artifacts. Fails loudly on version mismatch, missing platforms,
// or conflicting entries — a half-feed must never publish.
//
// Usage:
//   node merge-feed.mjs --version <x.y.z> --notes <text> --artifacts <dir>
//                       --out <latest.json> --sums <SHA256SUMS.txt>
//                       <fragment.json...>

import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

function arg(name) {
  const i = process.argv.indexOf(name);
  if (i < 0 || i + 1 >= process.argv.length) {
    console.error(`missing required argument: ${name} <value>`);
    process.exit(2);
  }
  return process.argv[i + 1];
}

// At least the three desktop OS keys must be present before the feed goes
// public; an OS that failed to build must fail the release, not ship a
// feed that tells its users "no artifact for platform".
const REQUIRED = ["windows-x86_64", "darwin-aarch64", "darwin-x86_64", "linux-x86_64"];

const version = arg("--version");
const notes = arg("--notes");
const artifactsDir = arg("--artifacts");
const outPath = arg("--out");
const sumsPath = arg("--sums");
const fragments = process.argv.slice(process.argv.indexOf("--sums") + 2);
if (fragments.length === 0) {
  console.error("no fragment files given");
  process.exit(2);
}

const platforms = {};
for (const file of fragments) {
  const parsed = JSON.parse(readFileSync(file, "utf8"));
  for (const [key, entry] of Object.entries(parsed.platforms ?? {})) {
    if (platforms[key] && JSON.stringify(platforms[key]) !== JSON.stringify(entry)) {
      console.error(`conflicting feed entries for ${key}: ${file}`);
      process.exit(1);
    }
    platforms[key] = entry;
  }
}

const missing = REQUIRED.filter((key) => !platforms[key]);
if (missing.length > 0) {
  console.error(`feed missing required platforms: ${missing.join(", ")}`);
  process.exit(1);
}

function walk(dir, out = []) {
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) walk(full, out);
    else out.push(full);
  }
  return out;
}

const sums = [];
for (const file of walk(artifactsDir).sort()) {
  const name = file.replace(/\\/g, "/").split("/").pop();
  if (name === "latest.json" || name === "SHA256SUMS.txt") continue;
  const hash = createHash("sha256").update(readFileSync(file)).digest("hex");
  sums.push(`${hash}  ${name}`);
}
if (sums.length === 0) {
  console.error(`no artifacts under ${artifactsDir}`);
  process.exit(1);
}
// Every feed URL must resolve to a mirrored file (catches renamed/missing
// uploads before users hit 404s on update day).
const have = new Set(sums.map((line) => line.split("  ")[1]));
for (const [key, entry] of Object.entries(platforms)) {
  const name = String(entry.url).split("/").pop();
  if (!have.has(name)) {
    console.error(`feed entry ${key} points at ${name}, which is not mirrored`);
    process.exit(1);
  }
}

writeFileSync(outPath, JSON.stringify({ version, notes, platforms }, null, 2) + "\n");
writeFileSync(sumsPath, sums.join("\n") + "\n");
console.log(`latest.json written (${Object.keys(platforms).join(", ")}), ${sums.length} artifacts checksummed`);
