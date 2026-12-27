// Operator console E2E. Requires KERES_OPERATOR_KEY.
// Optional: KERES_APP_URL (default https://app.keresruntime.com).
import { mkdir } from "node:fs/promises";
import { chromium } from "playwright-core";

const BASE = process.env.KERES_APP_URL ?? "https://app.keresruntime.com";
const KEY = process.env.KERES_OPERATOR_KEY ?? "";
const CHROME = process.env.KERES_CHROME ?? "C:/Program Files/Google/Chrome/Application/chrome.exe";
const OUT = "artifacts/e2e";

if (!KEY) {
  console.error("KERES_OPERATOR_KEY is required");
  process.exit(1);
}

async function shot(page, name) {
  await page.screenshot({ path: `${OUT}/operator-${name}.png`, fullPage: true });
}

const browser = await chromium.launch({
  executablePath: CHROME,
  headless: true,
  args: ["--no-sandbox"],
});

try {
  await mkdir(OUT, { recursive: true });

  const wrong = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
  await wrong.goto(`${BASE}/admin`, { waitUntil: "networkidle" });
  await wrong.locator("input[type=password]").fill("wrong‑key•");
  await wrong.getByRole("button", { name: /Unlock dashboard/i }).click();
  await wrong.getByText(/Admin key rejected/i).waitFor({ timeout: 20000 });
  await shot(wrong, "forbidden");
  await wrong.close();

  const page = await browser.newPage({ viewport: { width: 1440, height: 1100 } });
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(`${BASE}/admin`, { waitUntil: "networkidle" });
  await page.locator("input[type=password]").fill(KEY);
  await page.getByRole("button", { name: /Unlock dashboard/i }).click();
  await page.getByRole("heading", { name: /^Keres Admin$/ }).waitFor({ timeout: 30000 });
  await page.getByText(/Recent organizations/i).waitFor({ timeout: 30000 });
  await shot(page, "overview");

  await page.setViewportSize({ width: 390, height: 900 });
  await page.waitForTimeout(500);
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth,
  );
  if (overflow > 1) throw new Error(`Horizontal overflow on mobile: ${overflow}px`);
  await shot(page, "mobile");
  await page.setViewportSize({ width: 1440, height: 1100 });

  await page.getByRole("button", { name: /^Organizations$/ }).click();
  await page.getByText(/Manual access/i).waitFor();
  await shot(page, "organizations");

  await page.getByRole("button", { name: /^Accounts$/ }).click();
  await shot(page, "accounts");

  await page.getByRole("button", { name: /^Installs$/ }).click();
  await shot(page, "installs");

  await page.getByRole("button", { name: /^Announcements$/ }).click();
  await shot(page, "announcements");

  await page.route("**/api/v1/admin/ai/providers/*/models", (route) =>
    route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify({
        models: [{ id: "mock-fast" }, { id: "mock-cheap" }],
        fetchedAtMs: Date.now(),
      }),
    }),
  );
  await page.route("**/api/v1/admin/ai/providers/order", (route) =>
    route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify({ ok: true }),
    }),
  );
  await page.getByRole("button", { name: /^AI$/ }).click();
  await page.getByText(/Managed AI providers/i).waitFor();
  await page
    .getByRole("button", { name: /^Models$/ })
    .first()
    .click();
  await page.locator('option[value="mock-fast"]').waitFor({ state: "attached", timeout: 20000 });
  await shot(page, "ai");

  await page.getByRole("button", { name: /^Vault$/ }).click();
  await page.getByText(/Add or rotate secret/i).waitFor();
  const keyOptions = await page.locator("select").last().locator("option").count();
  if (keyOptions < 2) throw new Error("Vault key selector is empty");
  await shot(page, "vault");

  await page.getByRole("button", { name: /^Audit$/ }).click();
  await page.getByText(/Admin changes/i).waitFor();
  await shot(page, "audit");

  await page.getByRole("button", { name: /^Billing$/ }).click();
  await page
    .getByText(/Billing mode|Billing/i)
    .first()
    .waitFor();
  await shot(page, "billing");

  if (errors.length > 0) throw new Error(`Page errors: ${errors.join("; ")}`);
  console.log("operator e2e passed");
} finally {
  await browser.close();
}
