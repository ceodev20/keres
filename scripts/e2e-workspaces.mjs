/** Playwright UI E2E: Settings ? Workspaces + billing catalog/pack buttons. */
import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const PORT = 1425;
const CHROME =
  process.env.KERES_E2E_CHROME || "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";
const HEADLESS = process.env.KERES_E2E_HEADLESS !== "0";
const { initScriptSource } = await import("./guide-shots/harness.mjs");
const { chromium } = await import("playwright-core");

function startVite() {
  return spawn(
    process.execPath,
    [
      "node_modules/vite/bin/vite.js",
      "--port",
      String(PORT),
      "--strictPort",
      "--host",
      "127.0.0.1",
    ],
    { cwd: root, stdio: ["ignore", "pipe", "pipe"] },
  );
}

async function waitForServer() {
  const deadline = Date.now() + 90_000;
  for (;;) {
    try {
      const r = await fetch(`http://127.0.0.1:${PORT}/@vite/client`);
      if (r.ok) return;
    } catch {}
    if (Date.now() > deadline) throw new Error("vite did not start");
    await new Promise((r) => setTimeout(r, 500));
  }
}

async function main() {
  const vite = startVite();
  let browser;
  try {
    await waitForServer();
    browser = await chromium.launch({ executablePath: CHROME, headless: HEADLESS });
    const page = await browser.newPage({ viewport: { width: 1280, height: 1100 } });
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    await page.addInitScript({ content: initScriptSource("default") });
    await page.goto(`http://127.0.0.1:${PORT}/settings`, {
      waitUntil: "domcontentloaded",
      timeout: 120_000,
    });
    await page.getByText("Acme Agency").waitFor({ state: "visible", timeout: 60_000 });
    await page.getByText("Client A").first().waitFor({ state: "visible", timeout: 30_000 });
    await page
      .getByRole("button", { name: /Choose Agency/ })
      .waitFor({ state: "visible", timeout: 30_000 });
    await page
      .getByRole("button", { name: /60,000 credits/ })
      .waitFor({ state: "visible", timeout: 30_000 });
    mkdirSync("artifacts/e2e", { recursive: true });
    await page.screenshot({ path: "artifacts/e2e/settings-workspaces.png", fullPage: true });

    await page.getByRole("button", { name: /Choose Agency/ }).click();
    await page.getByRole("button", { name: /60,000 credits/ }).click();
    await page.waitForTimeout(500);
    if (errors.length) throw new Error(`page errors: ${errors.join(" | ")}`);
    console.log("E2E workspaces-billing: PASS");
  } finally {
    await browser?.close();
    vite.kill();
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
