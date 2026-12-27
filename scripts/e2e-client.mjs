/** Playwright E2E: live client access console (public surface) + billing catalog. */
import { mkdirSync } from "node:fs";
import { chromium } from "playwright-core";

const BASE = process.env.KERES_E2E_BASE || "https://app.keresruntime.com";
const CHROME =
  process.env.KERES_E2E_CHROME || "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";
const HEADLESS = process.env.KERES_E2E_HEADLESS !== "0";

const catalog = await fetch("https://api.keresruntime.com/v1/billing/catalog");
if (!catalog.ok) throw new Error(`catalog ${catalog.status}`);
const body = await catalog.json();
if (!body.configured) throw new Error("billing catalog is not configured");
if (body.products.length !== 6) throw new Error("catalog product count is not 6");

const sw = await fetch(`${BASE}/client/sw.js`);
if (!sw.ok) throw new Error(`client sw ${sw.status}`);

await mkdirSync("artifacts/e2e", { recursive: true });
const browser = await chromium.launch({ executablePath: CHROME, headless: HEADLESS });
const page = await browser.newPage({
  viewport: { width: 430, height: 900 },
  isMobile: true,
  hasTouch: true,
});
const errors = [];
page.on("pageerror", (error) => errors.push(String(error)));
try {
  await page.goto(`${BASE}/client`, { waitUntil: "domcontentloaded", timeout: 60_000 });
  await page
    .getByRole("heading", { name: "Client access" })
    .waitFor({ state: "visible", timeout: 30_000 });
  await page.getByText("Client access key").waitFor({ state: "visible" });
  await page.screenshot({ path: "artifacts/e2e/client-access.png", fullPage: true });

  await page.locator("#client-key").fill("ck_wk_invalid.invalidinvalidinvalid");
  await page.getByRole("button", { name: /Continue/ }).click();
  await page
    .getByText("That access key is not valid.")
    .waitFor({ state: "visible", timeout: 20_000 });
  await page.screenshot({ path: "artifacts/e2e/client-access-invalid.png", fullPage: true });
  if (errors.length) throw new Error(`page errors: ${errors.join(" | ")}`);
  console.log("E2E client-access: PASS");
} finally {
  await browser.close();
}
