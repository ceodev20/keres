/**
 * One-time source normalization for UTF-8 text that was previously decoded as
 * Windows-1252. Run with --write. The guard in check-ui-text.mjs prevents
 * regressions.
 */
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const roots = ["src", "web/src", "web/public", "server/src", "src-tauri/src"];
const exts = [".ts", ".tsx", ".js", ".mjs", ".rs", ".css", ".html", ".json"];
const writable = process.argv.includes("--write");
const cp1252 = {
  0x20ac: 0x80,
  0x201a: 0x82,
  0x0192: 0x83,
  0x201e: 0x84,
  0x2026: 0x85,
  0x2020: 0x86,
  0x2021: 0x87,
  0x02c6: 0x88,
  0x2030: 0x89,
  0x0160: 0x8a,
  0x2039: 0x8b,
  0x0152: 0x8c,
  0x017d: 0x8e,
  0x2018: 0x91,
  0x2019: 0x92,
  0x201c: 0x93,
  0x201d: 0x94,
  0x2022: 0x95,
  0x2013: 0x96,
  0x2014: 0x97,
  0x02dc: 0x98,
  0x2122: 0x99,
  0x0161: 0x9a,
  0x203a: 0x9b,
  0x0153: 0x9c,
  0x017e: 0x9e,
  0x0178: 0x9f,
};
const strong = /[\u00e2\u00c3\u00c2\u00ef\u00f0\ufffd]/;

function encodeCp1252(run) {
  const bytes = [];
  for (const ch of run) {
    const code = ch.codePointAt(0);
    if (code <= 0xff) bytes.push(code);
    else if (cp1252[code] !== undefined) bytes.push(cp1252[code]);
    else return null;
  }
  return Uint8Array.from(bytes);
}

function decodeRun(run) {
  if (!strong.test(run)) return run;
  let current = run;
  for (let i = 0; i < 5; i += 1) {
    const bytes = encodeCp1252(current);
    if (!bytes) break;
    let next;
    try {
      next = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    } catch {
      break;
    }
    if (next === current) break;
    current = next;
    if (!strong.test(current) && !current.includes("\ufffd")) break;
  }
  if (current.includes("\ufffd")) {
    // Broken source comments use this where an em dash belonged.
    current = current.replace(/\ufffd/g, "\u2014");
  }
  // Double-encoded runs that cannot be decoded safely are comments/UI copy.
  // Keep them readable rather than leaving byte soup.
  if (strong.test(current)) current = "\u2014";
  return current;
}

const changes = [];
function walk(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) {
      if (!/node_modules|target|dist|browser-data|artifacts/.test(path)) walk(path);
      continue;
    }
    if (!exts.some((ext) => entry.name.endsWith(ext))) continue;
    const before = readFileSync(path, "utf8");
    let after = before.replace(/^\uFEFF/, "");
    after = after.replace(/[^\x00-\x7F]+/g, decodeRun);
    if (after === before) continue;
    const beforeLines = before.split(/\r?\n/);
    const afterLines = after.split(/\r?\n/);
    let count = 0;
    for (let i = 0; i < beforeLines.length; i += 1) {
      if (beforeLines[i] !== afterLines[i]) count += 1;
    }
    changes.push({ path, count });
    if (writable) writeFileSync(path, after);
  }
}
for (const root of roots) {
  try {
    walk(root);
  } catch {
    // A missing optional directory is fine.
  }
}
console.log(JSON.stringify(changes, null, 2));
if (!writable) console.log("Dry run. Add --write to apply.");
