/**
 * Playwright E2E for the real desktop Cloud flow.
 *
 * Requires the app to be running with WebView2 remote debugging enabled:
 *   keres.exe --edge-webview-switches=--remote-debugging-port=9223
 *
 * The test uses the already signed-in account (halabione1 test account) and
 * captures screenshots while enabling Cloud and opening the real noVNC browser.
 */
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const CDP = process.env.KERES_E2E_CDP || "http://127.0.0.1:9223";
const OUT = process.env.KERES_E2E_OUT || "artifacts/e2e";
const { chromium } = await import("playwright-core");

mkdirSync(OUT, { recursive: true });

function fail(message) {
  throw new Error(message);
}

async function shot(page, name, fullPage = true) {
  const path = join(OUT, name);
  await page.screenshot({ path, fullPage });
  return path;
}

async function main() {
  let browser;
  try {
    browser = await chromium.connectOverCDP(CDP);
    const context = browser.contexts()[0];
    const page = context?.pages()[0];
    if (!page) fail("No WebView2 page found over CDP.");

    const pageErrors = [];
    const consoleErrors = [];
    const sockets = [];
    let rfbFrames = 0;
    page.on("pageerror", (error) => pageErrors.push(String(error)));
    page.on("console", (message) => {
      if (message.type() === "error") consoleErrors.push(message.text());
    });
    page.on("websocket", (socket) => {
      if (!socket.url().includes("/vnc/websockify")) return;
      sockets.push(socket.url());
      socket.on("framereceived", () => {
        rfbFrames += 1;
      });
    });

    const invoke = (command, args) =>
      page.evaluate(
        ([cmd, payload]) => window.__TAURI_INTERNALS__.invoke(cmd, payload),
        [command, args],
      );
    const goCloud = async () => {
      await page.locator('a[href="/cloud"]').first().click();
      await page.getByRole("heading", { name: "Cloud", exact: true }).waitFor({ timeout: 60000 });
      await page.waitForTimeout(1500);
    };

    await page.reload({ waitUntil: "domcontentloaded" });
    await page.waitForTimeout(4000);
    await goCloud();

    // Use the selected profile's startup URL so the screenshot proves the
    // remote browser loaded a real page. Restore the profile at the end.
    let targetProfile = null;
    let originalStartup = null;
    const profiles = await invoke("profile_list", {});
    if (profiles.length) {
      targetProfile = profiles[0];
      originalStartup = targetProfile.startupUrl ?? null;
      if (targetProfile.startupUrl !== "https://example.com") {
        await invoke("profile_update", {
          profileId: targetProfile.id,
          request: { startupUrl: "https://example.com" },
        });
        await page.reload({ waitUntil: "domcontentloaded" });
        await page.waitForTimeout(4000);
        await goCloud();
      }
    }
    await shot(page, "cloud-01-before-enable.png");

    const remove = page.locator("button", { hasText: "Remove setup" }).first();
    if (await remove.count()) {
      await remove.click();
      const dialog = page.getByRole("dialog");
      await dialog
        .getByRole("button", { name: "Remove setup", exact: true })
        .click();
      await page
        .getByRole("button", { name: /Enable Cloud/ })
        .waitFor({ state: "visible", timeout: 60000 });
    }

    const enable = page.locator("button", { hasText: "Enable Cloud" }).first();
    if (!(await enable.count())) fail("Enable Cloud was not available.");
    if (await enable.isDisabled()) fail("Enable Cloud is disabled.");
    await enable.click();

    const open = page.locator("button", { hasText: "Open cloud browser" }).first();
    await open.waitFor({ state: "visible", timeout: 120000 });
    for (let attempt = 0; attempt < 120 && (await open.isDisabled()); attempt += 1) {
      await page.waitForTimeout(1000);
    }
    if (await open.isDisabled()) fail("Cloud setup stayed busy after enabling.");
    // Enable starts an encrypted profile sync in the background. Wait for it
    // so the fresh run downloads the profile (and its startup URL), not an
    // older bundle from the previous session.
    for (let attempt = 0; attempt < 180; attempt += 1) {
      const body = await page.locator("body").innerText();
      if (/profiles? synced\./.test(body)) break;
      await page.waitForTimeout(1000);
    }
    await page.waitForTimeout(1500);
    await shot(page, "cloud-02-enabled.png");

    await open.click();
    await page.waitForTimeout(600);
    await shot(page, "cloud-03-profile-picker.png");
    const options = await page.locator("select option").allTextContents();
    if (!options.length) fail("The profile picker has no profiles.");
    if (targetProfile) await page.locator("select").selectOption(targetProfile.id);

    await page.locator("button", { hasText: "Open browser" }).first().click();
    await page
      .getByText("Cloud browser", { exact: true })
      .waitFor({ state: "visible", timeout: 120000 });

    let connected = false;
    for (let attempt = 0; attempt < 240; attempt += 1) {
      const body = await page.locator("body").innerText();
      if (body.includes("Connected")) {
        connected = true;
        break;
      }
      if (/disconnected|currently unreachable|could not negotiate/i.test(body)) {
        // CloudRemoteLogin retries cold-boot disconnects automatically.
        await page.waitForTimeout(1000);
        continue;
      }
      await page.waitForTimeout(1000);
    }
    if (!connected) {
      await shot(page, "cloud-04-connect-failed.png");
      fail("The cloud browser did not reach Connected.");
    }

    await page.waitForTimeout(2500);
    await shot(page, "cloud-04-browser-connected.png");
    if (!(await page.getByTestId("cloud-vnc-stage").isVisible())) {
      fail("The noVNC stage is not visible.");
    }
    if (!sockets.length) fail("No /vnc/websockify WebSocket was opened.");
    if (rfbFrames === 0) fail("Connected but no RFB frames were received.");

    // Drive the remote Chromium through noVNC so the screenshot proves the
    // browser is interactive, not merely that a blank about:blank page loaded.
    const stage = page.getByTestId("cloud-vnc-stage");
    const box = await stage.boundingBox();
    if (box) {
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
      await page.keyboard.press("Control+L");
      await page.keyboard.type("https://example.com", { delay: 30 });
      await page.keyboard.press("Enter");
      await page.waitForTimeout(7000);
      await shot(page, "cloud-04b-browser-example.png");
    }

    await page.getByRole("button", { name: "Close cloud browser" }).click();
    await page.getByText("Cloud browser", { exact: true }).waitFor({
      state: "hidden",
      timeout: 60000,
    });
    await page.waitForTimeout(4000);
    await shot(page, "cloud-05-after-close.png");

    if (targetProfile) {
      await invoke("profile_update", {
        profileId: targetProfile.id,
        request: originalStartup
          ? { startupUrl: originalStartup }
          : { clearStartupUrl: true },
      });
    }

    const report = {
      account: "halabione1@gmail.com",
      workspace: "Default workspace",
      profiles: options,
      targetProfile: targetProfile?.id ?? "",
      originalStartup,
      connected,
      websocket: sockets[sockets.length - 1] ?? "",
      rfbFrames,
      pageErrors,
      consoleErrors,
      screenshots: [
        "cloud-01-before-enable.png",
        "cloud-02-enabled.png",
        "cloud-03-profile-picker.png",
        "cloud-04-browser-connected.png",
        "cloud-04b-browser-example.png",
        "cloud-05-after-close.png",
      ],
    };
    writeFileSync(join(OUT, "cloud-result.json"), JSON.stringify(report, null, 2));
    if (pageErrors.length) fail(`Page errors: ${pageErrors.join(" | ")}`);
    console.log("E2E cloud-browser: PASS");
  } finally {
    await browser?.close();
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
