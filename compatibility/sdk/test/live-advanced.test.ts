/**
 * Live gate: drive the REAL Keres gateway, a REAL Chromium profile, and the
 * full Playwright surface — the way an advanced Playwright developer would.
 *
 * Opt-in only — never runs in the standard suite:
 *
 *   KERES_TEST_PLAYWRIGHT_LIVE=1 \
 *   KERES_TEST_PROFILE_ID=profile_1787204026369_0 \
 *   KERES_GATEWAY_ENDPOINT=ws://127.0.0.1:9379/gateway \
 *   KERES_GATEWAY_TOKEN=<token> \
 *     npx vitest run live-advanced
 *
 * The page under test is served by a LOCAL http server started by the test
 * itself. That is deliberate: a compatibility suite must not depend on a
 * third-party site being up, fast, or unchanged. A local fixture gives
 * every locator kind something real to match (roles, labels, placeholders,
 * test ids, iframes, forms, cookies) and makes the test deterministic.
 *
 * What it proves: a Playwright developer can point their existing code at
 * Keres and have it work — navigation, every locator strategy, the action
 * set, assertions, evaluation, frames, network observation, storage state,
 * screenshots, and history.
 */

import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";

import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { expect as keresExpect, keres } from "../src/index.js";

const ENABLED = process.env["KERES_TEST_PLAYWRIGHT_LIVE"] === "1";
const PROFILE_ID = process.env["KERES_TEST_PROFILE_ID"] ?? "";

const FIXTURE = `<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Keres Fixture</title></head>
<body>
  <h1>Product list</h1>
  <nav><a href="/">Home</a> <a href="/about">About</a></nav>
  <main>
    <article data-testid="item-1" class="card">
      <h2>Widget</h2>
      <p class="price">$42.00</p>
      <a class="detail" href="/items/widget">Details</a>
    </article>
    <article data-testid="item-2" class="card">
      <h2>Gadget</h2>
      <p class="price">$19.50</p>
      <a class="detail" href="/items/gadget">Details</a>
    </article>
    <form id="signup" action="/submitted" method="get">
      <label for="email">Email address</label>
      <input id="email" name="email" type="email" placeholder="you@example.com" required>
      <label for="plan">Plan</label>
      <select id="plan" name="plan">
        <option value="free">Free</option>
        <option value="pro">Pro</option>
      </select>
      <label for="terms">I accept the terms</label>
      <input id="terms" name="terms" type="checkbox">
      <button type="submit" name="action" value="signup">Sign up</button>
    </form>
    <iframe id="frame" src="/frame.html" title="Inner frame"></iframe>
  </main>
  <script>document.cookie = "fixture=ok; path=/";</script>
</body>
</html>`;

const FRAME_FIXTURE = `<!doctype html>
<html><body><p id="inside">Inside the frame</p><a id="frame-link" href="/from-frame">Frame link</a></body></html>`;

let server: Server;
let baseUrl: string;

beforeAll(async () => {
  server = createServer((request, response) => {
    if (request.url === "/frame.html") {
      response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
      response.end(FRAME_FIXTURE);
      return;
    }
    if (request.url === "/slow") {
      setTimeout(() => {
        response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
        response.end("<html><body><p id='late'>Arrived</p></body></html>");
      }, 800);
      return;
    }
    response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    response.end(FIXTURE);
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const address = server.address() as AddressInfo;
  baseUrl = `http://127.0.0.1:${address.port}`;
});

afterAll(async () => {
  await new Promise<void>((resolve) => server.close(() => resolve()));
});

describe.skipIf(!ENABLED)("live: advanced Playwright code over the real gateway", () => {
  it(
    "drives a real browser through the whole Playwright surface",
    { timeout: 180_000 },
    async () => {
      expect(PROFILE_ID, "KERES_TEST_PROFILE_ID must name a real profile").not.toBe("");

      const browser = await keres.connect({ profile: PROFILE_ID });
      try {
        console.log(`LIVE_ADVANCED session=${browser.sessionId} engine=${browser.engine}`);

        // --- capabilities -------------------------------------------------------
        const capabilities = await browser.capabilities();
        expect(capabilities.length).toBeGreaterThan(0);

        // --- navigation ---------------------------------------------------------
        const page = await browser.newPage();
        const landed = await page.goto(baseUrl, { waitUntil: "domcontentloaded" });
        // `status` is the OPERATION status (COMPLETED), not the HTTP code —
        // the Keres automation API reports the action, not the wire.
        expect(landed.status).toBe("COMPLETED");
        expect(landed.url).toContain("127.0.0.1");
        expect(page.url()).toContain("127.0.0.1");
        expect(await page.title()).toBe("Keres Fixture");

        // --- locator strategies -------------------------------------------------
        // role
        const heading = page.getByRole("heading", { name: "Product list" });
        expect(await heading.isVisible()).toBe(true);
        // text
        expect(await page.getByText("Widget").isVisible()).toBe(true);
        // test id
        expect(await page.getByTestId("item-2").isVisible()).toBe(true);
        // label
        const email = page.getByLabel("Email address");
        expect(await email.isVisible()).toBe(true);
        // placeholder
        const byPlaceholder = page.getByPlaceholder("you@example.com");
        expect(await byPlaceholder.isVisible()).toBe(true);
        // css
        const price = page.locator(".price");
        expect((await price.textContent())?.trim()).toBe("$42.00");

        // --- the action set -----------------------------------------------------
        await email.fill("dev@keres.test");
        // Playwright's `getAttribute("value")` is null after a fill (fill sets
        // the property, not the attribute) — Keres matches that. The live
        // value is read as a PROPERTY, which is Playwright's `inputValue()`.
        expect(await email.getAttribute("value")).toBeNull();
        expect(await email.getProperty("value")).toBe("dev@keres.test");
        await page.locator("#plan").selectOption("pro");
        expect(await page.locator("#plan").getProperty("value")).toBe("pro");
        const terms = page.locator("#terms");
        await terms.check();
        expect(await terms.isChecked()).toBe(true);
        await terms.uncheck();
        expect(await terms.isChecked()).toBe(false);
        await page.getByRole("button", { name: "Sign up" }).click();
        // Playwright's idiom: a RegExp. Keres matches it as a substring.
        await page.waitForURL(/submitted/, { timeoutMs: 15_000 });
        expect(page.url()).toContain("email=dev%40keres.test");

        // --- assertions ---------------------------------------------------------
        await page.goto(baseUrl, { waitUntil: "domcontentloaded" });
        await keresExpect(page.getByTestId("item-1")).toBeVisible();
        await keresExpect(page.getByRole("heading", { name: "Widget" })).toContainText("Widget");
        await keresExpect(page.getByText("Gadget")).toBeVisible();

        // --- evaluation and waits ----------------------------------------------
        const title = (await page.evaluate("document.title")) as string;
        expect(title).toBe("Keres Fixture");
        await page.waitForSelector({ type: "css", selector: ".card" }, { timeoutMs: 10_000 });
        await page.waitForLoadState("load");

        // --- frames -------------------------------------------------------------
        const frame = page.frameLocator("#frame");
        expect(await frame.locator("#inside").textContent()).toContain("Inside the frame");
        expect((await page.frames()).length).toBeGreaterThan(0);

        // --- cookies and storage state -----------------------------------------
        const cookies = await page.cookies();
        expect(cookies.some((cookie) => cookie.name === "fixture")).toBe(true);
        const state = await page.storageState();
        expect(Array.isArray(state.cookies)).toBe(true);

        // --- network observation ------------------------------------------------
        const requests = await page.listNetworkRequests();
        expect(requests.length).toBeGreaterThan(0);

        // --- screenshots --------------------------------------------------------
        const shot = await page.screenshot({ format: "png" });
        expect(shot.length).toBeGreaterThan(100);

        // --- history ------------------------------------------------------------
        await page.goto(`${baseUrl}/slow`, { waitUntil: "domcontentloaded" });
        await page.waitForSelector({ type: "css", selector: "#late" }, { timeoutMs: 15_000 });
        await page.back();
        expect(page.url()).not.toContain("/slow");

        // --- snapshot -----------------------------------------------------------
        const snapshot = await page.snapshot({ maxElements: 400 });
        expect(snapshot.elements.length).toBeGreaterThan(0);

        console.log(
          `LIVE_ADVANCED_OK capabilities=${capabilities.length} requests=${requests.length} shot=${shot.length}B`,
        );
      } finally {
        await browser.close(); // disconnects; the Keres session/profile stay alive
      }
    },
  );
});
