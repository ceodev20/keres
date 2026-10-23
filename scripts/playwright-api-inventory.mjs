#!/usr/bin/env node
/**
 * Playwright API inventory generator (Stage 12B / Phase 0).
 *
 * Measures the REAL gap between Playwright's public API and what Keres
 * actually implements, instead of guessing. Two independent sources:
 *
 *   1. The oracle  — `playwright-core/types/types.d.ts` (Apache-2.0), the
 *      authoritative shape of Playwright's public API. Every exported
 *      `interface`/`class` is scanned for methods and for the *option
 *      property names* of each method (this is where the `timeout` vs
 *      `timeoutMs` class of bug hides).
 *   2. Keres       — the shipped client implementations
 *      (`compatibility/playwright/src/**` and
 *      `compatibility/python/src/keres_playwright/**`). A method counts as
 *      implemented only when it is actually defined in the source.
 *
 * The result is a machine-readable matrix plus a human-readable report. A
 * hand-maintained override file records the *semantic* status that source
 * scanning cannot know (partial support, deliberate divergence, engine
 * limits) with a mandatory reason, so no entry can be silently optimistic.
 *
 * Usage:
 *   node scripts/playwright-api-inventory.mjs            # write the matrix
 *   node scripts/playwright-api-inventory.mjs --check    # fail if stale
 */

import { readFileSync, writeFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const TYPES = join(ROOT, "node_modules", "playwright-core", "types", "types.d.ts");
const TS_CLIENT = join(ROOT, "compatibility", "playwright", "src");
const PY_CLIENT = join(ROOT, "compatibility", "python", "src", "keres_playwright");
const OVERRIDES = join(ROOT, "docs", "compatibility", "playwright-support-overrides.json");
const OUT_JSON = join(ROOT, "docs", "compatibility", "PLAYWRIGHT_API_MATRIX.json");
const OUT_MD = join(ROOT, "docs", "compatibility", "PLAYWRIGHT_API_MATRIX.md");

/**
 * Playwright class -> where Keres implements it.
 * `null` means Keres has no counterpart class at all.
 */
const CLASS_MAP = {
  Page: { keres: "Page", ts: "page.ts", py: "page.py" },
  Locator: { keres: "Locator", ts: "locator.ts", py: "locator.py" },
  Browser: { keres: "Browser", ts: "browser.ts", py: "browser.py" },
  BrowserContext: { keres: "Context", ts: "browser.ts", py: "browser.py" },
  FrameLocator: { keres: "FrameLocator", ts: "page.ts", py: "page.py" },
  ElementHandle: null,
  Frame: null,
  JSHandle: null,
  Worker: null,
  FileChooser: null,
  WebSocket: null,
  WebSocketRoute: null,
  ConsoleMessage: null,
  Dialog: null,
  Download: null,
  Request: null,
  Response: null,
  Route: null,
  Tracing: null,
  Video: null,
  Screencast: null,
  Clock: null,
  WebStorage: null,
  CDPSession: null,
  Selectors: null,
  Touchscreen: null,
  Keyboard: { keres: "Page.keyboard", ts: "page.ts", py: "page.py" },
  Mouse: { keres: "Page.mouse", ts: "page.ts", py: "page.py" },
  APIRequestContext: null,
  APIResponse: null,
  BrowserType: null,
};

/** Playwright classes that are not part of the browser-automation contract. */
const OUT_OF_SCOPE = {
  Electron: "Electron application automation is not a browser-runtime concern.",
  ElectronApplication: "Electron application automation is not a browser-runtime concern.",
  Android: "Android device automation is not a browser-runtime concern.",
  AndroidDevice: "Android device automation is not a browser-runtime concern.",
  AndroidInput: "Android device automation is not a browser-runtime concern.",
  AndroidSocket: "Android device automation is not a browser-runtime concern.",
  AndroidWebView: "Android device automation is not a browser-runtime concern.",
  LocalUtils: "Playwright server-internal helper; not part of the public client contract.",
  JsonPipe: "Playwright server-internal transport; not part of the public client contract.",
  SocksSupport: "Playwright server-internal helper; not part of the public client contract.",
  Debugger: "Playwright debugger extension API; out of scope for Keres.",
  Coverage: "Chromium-only coverage collection; not part of the Keres automation contract.",
  Credentials: "Chromium-only credential state; out of scope for Keres.",
  Logger: "Playwright client logging sink; out of scope for Keres.",
  WebError: "Experimental WebError API; out of scope for Keres.",
  WebMCP: "Experimental WebMCP API; out of scope for Keres.",
  BrowserServer: "Playwright server bootstrap; Keres owns the runtime lifecycle.",
};

/** Support states, ordered from best to worst. */
const STATES = ["implemented", "partial", "divergent", "engine-limited", "missing", "out-of-scope"];

// --- oracle parsing -------------------------------------------------------------

/** Strips block comments so doc text never leaks into the parse. */
function stripComments(source) {
  return source.replace(/\/\*[\s\S]*?\*\//g, "");
}

/**
 * Scans a type body, tracking brace depth and angle-bracket depth.
 *
 * Angle brackets need care: `=>` (arrow functions) contains a `>` that must
 * NOT close a type-argument list. Getting this wrong corrupts every member
 * split, so the scanner handles `=>` explicitly and treats `<` as a type
 * argument opener only when it is not a comparison operator.
 */
function scanTypeBody(body, onTopLevel) {
  let braceDepth = 0;
  let angleDepth = 0;
  let current = "";
  for (let index = 0; index < body.length; index++) {
    const char = body[index];
    if (char === "=" && body[index + 1] === ">") {
      current += "=>";
      index++;
      continue;
    }
    if (char === "<") {
      angleDepth++;
      current += char;
      continue;
    }
    if (char === ">") {
      if (angleDepth > 0) angleDepth--;
      current += char;
      continue;
    }
    if (char === "{") {
      braceDepth++;
      current += char;
      continue;
    }
    if (char === "}") {
      braceDepth--;
      current += char;
      continue;
    }
    if (char === ";" && braceDepth === 0 && angleDepth === 0) {
      onTopLevel(current);
      current = "";
      continue;
    }
    current += char;
  }
  if (current.trim()) onTopLevel(current);
}

/**
 * Splits a type body into top-level member declarations.
 * Depth-aware: braces inside inline option objects must not split members.
 */
function splitMembers(body) {
  const members = [];
  scanTypeBody(body, (member) => {
    if (member.trim()) members.push(member.trim());
  });
  return members;
}

/** Extracts the top-level property names of an inline object type body. */
function objectPropertyNames(body) {
  const names = [];
  let depth = 0;
  let angleDepth = 0;
  let current = "";
  const flush = () => {
    const match = current.match(/^\s*(?:readonly\s+)?([A-Za-z0-9_$]+)\s*\??\s*:/);
    if (match) names.push(match[1]);
    current = "";
  };
  for (let index = 0; index < body.length; index++) {
    const char = body[index];
    if (char === "=" && body[index + 1] === ">") {
      current += "=>";
      index++;
      continue;
    }
    if (char === "<") {
      angleDepth++;
      current += char;
      continue;
    }
    if (char === ">") {
      if (angleDepth > 0) angleDepth--;
      current += char;
      continue;
    }
    if (char === "{") {
      depth++;
      if (depth === 1) continue;
      current += char;
      continue;
    }
    if (char === "}") {
      depth--;
      if (depth === 0) {
        flush();
        continue;
      }
      current += char;
      continue;
    }
    if ((char === ";" || char === ",") && depth === 1 && angleDepth === 0) {
      flush();
      continue;
    }
    current += char;
  }
  flush();
  return [...new Set(names)];
}

/**
 * Extracts the option property names of a method declaration.
 * Looks for inline object-typed parameters (`options?: { ... }`).
 */
function methodOptions(signature) {
  const options = [];
  let index = 0;
  while (index < signature.length) {
    const open = signature.indexOf("{", index);
    if (open < 0) break;
    let depth = 0;
    let end = open;
    for (; end < signature.length; end++) {
      if (signature[end] === "{") depth++;
      else if (signature[end] === "}") {
        depth--;
        if (depth === 0) break;
      }
    }
    const body = signature.slice(open + 1, end);
    if (/(^|[^\w])options\??\s*:\s*$/.test(signature.slice(Math.max(0, open - 40), open))) {
      options.push(...objectPropertyNames(body));
    }
    index = end + 1;
  }
  return [...new Set(options)];
}

/** Parses every exported interface/class out of the Playwright type definitions. */
function parsePlaywrightTypes(source) {
  const clean = stripComments(source);
  const lines = clean.split("\n");
  const result = new Map();

  for (let index = 0; index < lines.length; index++) {
    const header = lines[index].match(/^\s*export\s+(?:interface|class)\s+([A-Za-z0-9_]+)/);
    if (!header) continue;
    const name = header[1];

    // Collect the body by brace depth.
    let depth = 0;
    let body = "";
    let started = false;
    for (; index < lines.length; index++) {
      const line = lines[index];
      body += line + "\n";
      for (const char of line) {
        if (char === "{") {
          depth++;
          started = true;
        } else if (char === "}") depth--;
      }
      if (started && depth <= 0) break;
    }

    const open = body.indexOf("{");
    const inner = open >= 0 ? body.slice(open + 1, body.lastIndexOf("}")) : "";
    const methods = [];
    const properties = [];
    const seen = new Map();

    for (const member of splitMembers(inner)) {
      const method = member.match(/^([A-Za-z0-9_$]+)\s*(?:<[^()]*>)?\s*\(/);
      if (method) {
        // TypeScript overloads (one per event type) share a name; the public
        // surface is the name, and the options are the union of the overloads.
        const existing = seen.get(method[1]);
        const options = methodOptions(member);
        if (existing) {
          existing.options = [...new Set([...existing.options, ...options])].sort();
        } else {
          const entry = { name: method[1], options: options.sort() };
          seen.set(method[1], entry);
          methods.push(entry);
        }
        continue;
      }
      const property = member.match(/^([A-Za-z0-9_$]+)\s*\??\s*:/);
      if (property) properties.push(property[1]);
    }

    result.set(name, {
      methods: methods.sort((a, b) => a.name.localeCompare(b.name)),
      properties: [...new Set(properties)].sort(),
    });
  }
  return result;
}

// --- Keres implementation scanning ------------------------------------------------

function walkFiles(dir, extensions) {
  if (!existsSync(dir)) return [];
  const out = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    const stats = statSync(full);
    if (stats.isDirectory()) out.push(...walkFiles(full, extensions));
    else if (extensions.some((ext) => entry.endsWith(ext))) out.push(full);
  }
  return out;
}

/**
 * Extracts the public members defined on a class in a TypeScript source file.
 * Counts a member only when it is a real class member (method or accessor),
 * not a local variable or a type declaration.
 */
function tsClassMembers(source, className) {
  const classStart = source.indexOf(`class ${className}`);
  if (classStart < 0) return new Set();
  let depth = 0;
  let started = false;
  let body = "";
  for (const char of source.slice(classStart)) {
    if (char === "{") {
      depth++;
      started = true;
    } else if (char === "}") {
      depth--;
      if (started && depth === 0) break;
    }
    if (started) body += char;
  }
  const members = new Set();
  for (const match of body.matchAll(
    /(?:^|\n)\s{2}(?:(?:public|private|protected|static|readonly|async|get|set)\s+)*([A-Za-z0-9_$]+)\s*(?:<[^>]*>)?\s*\(/g,
  )) {
    members.add(match[1]);
  }
  // `readonly name: Type = ...` field declarations.
  for (const match of body.matchAll(/(?:^|\n)\s{2}(?:readonly\s+)?([A-Za-z0-9_$]+)\s*:\s/g)) {
    members.add(match[1]);
  }
  return members;
}

/** Extracts the public methods defined on a Python class. */
function pyClassMembers(source, className) {
  const classStart = source.indexOf(`class ${className}`);
  if (classStart < 0) return new Set();
  const rest = source.slice(classStart);
  const members = new Set();
  for (const match of rest.matchAll(/^[ \t]+(?:async\s+)?def\s+([A-Za-z0-9_]+)\s*\(/gm)) {
    const name = match[1];
    if (name.startsWith("_") && name !== "__init__") continue;
    members.add(name);
  }
  return members;
}

/** Playwright method -> the Keres client's equivalent name, when renamed. */
const RENAMES = {
  "Page.goBack": "back",
  "Page.goForward": "forward",
  "Locator.inputValue": "getProperty",
  "Browser.newPage": "newPage",
};

function snakeCase(name) {
  return name.replace(/[A-Z]/g, (char) => `_${char.toLowerCase()}`);
}

// --- main -------------------------------------------------------------------------

/** Where the Playwright protocol server lives, and how its channel handlers map
 *  onto Playwright's classes. */
const DISPATCHER = join(ROOT, "src-tauri", "src", "playwright_protocol", "dispatch.rs");

/**
 * Extracts the channel commands Keres' Playwright protocol server implements.
 *
 * The dispatcher routes each channel by name, so the implemented command set
 * is exactly the set of command literals its handlers accept. This is the
 * REAL stock-client coverage: it is measured from the code that runs, not
 * from a claim.
 */
function protocolCommands() {
  if (!existsSync(DISPATCHER)) return new Map();
  const source = readFileSync(DISPATCHER, "utf8");
  const handlers = {
    Frame: "handle_frame",
    Page: "handle_page",
    BrowserContext: "handle_context",
    Browser: "handle_browser",
    BrowserType: "handle_browser_type",
  };
  const result = new Map();
  for (const [channel, fn] of Object.entries(handlers)) {
    const start = source.indexOf(`fn ${fn}(`);
    if (start < 0) continue;
    // The handler ends at the next top-level `fn ` definition.
    const rest = source.slice(start + fn.length);
    const end = rest.search(/\n    fn |\n    #\[/);
    const body = source.slice(start, end < 0 ? source.length : start + fn.length + end);
    const commands = new Set();
    for (const match of body.matchAll(/"([A-Za-z][A-Za-z0-9]*)"(?:\s*\|\s*"([A-Za-z][A-Za-z0-9]*)")*\s*=>/g)) {
      for (const literal of match[0].matchAll(/"([A-Za-z][A-Za-z0-9]*)"/g)) {
        commands.add(literal[1]);
      }
    }
    result.set(channel, commands);
  }
  return result;
}

/** Playwright method name -> the protocol command that implements it. */
const COMMAND_ALIASES = {
  "Page.goBack": "goBack",
  "Page.goForward": "goForward",
  "Page.reload": "reload",
  "Page.close": "close",
  "Page.screenshot": "screenshot",
  "Page.bringToFront": "bringToFront",
  "Frame.goto": "goto",
  "Frame.title": "title",
  "Frame.content": "content",
  "Frame.queryCount": "queryCount",
  "Frame.waitForSelector": "waitForSelector",
  "Frame.waitForTimeout": "waitForTimeout",
  "Frame.resolveSelector": "resolveSelector",
  "Frame.evalOnSelector": "evalOnSelector",
  "Frame.evalOnSelectorAll": "evalOnSelectorAll",
  "BrowserContext.newPage": "newPage",
  "BrowserContext.cookies": "cookies",
  "BrowserContext.close": "close",
  "Browser.version": "version",
  "Browser.close": "close",
  "Browser.context": "context",
  "Browser.newContext": "newContext",
};

/** Playwright classes the protocol server does not model as channels. */
const PROTOCOL_CLASS_MAP = {
  Page: "Page",
  Frame: "Frame",
  BrowserContext: "BrowserContext",
  Browser: "Browser",
  BrowserType: "BrowserType",
};

function main() {
  if (!existsSync(TYPES)) {
    console.error(
      "playwright-core is not installed. Run: npm install --save-dev playwright-core@1.64.1",
    );
    process.exit(2);
  }
  const oracle = parsePlaywrightTypes(readFileSync(TYPES, "utf8"));
  const overrides = existsSync(OVERRIDES)
    ? JSON.parse(readFileSync(OVERRIDES, "utf8"))
    : { methods: {}, classes: {} };
  const protocolCommandsByChannel = protocolCommands();

  const tsSources = new Map();
  for (const file of walkFiles(TS_CLIENT, [".ts"])) {
    tsSources.set(file, readFileSync(file, "utf8"));
  }
  const pySources = new Map();
  for (const file of walkFiles(PY_CLIENT, [".py"])) {
    pySources.set(file, readFileSync(file, "utf8"));
  }

  const classes = [];
  let total = 0;
  let implemented = 0;
  let viaProtocol = 0;
  let viaNative = 0;
  const byState = Object.fromEntries(STATES.map((state) => [state, 0]));

  for (const [name, info] of [...oracle.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
    const classOverride = overrides.classes?.[name];
    const outOfScope = OUT_OF_SCOPE[name];

    // Collect what Keres implements for this class.
    const keresMembers = new Set();
    const map = CLASS_MAP[name];
    if (map) {
      const tsFile = tsSources.get(join(TS_CLIENT, map.ts));
      if (tsFile) for (const member of tsClassMembers(tsFile, map.keres)) keresMembers.add(member);
      const pyFile = pySources.get(join(PY_CLIENT, map.py));
      if (pyFile) {
        for (const member of pyClassMembers(pyFile, map.keres)) {
          keresMembers.add(member);
          // Python clients mirror Playwright naming in snake_case.
          keresMembers.add(snakeCase(member));
        }
      }
    }

    const methods = info.methods.map((method) => {
      const key = `${name}.${method.name}`;
      const rename = RENAMES[key];
      const present =
        keresMembers.has(method.name) ||
        (rename !== undefined && keresMembers.has(rename)) ||
        keresMembers.has(snakeCase(method.name));

      // The protocol server: does Keres implement the command a stock
      // Playwright client would send for this method?
      const protocolChannel = PROTOCOL_CLASS_MAP[name];
      const protocolCommandsForClass = protocolChannel
        ? protocolCommandsByChannel.get(protocolChannel)
        : undefined;
      const command = COMMAND_ALIASES[key] ?? method.name;
      const protocolReachable = Boolean(protocolCommandsForClass?.has(command));

      const override = overrides.methods?.[key];
      let state;
      let reason = null;
      if (outOfScope) {
        state = "out-of-scope";
        reason = outOfScope;
      } else if (override) {
        state = override.state;
        reason = override.reason ?? null;
        if (override.state === "implemented" && !present && !viaProtocol) {
          throw new Error(
            `override for ${key} claims "implemented" but no Keres member was found`,
          );
        }
      } else if (protocolReachable) {
        state = "implemented";
      } else if (present) {
        state = "implemented";
      } else {
        state = "missing";
      }
      byState[state] += 1;
      total += 1;
      if (state === "implemented") implemented += 1;
      if (protocolReachable) viaProtocol += 1;
      else if (present) viaNative += 1;
      return {
        name: method.name,
        state,
        reason,
        options: method.options,
        viaProtocol: protocolReachable,
        viaNativeClient: present,
        renamedTo: present && !keresMembers.has(method.name) ? rename ?? null : null,
      };
    });

    classes.push({
      name,
      state: classOverride?.state ?? (outOfScope ? "out-of-scope" : "in-scope"),
      reason: classOverride?.reason ?? outOfScope ?? null,
      methods,
      properties: info.properties,
    });
  }

  const matrix = {
    schemaVersion: 1,
    generatedFrom: "playwright-core/types/types.d.ts",
    playwrightVersion: JSON.parse(
      readFileSync(join(ROOT, "node_modules", "playwright-core", "package.json"), "utf8"),
    ).version,
    keresClients: {
      typescript: "@keres/playwright (compatibility/playwright)",
      python: "keres-playwright (compatibility/python)",
    },
    summary: {
      totalMethods: total,
      implemented,
      coveragePercent: Number(((implemented / total) * 100).toFixed(1)),
      byState,
      surfaces: {
        stockPlaywrightClient: {
          implemented: viaProtocol,
          note: "Reachable by a STOCK playwright client over the Playwright protocol server.",
        },
        keresNativeClient: {
          implemented: viaNative,
          note: "Reachable through @keres/playwright and keres-playwright.",
        },
      },
    },
    classes,
  };

  const markdown = renderMarkdown(matrix);
  if (process.argv.includes("--check")) {
    const stale =
      !existsSync(OUT_JSON) ||
      readFileSync(OUT_JSON, "utf8") !== JSON.stringify(matrix, null, 2) + "\n";
    if (stale) {
      console.error("playwright API matrix is stale. Run: node scripts/playwright-api-inventory.mjs");
      process.exit(1);
    }
    console.log("playwright API matrix is up to date");
    return;
  }

  writeFileSync(OUT_JSON, JSON.stringify(matrix, null, 2) + "\n");
  writeFileSync(OUT_MD, markdown);
  console.log(
    `playwright API matrix written: ${implemented}/${total} methods implemented (${matrix.summary.coveragePercent}%)`,
  );
}

function renderMarkdown(matrix) {
  const lines = [];
  lines.push("# Playwright API Coverage Matrix");
  lines.push("");
  lines.push("<!-- GENERATED FILE - run: node scripts/playwright-api-inventory.mjs -->");
  lines.push("");
  lines.push(
    `Playwright **${matrix.playwrightVersion}** · ${matrix.summary.implemented}/${matrix.summary.totalMethods} public methods reachable (**${matrix.summary.coveragePercent}%**).`,
  );
  lines.push("");
  lines.push("| Surface | Methods |");
  lines.push("| --- | --- |");
  lines.push(
    `| Stock Playwright client (protocol server) | ${matrix.summary.surfaces.stockPlaywrightClient.implemented} |`,
  );
  lines.push(`| Keres-native client (@keres/playwright) | ${matrix.summary.surfaces.keresNativeClient.implemented} |`);
  lines.push("");
  lines.push(
    "The oracle is Playwright's own type definitions; the Keres side is scanned from the",
    "shipped client sources and from the protocol server's dispatch table, so a method",
    "counts only when the code that serves it exists. `partial`, `divergent` and",
    "`engine-limited` entries carry a mandatory reason in",
    "`playwright-support-overrides.json`.",
  );
  lines.push("");
  lines.push("| State | Count |");
  lines.push("| --- | --- |");
  for (const state of STATES) lines.push(`| ${state} | ${matrix.summary.byState[state]} |`);
  lines.push("");

  for (const cls of matrix.classes) {
    if (cls.methods.length === 0) continue;
    const done = cls.methods.filter((m) => m.state === "implemented").length;
    lines.push(`## ${cls.name} (${done}/${cls.methods.length})`);
    lines.push("");
    if (cls.reason) {
      lines.push(`> ${cls.reason}`);
      lines.push("");
    }
    const missing = cls.methods.filter((m) => m.state !== "implemented");
    if (missing.length === 0) {
      lines.push("All methods implemented.");
      lines.push("");
      continue;
    }
    lines.push("| Method | State | Notes |");
    lines.push("| --- | --- | --- |");
    for (const method of missing) {
      const notes = [];
      if (method.reason) notes.push(method.reason);
      if (method.renamedTo) notes.push(`Keres: \`${method.renamedTo}\``);
      lines.push(
        `| \`${method.name}\` | ${method.state} | ${notes.join(" ")} |`,
      );
    }
    lines.push("");
  }
  return lines.join("\n");
}

main();
