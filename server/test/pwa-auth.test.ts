import { describe, expect, it } from "vitest";
import {
  derivePasskey,
  hashSessionToken,
  passkeySalt,
  randomToken,
  safeEqual,
  validPasskey,
  cookieName,
} from "../src/pwa/auth.js";
import { parseAlertPolicy, terminalAlertKind } from "../src/pwa/alerts.js";
import { alertWorkspaceScope } from "../src/pwa/store.js";

describe("Keres Remote passkey primitives", () => {
  it("accepts only meaningful passphrases", () => {
    expect(validPasskey("short")).toBe(false);
    expect(validPasskey("correct horse battery")).toBe(true);
    expect(validPasskey("x".repeat(129))).toBe(false);
  });

  it("derives a stable verifier from the same salt", async () => {
    const salt = passkeySalt();
    const first = await derivePasskey("correct horse battery", salt, 10_000);
    const second = await derivePasskey("correct horse battery", salt, 10_000);
    const wrong = await derivePasskey("something else", salt, 10_000);
    expect(safeEqual(first, second)).toBe(true);
    expect(safeEqual(first, wrong)).toBe(false);
  });

  it("hashes opaque tokens and uses secure cookie names in production", async () => {
    const token = randomToken(32);
    const first = await hashSessionToken({}, token);
    const second = await hashSessionToken({}, token);
    expect(first).toBe(second);
    expect(first).not.toBe(token);
    expect(cookieName({ PWA_ORIGIN: "https://app.keresruntime.com" })).toBe("__Host-keres_pwa");
    expect(cookieName({ PWA_ORIGIN: "http://localhost:4310" })).toBe("keres_pwa");
  });
});

describe("run-scoped alert policy", () => {
  it("defaults to quiet success and native alerts", () => {
    const policy = parseAlertPolicy(undefined);
    expect(policy.destinations).toEqual(["keres_remote"]);
    expect(policy.events).toContain("failed");
    expect(policy.events).toContain("missed");
    expect(policy.events).not.toContain("completed");
    expect(policy.autoArchive).toBe("next_run");
  });

  it("filters unknown events and destinations", () => {
    const policy = parseAlertPolicy({
      events: ["failed", "nonsense"],
      destinations: ["keres_remote", "unknown"],
      autoArchive: "until_resolved",
    });
    expect(policy.events).toEqual(["failed"]);
    expect(policy.destinations).toEqual(["keres_remote"]);
    expect(policy.autoArchive).toBe("until_resolved");
  });
});

describe("terminal alert policy", () => {
  const policy = (events: string[]) => parseAlertPolicy({ events, autoArchive: "next_run" });

  it("prefers recovery when a previous run had open alerts", () => {
    expect(terminalAlertKind("completed", policy(["failed", "recovered"]), true)).toBe("recovered");
  });

  it("creates completion only when explicitly enabled", () => {
    expect(terminalAlertKind("completed", policy(["completed"]), false)).toBe("completed");
    expect(terminalAlertKind("completed", policy(["failed"]), false)).toBeNull();
  });

  it("keeps failure events independent of success", () => {
    expect(terminalAlertKind("failed", policy(["failed"]), true)).toBe("failed");
    expect(terminalAlertKind("missed", policy(["missed"]), false)).toBe("missed");
    expect(terminalAlertKind("failed", policy(["completed"]), false)).toBeNull();
  });
});

describe("PWA alert workspace scope", () => {
  it("matches legacy blank-workspace alerts with a quoted empty value", () => {
    expect(alertWorkspaceScope("ws_personal_1")).toBe(
      "&or=(workspace_id.eq.ws_personal_1,workspace_id.eq.%22%22)",
    );
    expect(alertWorkspaceScope("  ")).toBe("");
  });
});
