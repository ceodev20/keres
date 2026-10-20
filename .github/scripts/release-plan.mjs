// Release/CI planner: turns a target list into the build matrix, the feed
// fragments and the platform keys the update feed MUST cover.
//
// The project ships Windows first: macOS and Linux joins the plan only when
// its target is enabled. One script, one source of truth - the workflows ask
// it what to build, and the feed merger asks it what a complete feed means.
//
// Usage:
//   node release-plan.mjs "windows"                 # GitHub_OUTPUT format
//   node release-plan.mjs "windows,macos" --json    # plain JSON (local use)
//
// A target list may be empty -> the plan fails loudly: a release with no
// platform is a release that reaches nobody.

import { writeFileSync } from "node:fs";

const TARGETS = {
  windows: {
    name: "windows-x86_64",
    os: "windows-latest",
    bundles: "msi nsis",
    fragment: "fragment-windows.json",
    // The Windows updater hands the artifact to msiexec (MSI) or the NSIS
    // installer (/S). The MSI is the feed artifact; the NSIS .exe ships
    // alongside it for first-time installs.
    platforms: ["windows-x86_64"],
  },
  macos: {
    name: "macos-universal",
    os: "macos-latest",
    bundles: "dmg app",
    target: "universal-apple-darwin",
    fragment: "fragment-macos.json",
    // One universal build serves both Apple Silicon and Intel.
    platforms: ["darwin-aarch64", "darwin-x86_64"],
  },
  linux: {
    name: "linux-x86_64",
    os: "ubuntu-22.04",
    bundles: "appimage deb",
    fragment: "fragment-linux.json",
    platforms: ["linux-x86_64"],
  },
};

export function plan(targetList) {
  const names = String(targetList ?? "")
    .split(",")
    .map((name) => name.trim().toLowerCase())
    .filter((name) => name.length > 0);

  const unknown = names.filter((name) => !TARGETS[name]);
  if (unknown.length > 0) {
    throw new Error(
      `unknown release target(s): ${unknown.join(", ")} (known: ${Object.keys(TARGETS).join(", ")})`,
    );
  }
  if (names.length === 0) {
    throw new Error("no release targets enabled - a release that reaches nobody is not a release");
  }

  // Stable order regardless of how the list was written, so a plan diff is
  // meaningful.
  const ordered = Object.keys(TARGETS).filter((name) => names.includes(name));

  const matrix = ordered.map((name) => {
    const target = TARGETS[name];
    const entry = {
      target: name,
      name: target.name,
      os: target.os,
      bundles: target.bundles,
      fragment: target.fragment,
    };
    if (target.target) entry.target_triple = target.target;
    return entry;
  });

  const required = [];
  for (const name of ordered) {
    for (const key of TARGETS[name].platforms) {
      if (!required.includes(key)) required.push(key);
    }
  }

  return {
    targets: ordered,
    // `matrix` is the GitHub Actions shape (a mapping with `include`);
    // `entries` is the plain list, for humans and local tooling.
    matrix: { include: matrix },
    entries: matrix,
    required,
    fragments: ordered.map((name) => TARGETS[name].fragment),
  };
}

function toGitHubOutput(result) {
  const lines = [];
  const emit = (key, value) => {
    const delimiter = `EOF_${key.toUpperCase()}`;
    lines.push(`${key}<<${delimiter}`);
    lines.push(value);
    lines.push(delimiter);
  };
  emit("targets", result.targets.join(","));
  emit("matrix", JSON.stringify(result.matrix));
  emit("required", result.required.join(","));
  emit("fragments", result.fragments.join(" "));
  return lines.join("\n");
}

const isMain = process.argv[1] && import.meta.url.endsWith(process.argv[1].replace(/\\/g, "/"));
if (isMain) {
  const args = process.argv.slice(2);
  const list = args.find((arg) => !arg.startsWith("--")) ?? "";
  const result = plan(list);
  if (args.includes("--json")) {
    console.log(JSON.stringify(result, null, 2));
  } else {
    process.stdout.write(`${toGitHubOutput(result)}\n`);
  }
}

export { TARGETS, toGitHubOutput };
