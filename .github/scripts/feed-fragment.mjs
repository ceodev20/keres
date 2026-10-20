// Feed-fragment builder for the Release workflow (one per OS job).
//
// Scans a Tauri `bundle/` dir for minisign-signed updater artifacts and
// emits a `{ platforms: { "<key>": { signature, url } } }` fragment. The
// merge job combines fragments from every OS into one latest.json, so each
// installed app finds the entry for its own platform key (see
// `platform_key()` in src-tauri/src/updates/model.rs).
//
// Known artifacts (Tauri v2 signs the raw artifact, `<file>` + `<file>.sig`):
//   Keres_*.msi + .msi.sig            -> windows-x86_64
//   Keres_*.app.tar.gz + .sig        -> darwin-aarch64 + darwin-x86_64
//                                        (universal build serves both keys)
//   Keres_*.AppImage.tar.gz + .sig   -> linux-x86_64
//
// Usage:
//   node feed-fragment.mjs --bundle <dir> --base <url> --out <fragment.json>
//
// Fails loudly when no updater artifact is found (a release without an
// update path must never look green).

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

function walk(dir, out = []) {
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) walk(full, out);
    else out.push(full);
  }
  return out;
}

const bundleDir = arg("--bundle");
const base = arg("--base").replace(/\/+$/, "");
const outPath = arg("--out");

const files = new Set(walk(bundleDir).map((f) => f.replace(/\\/g, "/")));
const platforms = {};

function add(key, sigFile) {
  const artifact = sigFile.slice(0, -".sig".length);
  if (!files.has(artifact)) {
    console.error(`signature without artifact: ${sigFile}`);
    process.exit(1);
  }
  const signature = readFileSync(sigFile, "utf8").trim();
  if (!signature) {
    console.error(`empty signature file: ${sigFile}`);
    process.exit(1);
  }
  const name = artifact.slice(artifact.lastIndexOf("/") + 1);
  platforms[key] = { signature, url: `${base}/${name}` };
}

for (const file of files) {
  if (file.endsWith(".msi.sig")) add("windows-x86_64", file);
  else if (file.endsWith(".app.tar.gz.sig")) {
    add("darwin-aarch64", file);
    add("darwin-x86_64", file);
  } else if (file.endsWith(".AppImage.tar.gz.sig")) add("linux-x86_64", file);
}

if (Object.keys(platforms).length === 0) {
  console.error(
    `no updater artifacts (*.msi.sig / *.app.tar.gz.sig / *.AppImage.tar.gz.sig) under ${bundleDir}`,
  );
  const names = [...files].map((f) => f.slice(f.lastIndexOf("/") + 1)).join(", ");
  console.error(`found files: ${names || "(none)"}`);
  process.exit(1);
}

writeFileSync(outPath, JSON.stringify({ platforms }, null, 2) + "\n");
console.log(`fragment written: ${outPath} (${Object.keys(platforms).join(", ")})`);
