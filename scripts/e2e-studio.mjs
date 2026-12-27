/**
 * Playwright UI E2E: Task Studio end-to-end.
 *
 * Covers the start screen, profile selection, Ask Keres, capture mode,
 * Smart/AI/App steps, make-free, Try it, scheduling, Create task, and
 * workflow history against the real React components with the Tauri bridge
 * stubbed by the guide harness.
 *
 * Usage: node scripts/e2e-studio.mjs
 */
import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const PORT = 1424;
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
  let browser;
  try {
    await waitForServer();
    browser = await chromium.launch({ executablePath: CHROME, headless: HEADLESS });
    const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
    const unhandled = new Set();
    const pageErrors = [];
    page.on("console", (message) => {
      const text = message.text();
      if (text.startsWith("__GUIDE_UNHANDLED__:")) {
        unhandled.add(text.slice("__GUIDE_UNHANDLED__:".length));
      }
    });
    page.on("pageerror", (error) => pageErrors.push(String(error)));
    page.on("console", (message) => {
      if (message.type() === "error") console.log("browser error:", message.text());
    });
    await page.addInitScript({ content: initScriptSource("studio") });

    await page.goto(`http://127.0.0.1:${PORT}/create`, {
      waitUntil: "domcontentloaded",
      timeout: 120_000,
    });
    await page.getByTestId("task-studio").waitFor({ state: "visible", timeout: 90_000 });
    mkdirSync(join(root, "artifacts", "e2e"), { recursive: true });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "task-studio-start.png"),
      fullPage: true,
    });

    // Start screen has no profile dropdown; capture setup owns it.
    await page.getByTestId("task-studio-capture").waitFor({ state: "visible" });
    if ((await page.getByTestId("task-studio-profile").count()) !== 0) {
      throw new Error("profile selector should not be on the start screen");
    }

    // Ask Keres mode.
    await page
      .getByTestId("task-studio-prompt")
      .fill("Download the latest invoice and summarise it");
    await page.getByTestId("task-studio-ask").click();
    await page.getByTestId("describe-prompt").waitFor({ state: "visible" });
    await page.getByTestId("describe-template-watch-price").click();
    await page.getByTestId("describe-start").click();
    await page.getByTestId("describe-save").waitFor({ state: "visible", timeout: 20_000 });
    await page.getByTestId("describe-save").click();
    await page.waitForURL(/\/agents$/, { timeout: 15_000 });

    // Seeded draft: timeline, AI, Smart, App, make-free, Try it, schedule, create.
    await page.goto(`http://127.0.0.1:${PORT}/create`, { waitUntil: "domcontentloaded" });
    await page.getByTestId("task-studio-draft").waitFor({ state: "visible", timeout: 30_000 });
    await page
      .getByTestId("flow-tasks")
      .count()
      .catch(() => 0);

    await page.getByTestId("task-studio-add-step").click();
    await page.getByTestId("step-composer").waitFor({ state: "visible" });
    if ((await page.getByTestId("step-router-app-slug").count()) !== 0) {
      throw new Error("manual app editor must not be on the default composer");
    }
    await page.getByTestId("step-composer-prompt").fill("Clean the rows");
    await page.getByTestId("step-composer-scope-page").click();
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "step-composer.png"),
      fullPage: true,
    });
    await page.getByTestId("step-composer-generate").click();
    await page.getByTestId("step-composer-preview").waitFor({ state: "visible", timeout: 15_000 });
    await page.getByTestId("step-composer-add").click();
    await page.getByText("Clean the rows").first().waitFor({ state: "visible", timeout: 15_000 });

    await page.getByTestId("task-studio-try-draft").click();
    await page.getByText(/Ran \d+\/\d+ steps/i).waitFor({ state: "visible", timeout: 15_000 });
    const replaySteps = await page.evaluate(() => window.__KERES_E2E.replaySteps);
    if (
      !Array.isArray(replaySteps) ||
      replaySteps.length === 0 ||
      replaySteps.some((step, index) => step.seq !== index + 1)
    ) {
      throw new Error(`Try it sent non-contiguous steps: ${JSON.stringify(replaySteps)}`);
    }

    const scheduleSwitch = page.locator('button[role="switch"]').first();
    await scheduleSwitch.click();
    await page.getByTestId("task-studio-when").waitFor({ state: "visible" });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "task-studio-draft.png"),
      fullPage: true,
    });
    await page.getByTestId("task-studio-create-draft").click();
    await page
      .getByText(/Task .* created/i)
      .first()
      .waitFor({ state: "visible", timeout: 15_000 });
    const savedWorkflow = await page.evaluate(() => window.__KERES_E2E.savedWorkflow);
    const taskCreate = await page.evaluate(() => window.__KERES_E2E.taskCreate);
    if (
      !savedWorkflow ||
      !Array.isArray(savedWorkflow.steps) ||
      savedWorkflow.steps.some((step, index) => step.seq !== index + 1)
    ) {
      throw new Error(`Create task saved invalid workflow steps: ${JSON.stringify(savedWorkflow)}`);
    }
    if (!taskCreate || !taskCreate.request || taskCreate.request.workflowId !== "wf_e2e") {
      throw new Error(`Create task did not send the workflow id: ${JSON.stringify(taskCreate)}`);
    }
    await page.goto(`http://127.0.0.1:${PORT}/agents`, { waitUntil: "domcontentloaded" });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "tasks-page.png"),
      fullPage: true,
    });
    await page.getByRole("tab", { name: /^Schedules/ }).click();
    await page.getByTestId("schedules-tab").waitFor({ state: "visible" });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "tasks-page-schedules.png"),
      fullPage: true,
    });
    await page.getByRole("tab", { name: /^Captured/ }).click();
    await page.getByTestId("flow-tasks").waitFor({ state: "visible", timeout: 15_000 });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "tasks-page-captured.png"),
      fullPage: true,
    });
    await page.getByRole("tab", { name: /^Tasks/ }).click();

    // Capture mode: start URL, link click, tab open/close, pill Done.
    await page.evaluate(() => {
      window.sessionStorage.setItem("__keres_e2e_skip_draft", "1");
      window.localStorage.removeItem("keres-human-recorder-draft");
    });
    await page.goto(`http://127.0.0.1:${PORT}/create`, { waitUntil: "domcontentloaded" });
    await page.getByTestId("task-studio-capture").click();
    await page.getByTestId("capture-setup").waitFor({ state: "visible" });
    await page.getByTestId("capture-setup-name").fill("Verify Nairaland email");
    await page.getByTestId("capture-setup-url").fill("example.com/login");
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "capture-setup.png"),
      fullPage: true,
    });
    await page.getByTestId("capture-setup-profile").selectOption("profile_work");
    await page.getByTestId("capture-setup-start").click();
    await page.getByTestId("task-studio-capture-mode").waitFor({ state: "visible" });
    await page.getByText(/Capture is live in Work/i).waitFor({ state: "visible" });
    if (
      (await page.getByTestId("task-studio-capture-pause").count()) > 0 ||
      (await page.getByTestId("task-studio-capture-finish").count()) > 0
    ) {
      throw new Error("capture status must not duplicate pill controls");
    }
    await page
      .getByText(/Open https:\/\/example.com\/login/)
      .first()
      .waitFor({ timeout: 15_000 });
    if (
      (await page.getByTestId("task-studio-draft-name").inputValue()) !== "Verify Nairaland email"
    ) {
      throw new Error("capture task name was not applied");
    }
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "task-studio-capture-live.png"),
      fullPage: true,
    });

    await page.evaluate(() =>
      window.__KERES_E2E.queueEvent({
        kind: "click",
        selector: "a.login",
        tag: "a",
        role: "link",
        name: "Sign in",
        text: "Sign in",
        pageUrl: "https://example.com/login",
        href: "https://example.com/login",
        target: null,
        modifiers: null,
        ts: Date.now(),
      }),
    );
    await page
      .getByText(/Click link/)
      .first()
      .waitFor({ timeout: 15_000 });

    await page.evaluate(() =>
      window.__KERES_E2E.addTab({
        pageId: "page_tab2",
        url: "https://example.com/settings",
        title: "Settings",
        state: "ACTIVE",
      }),
    );
    await page
      .getByText(/Open tab/)
      .first()
      .waitFor({ timeout: 15_000 });
    await page.evaluate(() => window.__KERES_E2E.closeTab("page_tab2"));
    await page.waitForFunction(
      () => {
        const raw = window.localStorage.getItem("keres-human-recorder-draft");
        if (!raw) return false;
        const kinds = (JSON.parse(raw).steps || []).map((step) => step.kind);
        return kinds.includes("tabOpen") && kinds.includes("tabClose");
      },
      null,
      { timeout: 15_000 },
    );
    const actionGroup = page.locator('[data-testid^="timeline-group-"]').first();
    if ((await actionGroup.count()) > 0) {
      await actionGroup.click();
      if (
        !(await page
          .getByText(/Close tab/)
          .first()
          .isVisible()
          .catch(() => false))
      ) {
        await actionGroup.click();
      }
    }
    await page
      .getByText(/Close tab/)
      .first()
      .waitFor({ timeout: 15_000 });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "task-studio-tabs.png"),
      fullPage: true,
    });

    await page.evaluate(() =>
      window.__KERES_E2E.queueCommand({ id: "finish_e2e", type: "finish", ts: Date.now() }),
    );
    await page
      .getByTestId("task-studio-capture-mode")
      .waitFor({ state: "hidden", timeout: 15_000 });
    await page.getByTestId("task-studio-draft").waitFor({ state: "visible" });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "task-studio-finished.png"),
      fullPage: true,
    });

    // Workflow history (recording row).
    await page.goto(`http://127.0.0.1:${PORT}/profiles/profile_work`, {
      waitUntil: "domcontentloaded",
    });
    await page.getByText("Human recordings", { exact: true }).click();
    try {
      await page
        .getByTestId("human-history-hrec_guide_demo")
        .waitFor({ state: "visible", timeout: 10_000 });
    } catch (error) {
      console.log("BODY:", (await page.locator("body").innerText()).slice(0, 1600));
      console.log("UNHANDLED:", [...unhandled]);
      throw error;
    }
    await page.getByTestId("human-history-hrec_guide_demo").click();
    await page.getByTestId("workflow-history").waitFor({ state: "visible" });
    await page.getByTestId("workflow-revision-1").waitFor({ state: "visible" });
    await page.getByTestId("workflow-history-restore").click();
    await page.getByText(/Restored revision 1/i).waitFor({ state: "visible", timeout: 10_000 });

    mkdirSync(join(root, "artifacts", "e2e"), { recursive: true });
    await page.screenshot({
      path: join(root, "artifacts", "e2e", "task-studio.png"),
      fullPage: true,
    });

    if (pageErrors.length > 0) {
      console.error("Page errors:", pageErrors.slice(0, 10));
      process.exitCode = 1;
    }
    if (unhandled.size > 0) {
      console.error("Unhandled Tauri commands in the E2E fixture:");
      for (const command of [...unhandled].sort()) console.error(`  ${command}`);
      process.exitCode = 1;
    }
    if (process.exitCode !== 1) console.log("E2E task-studio: PASS");
  } finally {
    await browser?.close();
    vite.kill();
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
