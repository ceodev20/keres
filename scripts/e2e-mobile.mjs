import { chromium } from "playwright-core";
import { mkdir } from "node:fs/promises";

const base = process.env.KERES_E2E_BASE || "https://app.keresruntime.com";
const passkey = process.env.KERES_E2E_PASSKEY || "";
const deviceId = process.env.KERES_E2E_DEVICE_ID || "pwa_e2e_mobile";
const profileList = (process.env.KERES_E2E_PROFILE || "")
  .split(",")
  .map((value) => value.trim())
  .filter(Boolean);
const machine = process.env.KERES_E2E_MACHINE || "";
const executablePath =
  process.env.KERES_E2E_BROWSER ||
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const headless = process.env.KERES_E2E_HEADLESS !== "0";

if (!passkey || !machine || profileList.length === 0) {
  console.error(
    "Set KERES_E2E_PASSKEY, KERES_E2E_MACHINE, and KERES_E2E_PROFILE (comma separated).",
  );
  process.exit(2);
}

const auth = await fetch(`${base}/api/v1/pwa/auth/passkey`, {
  method: "POST",
  headers: { "content-type": "application/json", "x-keres-pwa": "1", origin: base },
  body: JSON.stringify({
    passkey,
    deviceId,
    deviceName: "Keres E2E mobile",
    platform: "Playwright",
  }),
});
if (!auth.ok) {
  console.error("PWA authentication failed:", auth.status, await auth.text());
  process.exit(1);
}
const cookie = auth.headers.getSetCookie()[0].split(";")[0];
const separator = cookie.indexOf("=");
const cookieName = cookie.slice(0, separator);
const cookieValue = cookie.slice(separator + 1);

await mkdir("artifacts/e2e", { recursive: true });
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
await context.grantPermissions(["clipboard-read", "clipboard-write"]);
const page = await context.newPage();
const consoleErrors = [];
page.on("console", (message) => {
  if (message.type() === "error") consoleErrors.push(message.text());
});
page.on("pageerror", (error) => consoleErrors.push(String(error)));

const focus = { offsetY: 0, viewportWidth: 430, viewportHeight: 900 };
page.on("websocket", (socket) => {
  socket.on("framereceived", (frame) => {
    try {
      const text = frame.toString();
      if (!text.includes("offsetY")) return;
      const data = JSON.parse(text);
      if (Number.isFinite(data.offsetY)) focus.offsetY = data.offsetY;
      if (data.viewport) {
        focus.viewportWidth = data.viewport.width;
        focus.viewportHeight = data.viewport.height;
      }
    } catch {
      // Control frames include non-JSON traffic.
    }
  });
});

const sessionUrl = (profileId) =>
  `${base}/mobile/session?machine=${encodeURIComponent(machine)}&profile=${encodeURIComponent(profileId)}`;
const connected = () =>
  page.waitForFunction(
    () => document.querySelector(".cloud-bar-dot")?.getAttribute("title") === "Connected",
    null,
    { timeout: 240_000 },
  );
const shot = (name) => page.screenshot({ path: `artifacts/e2e/${name}.png`, fullPage: true });
const canvasBox = async () => {
  const box = await page.locator(".session-canvas canvas").boundingBox();
  if (!box) throw new Error("Remote canvas is not visible");
  return box;
};
const dismissGuide = async () => {
  if (await page.getByText("Using the cloud browser").count()) {
    await page.getByLabel("Don't show again").check();
    await page.getByRole("button", { name: "Got it" }).click();
  }
};
const openUrlFromAddressBar = async (value) => {
  const box = await canvasBox();
  const dims = await page.evaluate(() => {
    const canvas = document.querySelector(".session-canvas canvas");
    return { width: canvas?.width ?? 0, height: canvas?.height ?? 0 };
  });
  const chromeHeight = focus.offsetY || 84;
  const ratio = dims.height > 0 ? box.height / dims.height : 1;
  const y = box.y + chromeHeight * 0.92 * ratio;
  const x = box.x + box.width / 2;
  await page.mouse.click(x, y);
  await page.waitForFunction(
    () => document.activeElement?.classList.contains("session-keyboard-input"),
    null,
    { timeout: 10_000 },
  );
  await page.keyboard.type(value);
  await page.keyboard.press("Enter");
  await page.waitForTimeout(5_000);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
  const navBox = await canvasBox();
  await page.mouse.click(navBox.x + navBox.width / 2, navBox.y + navBox.height / 2);
  await page.waitForTimeout(800);
  await shot(`after-${value.replace(/[^a-z0-9]+/gi, "-")}`);
};
const clipboardText = async () => await page.evaluate(() => navigator.clipboard.readText());
const contextMenuPrevented = async () =>
  await page.evaluate(() => {
    const stage = document.querySelector(".session-stage");
    const event = new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 20,
      clientY: 20,
    });
    stage.dispatchEvent(event);
    return event.defaultPrevented;
  });

for (const [index, profile] of profileList.entries()) {
  const label = `engine-${index + 1}`;
  console.log(`\n== ${label}: profile ${profile} ==`);
  await page.goto(sessionUrl(profile), { waitUntil: "domcontentloaded", timeout: 60_000 });
  await connected();
  await page.waitForTimeout(2_000);
  await shot(`${label}-connected`);
  await dismissGuide();
  console.log(`focus offset: ${focus.offsetY}`);

  const beforeKeyboard = await canvasBox();
  await page.getByRole("button", { name: "Open keyboard" }).click();
  await page.waitForTimeout(300);
  await shot(`${label}-keyboard-open`);
  const keyboardActive = await page.evaluate(() =>
    document.activeElement?.classList.contains("session-keyboard-input"),
  );
  if (!keyboardActive) throw new Error("Keyboard input did not take focus");
  const afterKeyboard = await canvasBox();
  if (Math.abs(beforeKeyboard.width - afterKeyboard.width) > 1)
    throw new Error("Keyboard changed canvas width");
  await page.getByRole("button", { name: "Close keyboard" }).click({ force: true });
  await page.waitForTimeout(250);

  await openUrlFromAddressBar("https://example.net");
  await page.getByRole("button", { name: "All" }).click();
  await page.waitForTimeout(900);
  await shot(`${label}-select-all`);
  await page.getByRole("button", { name: "Copy from browser" }).click();
  await page.waitForTimeout(2_500);
  const allText = await clipboardText();
  if (!allText || allText.length < 100 || !allText.toLowerCase().includes("domain"))
    throw new Error(`Select-all copy failed (${allText.length} chars)`);
  console.log(`select-all copy: ${allText.length} chars`);

  await page.mouse.move(beforeKeyboard.x + beforeKeyboard.width * 0.45, beforeKeyboard.y + 220);
  await page.mouse.down();
  await page.waitForTimeout(680);
  await page.mouse.move(beforeKeyboard.x + beforeKeyboard.width * 0.7, beforeKeyboard.y + 270, {
    steps: 6,
  });
  await page.mouse.up();
  await page.waitForTimeout(400);
  await shot(`${label}-long-press-selection`);
  await page.getByRole("button", { name: "Copy from browser" }).click();
  await page.waitForTimeout(2_000);
  const selectionText = await clipboardText();
  console.log(`selection copy: ${selectionText.length} chars`);
  if (await page.locator(".selection-menu").count())
    await page.getByRole("button", { name: "Select all" }).click();
  if (!(await contextMenuPrevented())) throw new Error("Context menu was not prevented");

  await page.mouse.move(
    beforeKeyboard.x + beforeKeyboard.width / 2,
    beforeKeyboard.y + beforeKeyboard.height * 0.55,
  );
  await page.mouse.down();
  for (let step = 0; step < 8; step += 1) {
    await page.mouse.move(
      beforeKeyboard.x + beforeKeyboard.width / 2,
      beforeKeyboard.y + beforeKeyboard.height * 0.55 - step * 22,
    );
  }
  await page.mouse.up();
  await page.waitForTimeout(600);
  await shot(`${label}-after-scroll`);
  if (await page.locator(".selection-menu").count())
    throw new Error("Selection menu stayed visible after scroll");

  await page.getByRole("button", { name: "Open keyboard" }).click();
  await page.waitForTimeout(300);
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "More browser controls" }).click();
  await page.waitForTimeout(250);
  await shot(`${label}-more-menu`);
  await page.getByRole("button", { name: "Tab" }).click();
  await page.waitForTimeout(300);
  await page.getByRole("button", { name: "More browser controls" }).click();
  await page.getByRole("button", { name: "Enter" }).click();
  await page.getByRole("button", { name: "Close keyboard" }).click({ force: true });
  await page.getByRole("button", { name: "Back" }).click();
  await page.waitForTimeout(2_500);
  await shot(`${label}-after-back`);
  await page.getByRole("button", { name: "Forward" }).click();
  await page.waitForTimeout(2_500);
  await shot(`${label}-after-forward`);
  await page.getByRole("button", { name: "Reload" }).click();
  await page.waitForTimeout(3_000);
  await shot(`${label}-after-reload`);

  await openUrlFromAddressBar("nairaland.com");
  await page.waitForTimeout(3_000);
  await shot(`${label}-bare-domain`);

  const errors = consoleErrors.filter((message) => !/WebGL|Fingerprint/i.test(message));
  if (errors.length > 0) {
    console.warn(`${label} console errors:`, errors.slice(0, 5));
  }
}

await browser.close();
console.log("\nMobile Playwright E2E screenshots written to artifacts/e2e/.");
