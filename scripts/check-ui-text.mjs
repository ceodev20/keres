import fs from "node:fs";
import path from "node:path";

const roots = ["src", "web/src", "web/public", "server/src", "src-tauri/src"];
const extensions = new Set([".ts", ".tsx", ".js", ".mjs", ".rs", ".css", ".html", ".json"]);
const mojibake = ["\u00c3", "\u00e2\u20ac", "\u00c2\u00b7", "\u00f0\u0178"];
const failures = [];

function walk(directory) {
  for (const name of fs.readdirSync(directory)) {
    const full = path.join(directory, name);
    const stat = fs.statSync(full);
    if (stat.isDirectory()) {
      walk(full);
      continue;
    }
    if (!extensions.has(path.extname(name))) continue;
    const lines = fs.readFileSync(full, "utf8").split(/\r?\n/);
    lines.forEach((line, index) => {
      if (
        line.includes("\uFFFD") ||
        line.includes("\uFEFF") ||
        mojibake.some((marker) => line.includes(marker))
      ) {
        failures.push(`${full}:${index + 1}: ${line.trim()}`);
      }
    });
  }
}

for (const root of roots) walk(root);

if (failures.length > 0) {
  console.error("Corrupted UI text found:");
  for (const failure of failures) console.error(`- ${failure}`);
  process.exit(1);
}

console.log("UI text integrity: OK");
