import { describe, expect, it } from "vitest";

import { billingProductForVariant } from "../src/billing.js";
import { CLOUD_PACKS, limitsFor } from "../src/cloud/packs.js";

const env = {
  LEMON_SQUEEZY_BASE_VARIANT_ID: "base",
  LEMON_SQUEEZY_COMPUTE_VARIANT_ID: "compute",
  LEMON_SQUEEZY_STORAGE_VARIANT_ID: "storage",
};

describe("cloud packs", () => {
  it("maps the three Lemon variants to their products", () => {
    expect(billingProductForVariant(env, "base")).toBe("base");
    expect(billingProductForVariant(env, "compute")).toBe("compute");
    expect(billingProductForVariant(env, "storage")).toBe("storage");
    expect(billingProductForVariant(env, "unknown")).toBeNull();
  });

  it("keeps the compute budget balanced across machine sizes", () => {
    expect(CLOUD_PACKS.efficient.computeMinutes / 60).toBe(300);
    expect(CLOUD_PACKS.balanced.computeMinutes / 60).toBe(150);
    expect(CLOUD_PACKS.power.computeMinutes / 60).toBe(75);
    expect(CLOUD_PACKS.efficient.volumeGb).toBe(10);
    expect(CLOUD_PACKS.balanced.volumeGb).toBe(7);
    expect(CLOUD_PACKS.power.volumeGb).toBe(5);
  });

  it("adds compute and storage add-ons without changing the pack", () => {
    const limits = limitsFor("balanced", 2, 1);
    expect(limits.computeMinutes).toBe(150 * 60 + 2 * 100 * 60);
    expect(limits.volumeGb).toBe(17);
    expect(limits.cloudFilesBytes).toBe(17 * 1024 * 1024 * 1024);
  });

  it("adds a one-time block without changing the base period", () => {
    const limits = limitsFor("power", 0, 0, 100 * 60, true);
    expect(limits.computeMinutes).toBe(75 * 60 + 100 * 60);
    expect(limits.volumeGb).toBe(15);
  });
});
