/**
 * Playwright E2E: the real capture v3 overlay.
 *
 * Extracts the JS injected by `human/capture.rs`, runs it on a real page, and
 * proves the pill's + Step opens the in-page composer (not an app modal) and
 * that Pick queues the exact picked snapshot for Generate.
 *
 * Usage: node scripts/e2e-capture-pill.mjs
 */
import { createServer } from "node:http";
import { mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const CHROME =
  process.env.KERES_E2E_CHROME || "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";

function captureScript() {
  const source = readFileSync(join(root, "src-tauri", "src", "human", "capture.rs"), "utf8");
  const fn = source.indexOf("pub fn capture_script()");
  if (fn < 0) throw new Error("capture script function not found");
  const raw = source.indexOf('r##"', fn);
  if (raw < 0) throw new Error("capture script raw string not found");
  const body = raw + 'r##"'.length;
  const end = source.indexOf('"##', body);
  if (end < 0) throw new Error("capture script end not found");
  return source.slice(body, end);
}

const FIXTURE = `<!doctype html><html><body>
  <main><table class="boards"><tbody><tr><th><h3>Welcome to the Nigerian Forum</h3></th></tr></tbody></table></main>
</body></html>`;

async function main() {
  const server = createServer((_request, response) => {
    response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    response.end(FIXTURE);
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const url = `http://127.0.0.1:${server.address().port}/`;
  const { chromium } = await import("playwright-core");
  const browser = await chromium.launch({ executablePath: CHROME, headless: true });
  const page = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  const errors = [];
  page.on("pageerror", (error) => errors.push(String(error)));
  try {
    await page.goto(url, { waitUntil: "domcontentloaded" });
    await page.evaluate(captureScript());
    await page.locator("#keres-pill-add").waitFor({ state: "visible", timeout: 10_000 });

    const pill = await page.evaluate(
      "document.querySelector('#__keres_recorder_host').shadowRoot.textContent || ''",
    );
    if (!pill.includes("Capturing")) throw new Error(`pill not active: ${pill}`);

    await page.locator("#keres-pill-watch").waitFor({ state: "visible", timeout: 10_000 });
    await page.locator("#keres-pill-watch").click();
    const watchQueued = await page.evaluate(() =>
      JSON.stringify(
        (window.__keresRecorderCommands || []).filter((command) => command.type === "watch_area"),
      ),
    );
    if (watchQueued === "[]") throw new Error("Watch did not queue watch_area");
    await page.screenshot({ path: "artifacts/e2e/capture-pill-watch.png" });

    await page.locator("#keres-pill-add").click();
    await page.locator("#keres-composer").waitFor({ state: "visible", timeout: 10_000 });

    await page.locator("#keres-composer select").selectOption("element");
    await page.locator("#keres-composer button", { hasText: "Pick element" }).waitFor({
      state: "visible",
      timeout: 5_000,
    });
    await page.locator("#keres-composer button", { hasText: "Pick element" }).click();
    const pickQueued = await page.evaluate(() =>
      JSON.stringify(
        (window.__keresRecorderCommands || []).filter((command) => command.type === "pick_element"),
      ),
    );
    if (pickQueued === "[]") throw new Error("Pick element did not queue pick_element");

    const target = {
      selector: "main > table.boards > tbody > tr > th > h3",
      tag: "h3",
      text: "Welcome to the Nigerian Forum",
      role: null,
      name: null,
      href: null,
      html: "<h3>Welcome to the Nigerian Forum</h3>",
      pageUrl: url,
      attrs: {},
    };
    await page.evaluate(
      (value) =>
        window.__keresComposerUpdate({
          requestId: "pick_test",
          status: "picked",
          target: value,
          selector: value.selector,
          message: "Element picked.",
        }),
      target,
    );
    const shown = await page.evaluate(() =>
      document
        .querySelector("#__keres_recorder_host")
        .shadowRoot.querySelector("#keres-composer")
        .textContent.includes("Welcome to the Nigerian Forum"),
    );
    if (!shown) throw new Error("picked text was not shown in the in-page composer");

    await page
      .locator("#keres-composer textarea")
      .fill(
        "Using ONLY the picked element, return its exact visible text. Do not read the whole page and do not summarize.",
      );
    await page.locator("#keres-composer button", { hasText: "Generate" }).click();
    const compose = await page.evaluate(() =>
      JSON.stringify(
        (window.__keresRecorderCommands || []).filter((command) => command.type === "compose_step"),
      ),
    );
    const parsed = JSON.parse(compose);
    if (!parsed.length) throw new Error("Generate did not queue compose_step");
    if (parsed[0].targetSnapshot?.text !== "Welcome to the Nigerian Forum") {
      throw new Error(`compose_step lost the target snapshot: ${compose}`);
    }

    if (!(await page.locator("#keres-composer button", { hasText: "Working..." }).isDisabled())) {
      throw new Error("Generate was re-enabled while the request was still running");
    }
    await page.evaluate(() => {
      window.__keresComposerUpdate({
        requestId: "compose_test",
        status: "ready",
        canAdd: true,
        canUndo: true,
        kind: "smart",
        message: "Proved deterministic step. Saved as {{email}}.",
        previewText: "Proved deterministic step. Saved as {{email}}.",
        chat: [
          { role: "user", text: "get the email" },
          { role: "assistant", text: "Proved deterministic step. Saved as {{email}}." },
        ],
      });
    });
    await page.locator("#keres-composer button", { hasText: "Undo" }).waitFor({
      state: "visible",
      timeout: 5_000,
    });
    await page.locator("#keres-composer button", { hasText: "Undo" }).click();
    const undoQueued = await page.evaluate(() =>
      JSON.stringify(
        (window.__keresRecorderCommands || []).filter(
          (command) => command.type === "undo_compose_step",
        ),
      ),
    );
    if (!JSON.parse(undoQueued).length) throw new Error("Undo did not queue undo_compose_step");

    const capturedDuringUi = await page.evaluate(() => (window.__keresHumanEvents || []).length);
    if (capturedDuringUi !== 0) {
      throw new Error(`pill/composer interactions leaked ${capturedDuringUi} capture event(s)`);
    }
    await page.locator("h3", { hasText: "Welcome to the Nigerian Forum" }).click();
    const capturedAfterPageClick = await page.evaluate(
      () => (window.__keresHumanEvents || []).length,
    );
    if (capturedAfterPageClick !== 1) {
      throw new Error(
        `real page click should capture exactly one event, got ${capturedAfterPageClick}`,
      );
    }

    mkdirSync(join(root, "artifacts", "e2e"), { recursive: true });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "in-page-composer-pick.png"),
      fullPage: true,
    });
    if (errors.length) throw new Error(`page errors: ${errors.join("; ")}`);
    console.log("E2E capture-pill: PASS");
  } finally {
    await browser.close();
    server.close();
  }
}

await main();
