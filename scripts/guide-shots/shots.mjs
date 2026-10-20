/**
 * Guide screenshot runner.
 *
 * Serves the app with `vite`, stubs the Tauri bridge inside system Chrome
 * (headless), and screenshots the real components with fixture data.
 * Re-run any time the UI changes: `npm run guide:shots`.
 *
 * Usage: node scripts/guide-shots/shots.mjs [--only <name>...]
 */
import { spawn } from "node:child_process";
import {
  appendFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  statSync,
  writeFileSync,
  rmSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const outDir = join(root, "src", "assets", "guide");
const RUN_LOG = join(tmpdir(), "keres-guide-shots.log");

/** Dual log: console (interactive) + file (pollable when detached). */
function logLine(line) {
  console.log(line);
  try {
    appendFileSync(RUN_LOG, `${new Date().toISOString()} [pid ${process.pid}] ${line}\n`);
  } catch {
    /* log is best-effort */
  }
}

/**
 * Single-instance lock: overlapping launches fight over the vite port and
 * Chrome profile and produce exactly the flaky timeouts seen before. A
 * second launcher exits loudly instead of joining the pile-up.
 *
 * Stale locks (killed runs) are claimed after 30 minutes — and every
 * decision is written to the run log, because a detached process that
 * dies silently is undebuggable. (Windows PID reuse makes a bare
 * pid-alive check untrustworthy on its own.)
 */
function acquireLock() {
  const lock = join(tmpdir(), "keres-guide-shots.lock");
  const now = Date.now();
  try {
    const raw = readFileSync(lock, "utf8");
    const [pidText, stampText] = raw.split(":");
    const other = Number(pidText);
    const stamp = Number(stampText);
    const ageMs = now - (Number.isFinite(stamp) ? stamp : 0);
    if (Number.isFinite(other) && other > 0 && ageMs < 30 * 60_000) {
      try {
        process.kill(other, 0);
        const msg = `another shots run is active (pid ${other}, lock age ${Math.round(ageMs / 1000)}s) — refusing to overlap`;
        console.error(msg);
        try {
          appendFileSync(RUN_LOG, `${new Date().toISOString()} ${msg}\n`);
        } catch {
          /* ignore */
        }
        process.exit(2);
      } catch {
        /* holder gone, take over */
      }
    }
  } catch {
    /* no lock yet */
  }
  writeFileSync(lock, `${process.pid}:${now}`);
  const release = () => {
    try {
      if (readFileSync(lock, "utf8").startsWith(`${process.pid}:`)) rmSync(lock);
    } catch {
      /* ignore */
    }
  };
  process.on("exit", release);
  process.on("SIGINT", () => {
    release();
    process.exit(130);
  });
}
const PORT = 1421;
const CHROME = "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";
const CHROME_FLAGS = [
  "--no-sandbox",
  "--disable-dev-shm-usage",
  "--force-device-scale-factor=1",
  // Low-RAM machines: one renderer, no background services. Slightly
  // slower shots, massively less memory pressure.
  "--renderer-process-limit=1",
  "--disable-background-networking",
  "--disable-component-update",
  "--disable-sync",
  "--no-first-run",
  "--no-default-browser-check",
];

async function launchBrowser() {
  return chromium.launch({
    executablePath: CHROME,
    headless: true,
    args: CHROME_FLAGS,
  });
}

const { initScriptSource } = await import("./harness.mjs");
const { chromium } = await import("playwright-core");

const SHOTS = [
  { name: "guide-home", route: "/", wait: '[data-testid="home-page"], main, #root' },
  { name: "guide-profiles", route: "/profiles", wait: "text=Work" },
  { name: "guide-workflows-tasks", route: "/agents", wait: "text=Weekday sheet report" },
  {
    name: "guide-workflows-schedules",
    route: "/agents",
    tab: "Schedules",
    wait: "text=Schedules",
    afterTab: "text=Weekday sheet report",
  },
  {
    name: "guide-new-task-dialog",
    route: "/agents",
    wait: "text=Weekday sheet report",
    click: '[data-testid="new-task-link"]',
    element: '[role="dialog"]',
  },
  {
    name: "guide-recorder-open",
    route: "/agents",
    wait: '[data-testid="record-flow"]',
    click: '[data-testid="record-flow"]',
    element: '[data-testid="floating-human-recorder"]',
    waitAfter: '[data-testid="floating-human-recorder"]',
  },
  {
    name: "guide-recorder-tools",
    route: "/agents",
    variant: "recorder",
    wait: '[data-testid="record-flow"]',
    click: '[data-testid="record-flow"]',
    select: { selector: 'select[aria-label="Choose a profile to record"]', value: "profile_work" },
    element: '[data-testid="floating-human-recorder"]',
    waitAfter: "text=Steps",
  },
  {
    name: "guide-workflows-recordings",
    route: "/agents",
    tab: "Recordings",
    wait: "text=Recordings",
    afterTab: "text=Morning price check",
  },
  {
    name: "guide-recorder-open",
    route: "/agents",
    tab: "Recordings",
    wait: "text=Recordings",
    afterTab: "text=Morning price check",
    click: '[data-testid="record-flow"]',
    element: '[data-testid="floating-human-recorder"]',
    waitAfter: '[data-testid="floating-human-recorder"]',
  },
  {
    name: "guide-recorder-tools",
    route: "/agents",
    variant: "recorder",
    tab: "Recordings",
    wait: "text=Recordings",
    afterTab: "text=Morning price check",
    click: '[data-testid="record-flow"]',
    select: { selector: 'select[aria-label="Choose a profile to record"]', value: "profile_work" },
    element: '[data-testid="floating-human-recorder"]',
    waitAfter: "text=Steps",
  },
  {
    name: "guide-integrations-card",
    route: "/settings",
    element: '[data-testid="integrations-card"]',
    wait: '[data-testid="trial-meter"]',
  },
  {
    name: "guide-koofr-card",
    route: "/settings",
    element: '[data-testid="koofr-card"]',
    wait: "text=user@example.com",
  },
  {
    name: "guide-account-card",
    route: "/settings",
    element: '[data-testid="account-card"]',
    wait: "text=Keres account",
  },
  {
    name: "guide-upgrade-modal",
    route: "/settings",
    variant: "trial-spent",
    wait: '[data-testid="trial-upgrade"]',
    click: '[data-testid="trial-upgrade"]',
    element: '[role="dialog"]',
    waitAfter: '[data-testid="upgrade-modal"]',
  },
  { name: "guide-diagnostics", route: "/diagnostics", wait: '[data-testid="storage-card"]' },
];

function startVite() {
  // Direct node invocation (no shell): resolves without PATH lookup and
  // dies cleanly with .kill(), unlike shell-spawned grandchildren.
  const child = spawn(
    process.execPath,
    [
      "node_modules/vite/bin/vite.js",
      "--port",
      String(PORT),
      "--strictPort",
      // IPv4 loopback explicitly: bare `localhost` may resolve to ::1 while
      // this script fetches 127.0.0.1, which then never connects.
      "--host",
      "127.0.0.1",
    ],
    { cwd: root, stdio: ["ignore", "pipe", "pipe"] },
  );
  child.stderr?.on("data", (chunk) => {
    process.stderr.write(`[vite] ${chunk}`);
  });
  child.on("error", (cause) => {
    console.error(`[vite] spawn failed: ${cause.message}`);
  });
  return child;
}

async function waitForServer() {
  const deadline = Date.now() + 90_000;
  for (;;) {
    try {
      const response = await fetch(`http://127.0.0.1:${PORT}/@vite/client`);
      if (response.ok) return;
    } catch {
      /* not up yet */
    }
    if (Date.now() > deadline) throw new Error("vite dev server did not start");
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
}

/** TIME_WAIT from a just-killed server can reject the first bind: retry. */
async function startViteReady(retries = 3) {
  for (let attempt = 1; ; attempt += 1) {
    const child = startVite();
    try {
      await waitForServer();
      return child;
    } catch (cause) {
      child.kill();
      if (attempt >= retries) throw cause;
      console.log(`[vite] retrying (${attempt}/${retries})…`);
      await new Promise((resolve) => setTimeout(resolve, 4000));
    }
  }
}

async function captureShot(page, shot, unhandled) {
  page.on("console", (message) => {
    const text = message.text();
    if (text.startsWith("__GUIDE_UNHANDLED__:")) {
      unhandled.add(text.slice("__GUIDE_UNHANDLED__:".length));
    }
  });
  await page.addInitScript({ content: initScriptSource(shot.variant ?? "default") });
  await page.goto(`http://127.0.0.1:${PORT}${shot.route}`, {
    // Never "networkidle": the Vite HMR socket stays open. Each shot
    // names its own ready selector below instead.
    // Generous navigation budget: a cold vite transforms the whole
    // /agents graph (megabyte editor) on first visit, slowly on
    // spinning disks.
    waitUntil: "domcontentloaded",
    timeout: 120_000,
  });
  await page.waitForSelector(shot.wait, { timeout: 60_000 });
  if (shot.tab) {
    await page.getByRole("tab", { name: shot.tab }).click();
    await page.waitForTimeout(800);
    if (shot.afterTab) {
      await page.waitForSelector(shot.afterTab, { timeout: 20_000 });
    }
  }
  if (shot.click) {
    await page.locator(shot.click).click();
    await page.waitForTimeout(800);
    // The post-click wait only applies when no select step follows
    // (the editor's Steps list appears after the profile pick, not
    // the Record click).
    if (shot.waitAfter && !shot.select) {
      await page.waitForSelector(shot.waitAfter, { timeout: 20_000 });
    }
  }
  if (shot.select) {
    await page.locator(shot.select.selector).selectOption(shot.select.value);
    await page.waitForTimeout(800);
    if (shot.waitAfter) {
      await page.waitForSelector(shot.waitAfter, { timeout: 20_000 });
    }
  }
  const target = join(outDir, `${shot.name}.png`);
  if (shot.element) {
    const locator = page.locator(shot.element).first();
    await locator.scrollIntoViewIfNeeded();
    await page.waitForTimeout(400);
    await locator.screenshot({ path: target });
  } else {
    await page.screenshot({ path: target });
  }
  const size = statSync(target).size;
  const status = size > 15_000 ? "ok  " : "SMALL";
  logLine(`${status} ${shot.name} (${Math.round(size / 1024)} KiB)`);
}

/** One shot, bounded: a stuck shot is skipped (logged) instead of killing
 * the whole run. A fresh page per attempt keeps wedge state isolated. */
async function captureShotBounded(context, shot, unhandled) {
  logLine(`shot ${shot.name} starting`);
  const page = await context.newPage();
  try {
    await Promise.race([
      captureShot(page, shot, unhandled),
      new Promise((_, reject) =>
        setTimeout(() => reject(new Error(`shot-timeout: ${shot.name}`)), 240_000),
      ),
    ]);
  } catch (cause) {
    // Failure evidence first: DOM state beats guessing from logs.
    try {
      const state = await page.evaluate(() => ({
        url: location.href,
        testids: [...document.querySelectorAll("[data-testid]")]
          .map((el) => el.getAttribute("data-testid"))
          .slice(0, 40),
        activeTab: document.querySelector('[role="tab"][aria-selected="true"]')?.textContent,
        bodyText: document.body.innerText.slice(0, 300).replace(/\s+/g, " "),
      }));
      logLine(`FAILED-STATE ${shot.name}: ${JSON.stringify(state)}`);
      await page.screenshot({ path: join(outDir, `FAILED-${shot.name}.png`) });
      logLine(`saved FAILED-${shot.name}.png`);
    } catch {
      /* ignore */
    }
    logLine(`SKIP ${shot.name}: ${String((cause && cause.message) || cause).split("\n")[0]}`);
  } finally {
    await page.close().catch(() => undefined);
  }
}

async function main() {
  acquireLock();
  const only = process.argv.includes("--only")
    ? process.argv.slice(process.argv.indexOf("--only") + 1)
    : null;
  const shots = only ? SHOTS.filter((shot) => only.includes(shot.name)) : SHOTS;
  if (shots.length === 0) throw new Error("no shots selected");

  mkdirSync(outDir, { recursive: true });
  const vite = await startViteReady();
  const unhandled = new Set();
  try {
    // Fresh browser per shot: a wedged renderer must never poison the
    // next shot. Launch is ~3s; isolation is worth it.
    for (const shot of shots) {
      const browser = await launchBrowser();
      try {
        const context = await browser.newContext({ viewport: { width: 1280, height: 860 } });
        await captureShotBounded(context, shot, unhandled);
        await context.close().catch(() => undefined);
      } finally {
        await browser.close().catch(() => undefined);
      }
    }
  } finally {
    // Always report fixture gaps — a shot with missing data lies.
    if (unhandled.size > 0) {
      logLine("Unhandled commands (add fixtures):");
      for (const cmd of [...unhandled].sort()) logLine(`  ${cmd}`);
    }
    vite.kill();
  }
  // Fail loudly on blanks so CI never ships an empty guide image.
  // (Skipped shots simply keep their previous capture, if any.)
  const failures = [];
  for (const shot of shots) {
    try {
      const size = statSync(join(outDir, `${shot.name}.png`)).size;
      if (size <= 15_000) failures.push(shot.name);
    } catch {
      failures.push(`${shot.name} (missing)`);
    }
  }
  if (failures.length > 0) {
    logLine(`Blank screenshots: ${failures.join(", ")}`);
    process.exitCode = 1;
  }
  logLine("run complete");
}

await main();
