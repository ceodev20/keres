/**
 * Playwright UI end-to-end: "Describe it" authoring.
 *
 * Boots the real React app with the Tauri bridge stubbed by the guide harness,
 * drives the Describe → run → review → save flow, and writes a screenshot.
 * Runs against system Chrome (the same browser the guide harness uses).
 *
 * Usage: node scripts/e2e-describe-task.mjs
 * Env: KERES_E2E_CHROME (override), KERES_E2E_HEADLESS=0 (visible).
 */
import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const PORT = 1422;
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
      const response = await fetch(`http://127.0.0.1:${PORT}/@vite/client`);
      if (response.ok) return;
    } catch {
      /* not up yet */
    }
    if (Date.now() > deadline) throw new Error("vite dev server did not start");
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
}

async function main() {
  const vite = startVite();
  vite.stderr?.on("data", (chunk) => process.stderr.write(`[vite] ${chunk}`));
  try {
    await waitForServer();
    const browser = await chromium.launch({ executablePath: CHROME, headless: HEADLESS });
    const page = await browser.newPage({ viewport: { width: 1360, height: 900 } });
    const unhandled = new Set();
    page.on("console", (message) => {
      const text = message.text();
      if (text.startsWith("__GUIDE_UNHANDLED__:")) {
        const command = text.slice("__GUIDE_UNHANDLED__:".length);
        unhandled.add(command);
        console.log("E2E unhandled:", command);
      }
    });
    await page.addInitScript({ content: initScriptSource("describe") });
    await page.goto(`http://127.0.0.1:${PORT}/create`, {
      waitUntil: "domcontentloaded",
      timeout: 120_000,
    });

    await page.getByTestId("task-studio-ask").waitFor({ state: "visible", timeout: 90_000 });
    await page
      .getByTestId("task-studio-prompt")
      .fill("Download the latest invoice and summarise it");
    await page.getByTestId("task-studio-ask").click();
    const prompt = page.getByTestId("describe-prompt");
    await prompt.waitFor({ state: "visible" });
    try {
      await page.waitForFunction(
        () => (document.querySelector("[data-testid=describe-profile]")?.options.length ?? 0) > 1,
        { timeout: 15000 },
      );
    } catch {
      console.log("PROFILE OPTIONS HTML", await page.getByTestId("describe-profile").innerHTML());
      console.log("BODY", (await page.locator("body").innerText()).slice(0, 800));
      throw new Error("profiles never loaded");
    }
    await page.getByTestId("describe-template-watch-price").click();
    const templateValue = await prompt.inputValue();
    if (!templateValue.includes("product URL")) {
      throw new Error("template did not fill the prompt");
    }
    await prompt.fill("Download the latest invoice and summarise it");
    await page.getByTestId("describe-start").click();

    // One 1200ms poll plus fixture reads; be generous on a cold vite.
    const save = page.getByTestId("describe-save");
    await save.waitFor({ state: "visible", timeout: 20_000 });
    await page.getByText(/3 captured steps/i).waitFor({ state: "visible" });
    await save.click();
    await page.waitForURL(/\/agents$/, { timeout: 15_000 });
    await save.waitFor({ state: "hidden", timeout: 10_000 });

    mkdirSync(join(root, "artifacts", "e2e"), { recursive: true });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "describe-task.png"),
      fullPage: true,
    });

    await browser.close();
    if (unhandled.size > 0) {
      console.error("Unhandled Tauri commands in the E2E fixture:");
      for (const command of [...unhandled].sort()) console.error(`  ${command}`);
      process.exitCode = 1;
    } else {
      console.log("E2E describe-task: PASS");
    }
  } finally {
    vite.kill();
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
