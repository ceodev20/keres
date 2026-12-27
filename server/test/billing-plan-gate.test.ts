import { afterEach, describe, expect, it, vi } from "vitest";

import { BillingError, BillingService } from "../src/billing/service.js";
import type { CreditService } from "../src/billing/credits.js";
import { CLOUD_TASK_SCHEMA_VERSION } from "../src/cloud/service.js";
import type { Env } from "../src/types.js";

const ENV: Env = {
  SUPABASE_URL: "https://supabase.test",
  SUPABASE_SERVICE_ROLE_KEY: "service-role",
  FREEMIUS_PRODUCT_ID: "43355",
  FREEMIUS_PLAN_PLUS_ID: "100",
  FREEMIUS_PLAN_PRO_ID: "101",
  FREEMIUS_PACK_10K_ID: "201",
  FREEMIUS_ADDON_ALWAYS_ON_ID: "301",
  FREEMIUS_SECRET_KEY: "secret",
  FREEMIUS_PUBLIC_KEY: "public-key",
};

function gateway(planSku: string) {
  return vi.fn(async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url.includes("/keres_memberships")) {
      return new Response(JSON.stringify([{ org_id: "org_1" }]), { status: 200 });
    }
    if (url.includes("/keres_org_billing")) {
      return new Response(JSON.stringify([{ plan_sku: planSku }]), { status: 200 });
    }
    return new Response(JSON.stringify([]), { status: 200 });
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("billing plan gating", () => {
  it("returns alwaysOnIncluded in the public catalog", () => {
    const service = new BillingService(ENV, {} as CreditService);
    const catalog = service.catalog();
    expect(catalog.products.find((product) => product.sku === "plan_pro")?.alwaysOnIncluded).toBe(
      1,
    );
    expect(catalog.products.find((product) => product.sku === "plan_plus")?.alwaysOnIncluded).toBe(
      0,
    );
  });

  it("rejects credit top-up and Always-On checkout on a Free organization", async () => {
    for (const sku of ["pack_10k", "addon_always_on"] as const) {
      vi.stubGlobal("fetch", gateway("plan_free"));
      const service = new BillingService(ENV, {} as CreditService);
      const error = await service
        .checkout("acct_1", "org_1", sku, 1, null, "https://app.keresruntime.com")
        .catch((cause) => cause);
      expect(error).toBeInstanceOf(BillingError);
      expect(error).toMatchObject({ code: "BILLING_PLAN_REQUIRED", status: 402 });
    }
  });
});

describe("cloud schema contract", () => {
  it("expects the desktop task schema version", async () => {
    const { readFileSync } = await import("node:fs");
    const model = readFileSync("../src-tauri/src/tasks/model.rs", "utf8");
    const match = /pub const TASK_SCHEMA_VERSION: u32 = (\d+);/.exec(model);
    expect(match).not.toBeNull();
    expect(CLOUD_TASK_SCHEMA_VERSION).toBe(Number(match![1]));
  });
});
