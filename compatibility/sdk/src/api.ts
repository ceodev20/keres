import { connect, type ConnectOptions } from "./connect.js";
import { keresRequest, type SdkOptions } from "./management.js";

/**
 * The Keres entry point, shaped like Playwright's browser-type namespaces so
 * existing scripts change only their import and connection line.
 *
 * ```ts
 * import { keres } from "@keres/sdk";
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
  profiles: {
    list: (options?: SdkOptions) => keresRequest("profiles.list", {}, options),
    get: (profileId: string, options?: SdkOptions) =>
      keresRequest("profile.get", { profileId }, options),
    create: (request: Record<string, unknown>, options?: SdkOptions) =>
      keresRequest("profile.create", request, options),
    update: (profileId: string, request: Record<string, unknown>, options?: SdkOptions) =>
      keresRequest("profile.update", { profileId, ...request }, options),
    delete: (profileId: string, force = false, options?: SdkOptions) =>
      keresRequest("profile.delete", { profileId, force }, options),
    launch: (profileId: string, options?: SdkOptions) =>
      keresRequest("profile.launch", { profileId }, options),
    stop: (profileId: string, options?: SdkOptions) =>
      keresRequest("profile.stop", { profileId }, options),
  },
  sessions: {
    list: (options?: SdkOptions) => keresRequest("sessions.list", {}, options),
    close: (sessionId: string, options?: SdkOptions) =>
      keresRequest("session.close", { sessionId }, options),
  },
  workflows: {
    list: (options?: SdkOptions) => keresRequest("workflows.list", {}, options),
    get: (recordingId: string, options?: SdkOptions) =>
      keresRequest("workflow.get", { recordingId }, options),
    replay: (request: Record<string, unknown>, options?: SdkOptions) =>
      keresRequest("workflow.replay", request, options),
  },
  info: (options?: SdkOptions) => keresRequest("connection.info", {}, options),
};

export type { ConnectOptions, SdkOptions };
