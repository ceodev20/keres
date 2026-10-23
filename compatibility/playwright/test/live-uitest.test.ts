/**
 * Live gate: http://uitestingplayground.com driven by the Keres-native
 * Playwright client (the way a real Playwright script would).
 *
 * Opt-in:
 *
 *   KERES_TEST_PLAYWRIGHT_UITEST=1 \
 *   KERES_TEST_PROFILE_ID=<profile> \
 *   KERES_GATEWAY_ENDPOINT=ws://127.0.0.1:9379/gateway \
 *   KERES_GATEWAY_TOKEN=<token> \
 *     npx vitest run live-uitest
 *
 * Same flow as test_live_uitest.py — one script, two languages.
 */

import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { keres } from "../src/index.js";

const ENABLED = process.env["KERES_TEST_PLAYWRIGHT_UITEST"] === "1";
const PROFILE_ID = process.env["KERES_TEST_PROFILE_ID"] ?? "";
const BASE = "https://uitestingplayground.com";

describe.skipIf(!ENABLED)("live: uitestingplayground.com over the real gateway", () => {
  let browser: Awaited<ReturnType<typeof keres.connect>> | undefined;

  beforeAll(() => {
    expect(
      PROFILE_ID,
      "KERES_TEST_PROFILE_ID must name a real profile",
    ).not.toBe("");
  });

  afterAll(async () => {
    await browser?.close(); // disconnects; the Keres session/profile stay alive
  });

  it(
    "drives the playground examples end to end",
    { timeout: 240_000 },
    async () => {
      browser = await keres.connect({ profile: PROFILE_ID });
      const page = await browser.newPage();

      // --- home ---------------------------------------------------------------
      await page.goto(`${BASE}/`, { waitUntil: "domcontentloaded" });
      await page.waitForLoadState("load");
      expect(await page.title()).toBe("UITestingPlayground");
      expect(page.url()).toContain(BASE);

      // --- 1. Dynamic ID: locator by text, landing click verified -------------
      await page.goto(`${BASE}/dynamic-id`, { waitUntil: "domcontentloaded" });
      await page.waitForLoadState("load");
      await page.evaluate(
        "document.addEventListener('click', () => { window.__keresClicked = true; })",
      );
      await page.getByText("Button with Dynamic ID").click();
      expect(await page.evaluate("window.__keresClicked === true")).toBe(true);

      // --- 2. Text Input: fill + assert the button took the typed label -------
      await page.goto(`${BASE}/textinput`, { waitUntil: "domcontentloaded" });
      await page.waitForLoadState("load");
      const typed = "Hello Keres (TypeScript)";
      await page.getByLabel("Enter new button name").fill(typed);
      await page.getByRole("button", { name: "Updating My Button" }).click();
      await page.waitForURL(/textinput/, { timeoutMs: 15_000 });
      expect(await page.getByText(typed).count()).toBeGreaterThan(0);

      // --- 3. Visibility: hide, then the "gone" button must not be visible ----
      await page.goto(`${BASE}/visibility`, { waitUntil: "domcontentloaded" });
      await page.waitForLoadState("load");
      const gone = page.getByText("gone");
      expect(await gone.isVisible()).toBe(true);
      await page.getByRole("button", { name: "Hide" }).click();
      expect(await gone.isVisible()).toBe(false);

      // --- 4. Select: pick the second option, assert the value then label -----
      await page.goto(`${BASE}/select`, { waitUntil: "domcontentloaded" });
      await page.waitForLoadState("load");
      await page.waitForSelector({ type: "css", selector: "#select" }, { timeoutMs: 15_000 });
      const chosen = (await page.evaluate(
        "document.querySelectorAll('#select option')[1]?.value",
      )) as string;
      expect(chosen).toBeTruthy();
      await page.locator("#select").selectOption(chosen);
      expect(await page.locator("#select").getProperty("value")).toBe(chosen);

      // --- 5. Progress bar: stop near 75 with Playwright's auto-wait ----------
      await page.goto(`${BASE}/progressbar`, { waitUntil: "domcontentloaded" });
      await page.waitForLoadState("load");
      await page.locator("#startButton").click();
      // This click must WAIT: stopButton stays disabled until the bar hits 75.
      await page.locator("#stopButton").click();
      const percent = Number(await page.evaluate("document.querySelector('#progressBar').ariaValueNow"));
      expect(percent).toBeGreaterThanOrEqual(68);
      expect(percent).toBeLessThanOrEqual(82);

      // --- 6. Dynamic Table: find the row via its WHAT badge text -------------
      await page.goto(`${BASE}/dynamic-table`, { waitUntil: "domcontentloaded" });
      await page.waitForLoadState("load");
      const badge = page.getByText("Chrome DevTools");
      expect(await badge.count()).toBeGreaterThan(0);
      const rows = (await page.evaluate(
        "Array.from(document.querySelectorAll('.example-table tr')).map(tr => tr.textContent)",
      )) as string[];
      const target = rows.filter((row) => row.includes("Chrome DevTools"));
      expect(target.length).toBe(1);
      // The row's numeric value is the current DevTools version — it changes
      // over time. What must hold: a badge row exists and has a NUMBER.
      expect(target[0]).toMatch(/\d+/);

      // --- artifact: a screenshot through the whole stack ---------------------
      const shot = await page.screenshot({ format: "png" });
      expect(shot.length).toBeGreaterThan(100);

      console.log(
        `UITEST_JS_OK shot=${shot.length}B url=${page.url()}`,
      );
    },
  );
});
