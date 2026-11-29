import { beforeEach, describe, expect, it } from "vitest";

import { openUpgradeForEntitlement } from "./entitlement";
import { resetUpgradeStore, useUpgradeStore } from "../stores/upgradeStore";

describe("openUpgradeForEntitlement", () => {
  beforeEach(() => {
    resetUpgradeStore();
  });

  it("opens the upgrade moment for plan refusals and swallows the raw error", () => {
    const handled = openUpgradeForEntitlement(
      { code: "ENTITLEMENT_REQUIRED", message: "Cross-device sync needs Keres Pro" },
      "Cross-device sync",
    );
    expect(handled).toBe(true);
    expect(useUpgradeStore.getState().feature).toBe("Cross-device sync");
  });

  it("leaves every other error for the caller to render", () => {
    const handled = openUpgradeForEntitlement(
      { code: "PROVIDER_NETWORK_ERROR", message: "no route to host" },
      "Cross-device sync",
    );
    expect(handled).toBe(false);
    expect(useUpgradeStore.getState().feature).toBeNull();
  });

  it("treats non-backend failures as unhandled", () => {
    expect(openUpgradeForEntitlement(new Error("boom"), "App integrations")).toBe(false);
    expect(useUpgradeStore.getState().feature).toBeNull();
  });
});
