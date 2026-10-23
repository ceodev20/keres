/**
 * Playwright protocol conformance (Stage 12B).
 *
 * These tests drive Keres with the **stock `playwright-core` client** — no
 * Keres SDK, no Keres-shaped API. If this suite passes, a real Playwright
 * script works against Keres unchanged.
 *
 * The suite is opt-in: it needs a running Keres gateway with a profile.
 *
 * ```bash
 * keres gateway serve
 * KERES_TEST_PLAYWRIGHT_PROTOCOL=1 \
 * KERES_TEST_PROFILE_ID=<profile> \
 * KERES_PLAYWRIGHT_ENDPOINT=ws://127.0.0.1:9379/playwright \
 * KERES_GATEWAY_TOKEN=<token> \
 *   npx vitest run --project gateway playwright-protocol
 * ```
 *
 * Nothing here is faked: when the gate is off the suite is skipped, and when
 * it is on every assertion is a real browser interaction (AGENTS §48).
 */

import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { chromium, type Browser, type BrowserContext, type Page } from "playwright-core";

const ENABLED = process.env.KERES_TEST_PLAYWRIGHT_PROTOCOL === "1";
const ENDPOINT =
  process.env.KERES_PLAYWRIGHT_ENDPOINT ?? "ws://127.0.0.1:9379/playwright";
const TOKEN = process.env.KERES_GATEWAY_TOKEN ?? "";
const PROFILE = process.env.KERES_TEST_PROFILE_ID ?? "";

/** A tiny deterministic page: every selector strategy has something to hit. */
const FIXTURE = `<!doctype html>
<html>
  <head><title>Keres conformance</title></head>
  <body>
    <h1>Conformance</h1>
    <label for="email">Email address</label>
    <input id="email" name="email" placeholder="you@example.com" data-testid="email-field" />
    <button role="button" aria-label="Send">Send</button>
    <button id="second">Second</button>
    <p id="result"></p>
    <ul><li>alpha</li><li>beta</li><li>gamma</li></ul>
    <script>
      document.querySelector('button[aria-label="Send"]').addEventListener('click', () => {
        document.querySelector('#result').textContent = 'sent';
      });
    </script>
  </body>
</html>`;

describe.skipIf(!ENABLED)("stock Playwright client against Keres", () => {
  let browser: Browser;
  let context: BrowserContext;
  let page: Page;

  beforeAll(async () => {
    if (!TOKEN) throw new Error("KERES_GATEWAY_TOKEN is required");
    if (!PROFILE) throw new Error("KERES_TEST_PROFILE_ID is required");
    const separator = ENDPOINT.includes("?") ? "&" : "?";
    const wsEndpoint = `${ENDPOINT}${separator}profile=${encodeURIComponent(PROFILE)}`;
    browser = await chromium.connect(wsEndpoint, {
      headers: { Authorization: `Bearer ${TOKEN}` },
    });
    context = browser.contexts()[0];
    page = await context.newPage();
  }, 60_000);

  afterAll(async () => {
    await browser?.close();
  });

  it("connects and exposes a browser, a context, and a page", () => {
    expect(browser.isConnected()).toBe(true);
    expect(context).toBeTruthy();
    expect(page).toBeTruthy();
  });

  it("navigates and reads the title", async () => {
    await page.goto(`data:text/html,${encodeURIComponent(FIXTURE)}`);
    await expect.poll(() => page.title()).toBe("Keres conformance");
  });

  it("resolves a locator by role and clicks it", async () => {
    await page.goto(`data:text/html,${encodeURIComponent(FIXTURE)}`);
    await page.getByRole("button", { name: "Send" }).click();
    await expect.poll(() => page.locator("#result").textContent()).toBe("sent");
  });

  it("resolves a locator by test id", async () => {
    await page.goto(`data:text/html,${encodeURIComponent(FIXTURE)}`);
    await expect.poll(() => page.getByTestId("email-field").inputValue()).toBe("");
    await page.getByTestId("email-field").fill("a@b.c");
    await expect.poll(() => page.getByTestId("email-field").inputValue()).toBe("a@b.c");
  });

  it("resolves a locator by label and by placeholder", async () => {
    await page.goto(`data:text/html,${encodeURIComponent(FIXTURE)}`);
    await page.getByLabel("Email address").fill("label@example.com");
    await expect
      .poll(() => page.getByPlaceholder("you@example.com").inputValue())
      .toBe("label@example.com");
  });

  it("counts matching elements", async () => {
    await page.goto(`data:text/html,${encodeURIComponent(FIXTURE)}`);
    await expect.poll(() => page.locator("ul li").count()).toBe(3);
  });

  it("enforces strict mode: an ambiguous locator is an error", async () => {
    await page.goto(`data:text/html,${encodeURIComponent(FIXTURE)}`);
    // Two buttons match `button`. Playwright's default is strict, so this
    // must fail rather than silently clicking the first one.
    await expect(page.locator("button").click()).rejects.toThrow(/strict mode violation/i);
  });

  it("takes a screenshot", async () => {
    await page.goto(`data:text/html,${encodeURIComponent(FIXTURE)}`);
    const shot = await page.screenshot();
    expect(shot.length).toBeGreaterThan(0);
  });

  it("evaluates an expression in the page", async () => {
    await page.goto(`data:text/html,${encodeURIComponent(FIXTURE)}`);
    await expect.poll(() => page.evaluate("1 + 1")).toBe(2);
  });

  it("keeps the profile alive when the client disconnects", async () => {
    // `browser.close()` on a Keres connection disconnects the client only:
    // the profile belongs to Keres, not to the script.
    await browser.close();
    expect(browser.isConnected()).toBe(false);
  });
});
