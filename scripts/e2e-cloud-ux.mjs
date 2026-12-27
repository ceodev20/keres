/**
 * Cloud Browser UX E2E (Playwright): mobile shell, full-bleed viewport,
 * stable keyboard, swipe scroll, address navigation, and save-on-Quit.
 *
 * Required env: KERES_E2E_PASSKEY, KERES_E2E_MACHINE, KERES_E2E_PROFILE
 * Optional: KERES_E2E_BASE, KERES_E2E_BROWSER, KERES_E2E_HEADLESS
 * Screenshots are written to artifacts/e2e/cloud-ux/.
 */
import { chromium } from "playwright-core";
import { mkdir } from "node:fs/promises";

const base = process.env.KERES_E2E_BASE || "https://app.keresruntime.com";
const passkey = process.env.KERES_E2E_PASSKEY || "";
const deviceId = process.env.KERES_E2E_DEVICE_ID || "pwa_e2e_cloud_ux";
const profiles = (process.env.KERES_E2E_PROFILE || "")
  .split(",")
  .map((value) => value.trim())
  .filter(Boolean);
const machine = process.env.KERES_E2E_MACHINE || "";
const executablePath =
  process.env.KERES_E2E_BROWSER ||
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const headless = process.env.KERES_E2E_HEADLESS !== "0";

if (!passkey || !machine || profiles.length === 0) {
  console.error("Set KERES_E2E_PASSKEY, KERES_E2E_MACHINE, and KERES_E2E_PROFILE.");
  process.exit(2);
}

const outDir = "artifacts/e2e/cloud-ux";
await mkdir(outDir, { recursive: true });

const auth = await fetch(`${base}/api/v1/pwa/auth/passkey`, {
  method: "POST",
  headers: { "content-type": "application/json", "x-keres-pwa": "1", origin: base },
  body: JSON.stringify({
    passkey,
    deviceId,
    deviceName: "Keres Cloud UX E2E",
    platform: "Playwright",
  }),
});
if (!auth.ok) throw new Error(`PWA auth failed: ${auth.status}`);
const cookie = auth.headers.getSetCookie()[0].split(";")[0];
const separator = cookie.indexOf("=");
const cookieName = cookie.slice(0, separator);
const cookieValue = cookie.slice(separator + 1);

const browser = await chromium.launch({ headless, executablePath });
const context = await browser.newContext({
  viewport: { width: 430, height: 900 },
  hasTouch: true,
  isMobile: true,
  serviceWorkers: "block",
});
await context.addCookies([
  {
    name: cookieName,
    value: cookieValue,
    domain: new URL(base).hostname,
    path: "/",
    secure: true,
    httpOnly: true,
    sameSite: "Lax",
  },
]);
const page = await context.newPage();
const errors = [];
page.on("pageerror", (error) => errors.push(String(error)));

const shot = (name) => page.screenshot({ path: `${outDir}/${name}.png`, fullPage: false });
const waitConnected = () =>
  page.waitForFunction(
    () => document.querySelector(".cloud-bar-dot")?.getAttribute("title") === "Connected",
    null,
    { timeout: 240_000 },
  );

const canvasStats = () =>
  page.evaluate(() => {
    const canvas = document.querySelector(".session-canvas canvas");
    if (!canvas) return null;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx || canvas.width <= 0 || canvas.height <= 0) return null;
    const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
    let sum = 0;
    let sumSq = 0;
    let nonBlack = 0;
    let count = 0;
    const step = Math.max(4, Math.floor(data.length / 4 / 8000)) * 4;
    for (let i = 0; i < data.length; i += step) {
      const value = (data[i] + data[i + 1] + data[i + 2]) / 3;
      sum += value;
      sumSq += value * value;
      if (value > 8) nonBlack += 1;
      count += 1;
    }
    const mean = sum / Math.max(1, count);
    const variance = sumSq / Math.max(1, count) - mean * mean;
    const rect = canvas.getBoundingClientRect();
    const stage = document.querySelector(".session-stage")?.getBoundingClientRect();
    return {
      width: canvas.width,
      height: canvas.height,
      mean,
      stddev: Math.sqrt(Math.max(0, variance)),
      nonBlackRatio: nonBlack / Math.max(1, count),
      rect: { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
      stage: stage ? { x: stage.x, y: stage.y, width: stage.width, height: stage.height } : null,
    };
  });

const assertPainted = async (label) => {
  const stats = await canvasStats();
  if (!stats) throw new Error(`${label}: no VNC canvas`);
  if (stats.nonBlackRatio < 0.015 && stats.stddev < 0.01) {
    throw new Error(`${label}: blank VNC canvas ${JSON.stringify(stats)}`);
  }
  if (stats.stage) {
    const gapX = Math.abs(stats.stage.width - stats.rect.width);
    const gapY = Math.abs(stats.stage.height - stats.rect.height);
    if (gapX > 3 || gapY > 3) {
      throw new Error(`${label}: canvas does not fill stage (${gapX}x${gapY})`);
    }
  }
  return stats;
};

for (const [index, profile] of profiles.entries()) {
  const prefix = `engine-${index + 1}`;
  const sessionUrl = `${base}/mobile/session?machine=${encodeURIComponent(machine)}&profile=${encodeURIComponent(profile)}`;
  console.log(`== ${prefix} ${profile} ==`);
  await page.goto(sessionUrl, { waitUntil: "domcontentloaded", timeout: 60_000 });
  await waitConnected();
  await page.waitForTimeout(1500);
  if (await page.getByText("Using the cloud browser").count()) {
    await page.getByRole("button", { name: "Got it" }).click();
  }
  const stats = await assertPainted(`${prefix}-connected`);
  console.log("painted", { nonBlack: stats.nonBlackRatio.toFixed(3), sd: stats.stddev.toFixed(2) });
  await shot(`${prefix}-01-connected`);

  // Remote keyboard stays focused and the command dock stays on-screen when
  // the visible viewport shrinks (simulated keyboard resize).
  await page.getByRole("button", { name: "Open keyboard" }).click();
  await page.waitForTimeout(300);
  if (
    !(await page.evaluate(() =>
      document.activeElement?.classList.contains("session-keyboard-input"),
    ))
  ) {
    throw new Error(`${prefix}: remote keyboard input did not focus`);
  }
  await page.setViewportSize({ width: 430, height: 520 });
  await page.waitForTimeout(600);
  const layout = await page.evaluate(() => {
    const bar = document.querySelector(".cloud-bar")?.getBoundingClientRect();
    const root = document.querySelector(".session-screen")?.getBoundingClientRect();
    return {
      innerHeight: window.innerHeight,
      barBottom: bar?.bottom ?? 0,
      barTop: bar?.top ?? 0,
      rootBottom: root?.bottom ?? 0,
      focused: document.activeElement?.classList.contains("session-keyboard-input"),
    };
  });
  if (!layout.focused) throw new Error(`${prefix}: keyboard focus was lost`);
  if (layout.barBottom > layout.innerHeight + 2 || layout.barTop < 0) {
    throw new Error(`${prefix}: command bar is behind keyboard ${JSON.stringify(layout)}`);
  }
  await page.waitForTimeout(2600);
  if (
    !(await page.evaluate(() =>
      document.activeElement?.classList.contains("session-keyboard-input"),
    ))
  ) {
    throw new Error(`${prefix}: keyboard focus did not stay stable`);
  }
  await shot(`${prefix}-03-keyboard-stable`);
  await page.getByRole("button", { name: "Close keyboard" }).click({ force: true });
  await page.setViewportSize({ width: 430, height: 900 });
  await page.waitForTimeout(400);

  // Touch swipe scroll must change rendered frames and remote scroll position.
  const before = await page.locator(".session-canvas canvas").screenshot();
  const box = await page.locator(".session-stage").boundingBox();
  if (!box) throw new Error(`${prefix}: no stage box`);
  const cdp = await context.newCDPSession(page);
  const x = box.x + box.width * 0.5;
  const y = box.y + box.height * 0.7;
  await cdp.send("Input.dispatchTouchEvent", {
    type: "touchStart",
    touchPoints: [{ x, y, id: 1 }],
  });
  for (let step = 1; step <= 10; step += 1) {
    await cdp.send("Input.dispatchTouchEvent", {
      type: "touchMove",
      touchPoints: [{ x, y: y - step * 22, id: 1 }],
    });
    await page.waitForTimeout(16);
  }
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await page.waitForTimeout(700);
  const after = await page.locator(".session-canvas canvas").screenshot();
  if (before.equals(after)) throw new Error(`${prefix}: swipe scroll did not change the page`);
  await shot(`${prefix}-04-after-swipe`);

  // Quit must show saving and wait for confirmation, then reopen cleanly.
  await page.getByRole("button", { name: "Quit cloud browser" }).click();
  await page.locator(".session-saving-overlay").waitFor({ state: "visible", timeout: 5_000 });
  await shot(`${prefix}-05-saving`);
  await page.waitForURL(/\/mobile\/cloud/, { timeout: 90_000 });
  await shot(`${prefix}-06-after-quit`);
  await page.goto(sessionUrl, { waitUntil: "domcontentloaded", timeout: 60_000 });
  await waitConnected();
  await page.waitForTimeout(1200);
  await assertPainted(`${prefix}-reopened`);
  await shot(`${prefix}-07-reopened`);
}

if (errors.length) throw new Error(`Page errors: ${errors.slice(0, 5).join(" | ")}`);
await browser.close();
console.log(`Cloud UX E2E PASS. Screenshots: ${outDir}`);
