/**
 * Live gate: drive the real Keres gateway against a real Chromium profile.
 *
 * Opt-in only — never runs in the standard suite:
 *
 *   KERES_TEST_PLAYWRIGHT_GOOGLE=1 \
 *   KERES_TEST_PROFILE_ID=profile_1787204026369_0 \
 *   KERES_GATEWAY_ENDPOINT=ws://127.0.0.1:9379/gateway \
 *   KERES_GATEWAY_TOKEN=<token> \
 *     npx vitest run live-google
 *
 * Visits Google, searches "todays trending", prints result titles.
 * Uses Safe+Standard operations plus one evaluate (allowed by
 * `fully_automate`). Mirrors tests/test_live_google.py in the Python package.
 */

import { describe, expect, it } from "vitest";
import { keres } from "../src/index.js";

const ENABLED = process.env["KERES_TEST_PLAYWRIGHT_GOOGLE"] === "1";
const PROFILE_ID = process.env["KERES_TEST_PROFILE_ID"] ?? "profile_1787204026369_0";
// Search target is parameterizable so Gecko-family profiles can be gated
// against a captcha-free engine while Google remains the default.
const SEARCH_URL =
  process.env["KERES_TEST_SEARCH_URL"] ?? "https://www.google.com/search?q=todays+trending&hl=en";
const TITLES_SELECTOR = process.env["KERES_TEST_TITLES_SELECTOR"] ?? "h3";

/** Collects non-empty h3 texts from a snapshot tree, deduped, in order. */
export function collectH3Titles(elements: Array<Record<string, unknown>>): string[] {
  const titles: string[] = [];
  const visit = (nodes: Array<Record<string, unknown>>): void => {
    for (const node of nodes) {
      if (node["tag"] === "h3" && typeof node["text"] === "string" && node["text"].trim()) {
        const text = node["text"].trim();
        if (titles[titles.length - 1] !== text) titles.push(text);
      }
      if (Array.isArray(node["children"])) {
        visit(node["children"] as Array<Record<string, unknown>>);
      }
    }
  };
  visit(elements);
  return titles;
}

describe.skipIf(!ENABLED)("live: google search over the real gateway", () => {
  it("searches todays trending and prints result titles", { timeout: 120_000 }, async () => {
    const browser = await keres.connect({ profile: PROFILE_ID });
    try {
      console.log(`LIVE_SESSION engine=${browser.engine} attached=${browser.attached}`);
      const page = await browser.newPage();
      // Direct search URL: Google's JS sometimes ignores a synthetic Enter
      // after programmatic fill, so we submit deterministically instead of
      // driving the homepage form.
      await page.goto(SEARCH_URL, {
        waitUntil: "domContentLoaded",
        timeoutMs: 30_000,
      });

      // Consent interstitial (region/profile dependent): accept once, retry.
      const consentSnap = await page.snapshot({ maxElements: 80 });
      if (consentSnap.url.includes("consent.google.com")) {
        console.log("LIVE_CONSENT accepted");
        await page.locator('button[type="submit"]').click();
        await page.waitForLoadState("load");
        await page.goto(SEARCH_URL, { waitUntil: "domContentLoaded" });
      }

      await page.waitForSelector(
        { type: "css", selector: TITLES_SELECTOR },
        { state: "visible", timeoutMs: 20_000 },
      );

      // Preferred extraction: evaluate (Advanced tier; allowed by
      // `fully_automate`). Fallback: oversized snapshot walk (Safe).
      let titles: string[];
      try {
        const raw = (await page.evaluate(
          `JSON.stringify(Array.from(document.querySelectorAll('${TITLES_SELECTOR}'))` +
            `.map(e => e.textContent.trim()).filter(Boolean).slice(0, 12))`,
          10_000,
        )) as string;
        titles = JSON.parse(raw) as string[];
      } catch {
        const snap = await page.snapshot({ maxElements: 3000 });
        titles = collectH3Titles(snap.elements as Array<Record<string, unknown>>);
      }

      console.log("LIVE_TITLES_BEGIN");
      for (const title of titles.slice(0, 10)) console.log(`TITLE: ${title}`);
      console.log("LIVE_TITLES_END");

      expect(titles.length).toBeGreaterThanOrEqual(3);
    } finally {
      await browser.close(); // disconnects; the Keres session/profile stay alive
    }
  });
});
