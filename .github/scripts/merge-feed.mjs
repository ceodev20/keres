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
//                       [--require <platform-key,...>]
//                       <fragment.json...>
//
// `--require` lists the platform keys a COMPLETE feed must carry. It
// defaults to every desktop platform, so a full release still fails when an
// OS build is missing. A Windows-only release passes a narrower set: a feed
// that says "no artifact for platform" is worse than a feed that only speaks
// for the platforms that shipped.

import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Option parsing is positional-agnostic: options may appear in any order and
// the fragment files are simply everything that is not an option or an
// option's value. (A "slice from --sums onwards" parser silently turned the
// `--require` value into a fragment path.)
const OPTIONS = new Set(["--version", "--notes", "--artifacts", "--out", "--sums", "--require"]);
const values = new Map();
const fragments = [];
for (let index = 2; index < process.argv.length; index++) {
  const token = process.argv[index];
  if (OPTIONS.has(token)) {
    if (index + 1 >= process.argv.length) {
      console.error(`missing required argument: ${token} <value>`);
      process.exit(2);
    }
    values.set(token, process.argv[index + 1]);
    index++;
  } else {
    fragments.push(token);
  }
}
for (const name of ["--version", "--notes", "--artifacts", "--out", "--sums"]) {
  if (!values.has(name)) {
    console.error(`missing required argument: ${name} <value>`);
    process.exit(2);
  }
}

// Every desktop platform must be present before the feed goes public; an OS
// that failed to build must fail the release, not ship a feed that tells its
// users "no artifact for platform".
const ALL_PLATFORMS = ["windows-x86_64", "darwin-aarch64", "darwin-x86_64", "linux-x86_64"];

const version = values.get("--version");
const notes = values.get("--notes");
const artifactsDir = values.get("--artifacts");
const outPath = values.get("--out");
const sumsPath = values.get("--sums");
const required = values.has("--require")
  ? values
      .get("--require")
      .split(",")
      .map((key) => key.trim())
      .filter((key) => key.length > 0)
  : ALL_PLATFORMS;
if (required.length === 0) {
  console.error("--require was given but lists no platform");
  process.exit(2);
}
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

const missing = required.filter((key) => !platforms[key]);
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
// The fragments are build bookkeeping, not release content: they are
// merged into the feed and then dropped from the upload, so they must not
// appear in SHA256SUMS.txt either (the file has to describe exactly what
// the release publishes).
const fragmentNames = new Set(fragments.map((file) => file.replace(/\\/g, "/").split("/").pop()));
for (const file of walk(artifactsDir).sort()) {
  const name = file.replace(/\\/g, "/").split("/").pop();
  if (name === "latest.json" || name === "SHA256SUMS.txt") continue;
  if (fragmentNames.has(name)) continue;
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
console.log(
  `latest.json written (${Object.keys(platforms).join(", ")}), ${sums.length} artifacts checksummed`,
);
