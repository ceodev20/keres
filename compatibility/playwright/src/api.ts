import { connect, type ConnectOptions } from "./connect.js";

/**
 * The Keres entry point, shaped like Playwright's browser-type namespaces so
 * existing scripts change only their import and connection line.
 *
 * ```ts
 * import { keres } from "@keres/playwright";
 *
 * const browser = await keres.connect({ profile: "sales-profile" });
 * const page = await browser.newPage();
 * await page.goto("https://example.com");
 * await page.getByRole("button", { name: "Sign in" }).click();
 * await browser.close(); // disconnects; the profile stays alive in Keres
 * ```
 */
export const keres = {
  connect,
};

export type { ConnectOptions };
