import { describe, expect, it } from "vitest";
import { CATALOG, productFor } from "../src/billing/catalog.js";
import { billingConfigStatus, freemiusProvider } from "../src/billing/provider.js";
import type { Env } from "../src/types.js";

const ENV: Env = {
  FREEMIUS_PRODUCT_ID: "43355",
  FREEMIUS_PLAN_PLUS_ID: "100",
  FREEMIUS_PLAN_PRO_ID: "101",
  FREEMIUS_PACK_10K_ID: "201",
  FREEMIUS_ADDON_ALWAYS_ON_ID: "301",
  FREEMIUS_SECRET_KEY: "secret",
  FREEMIUS_PUBLIC_KEY: "public-key",
};

async function sign(body: string, secret: string): Promise<string> {
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(body));
  return Array.from(new Uint8Array(mac), (b) => b.toString(16).padStart(2, "0")).join("");
}

describe("billing catalog", () => {
  it("has one clear plan and pack model", () => {
    expect(CATALOG.map((p) => p.sku)).toEqual([
      "plan_free",
      "plan_plus",
      "plan_pro",
      "pack_10k",
      "addon_always_on",
    ]);
    expect(productFor("plan_plus").credits).toBe(10000);
    expect(productFor("plan_pro").credits).toBe(50000);
    expect(productFor("pack_10k").credits).toBe(10000);
    expect(
      CATALOG.some((p) => p.sku === ("pack_60k" as never) || p.sku === ("pack_150k" as never)),
    ).toBe(false);
  });
});

describe("freemius adapter", () => {
  it("verifies the x-signature over the raw body", async () => {
    const body = '{"ok":true}';
    const sig = await sign(body, "secret");
    await expect(
      freemiusProvider.verify(body, new Headers({ "x-signature": sig }), "secret"),
    ).resolves.toBe(true);
    await expect(
      freemiusProvider.verify(body, new Headers({ "x-signature": sig }), "wrong"),
    ).resolves.toBe(false);
  });

  it("reports sandbox readiness and fails closed without keys", async () => {
    const status = billingConfigStatus(ENV);
    expect(status.mode).toBe("sandbox");
    expect(status.secretConfigured).toBe(true);
    expect(status.publicKeyConfigured).toBe(true);
    await expect(
      freemiusProvider.checkout(
        { ...ENV, FREEMIUS_PUBLIC_KEY: "" },
        {
          sku: "plan_pro",
          quantity: 1,
          accountId: "a",
          orgId: "o",
          email: null,
          successUrl: "https://app/success",
          cancelUrl: "https://app/cancel",
        },
      ),
    ).rejects.toThrow("BILLING_SANDBOX_NOT_CONFIGURED");
  });

  it("adds sandbox token and context for paid boxes", async () => {
    const result = await freemiusProvider.checkout(ENV, {
      sku: "plan_pro",
      quantity: 1,
      accountId: "a",
      orgId: "o",
      email: null,
      successUrl: "https://app/success",
      cancelUrl: "https://app/cancel",
    });
    const url = new URL(result.url);
    expect(url.searchParams.get("sandbox")).toHaveLength(32);
    expect(url.searchParams.get("s_ctx_ts")).toBeTruthy();
  });

  it("builds a hosted checkout URL from internal SKU mapping", async () => {
    const result = await freemiusProvider.checkout(ENV, {
      sku: "pack_10k",
      quantity: 2,
      accountId: "a",
      orgId: "o",
      email: null,
      successUrl: "https://app/success",
      cancelUrl: "https://app/cancel",
    });
    expect(result.url).toContain("product/43355/plan/201");
    expect(result.url).toContain("billing_cycle=lifetime");
    expect(result.url).toContain("licenses=2");
  });

  it("normalizes pack and subscription events", () => {
    const pack = freemiusProvider.parse(
      ENV,
      JSON.stringify({
        type: "payment.created",
        objects: {
          user: { email: "dev@example.com" },
          payment: { id: 9, plan_id: 201, quantity: 1 },
        },
      }),
    );
    expect(pack[0]).toMatchObject({ type: "credits.purchased", sku: "pack_10k", providerRef: "9" });

    const sub = freemiusProvider.parse(
      ENV,
      JSON.stringify({
        type: "subscription.created",
        objects: {
          user: { email: "dev@example.com" },
          subscription: { id: 7, plan_id: 101, next_payment: "2030-01-01" },
        },
      }),
    );
    expect(sub[0]).toMatchObject({
      type: "subscription.activated",
      sku: "plan_pro",
      providerRef: "7",
    });
  });
});
