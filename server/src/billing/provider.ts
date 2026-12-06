// Billing provider boundary. Providers are checkout + webhook adapters only.
// Keres owns plans, workspace caps, credits, and ledger state.

import type { Env } from "../types.js";
import type { BillingSku } from "./catalog.js";
import { md5 } from "./md5.js";

export interface CheckoutInput {
  sku: BillingSku;
  quantity: number;
  accountId: string;
  orgId: string;
  email: string | null;
  successUrl: string;
  cancelUrl: string;
}

export interface BillingEvent {
  eventId: string;
  type:
    | "subscription.activated"
    | "subscription.renewed"
    | "subscription.cancelled"
    | "subscription.payment_failed"
    | "credits.purchased"
    | "payment.refunded";
  sku: BillingSku;
  quantity: number;
  accountId?: string;
  email?: string;
  providerRef: string;
  periodEndMs?: number;
}

export interface BillingProvider {
  readonly id: string;
  checkout(env: Env, input: CheckoutInput): Promise<{ url: string }>;
  verify(rawBody: string, headers: Headers, secret: string): Promise<boolean>;
  parse(env: Env, rawBody: string): BillingEvent[];
}

export function billingMode(env: Env): "sandbox" | "live" {
  return env.FREEMIUS_SANDBOX === "false" ? "live" : "sandbox";
}

export function billingConfigStatus(env: Env): {
  mode: "sandbox" | "live";
  productConfigured: boolean;
  plansConfigured: boolean;
  secretConfigured: boolean;
  publicKeyConfigured: boolean;
  missing: string[];
} {
  const missing: string[] = [];
  if (!env.FREEMIUS_PRODUCT_ID) missing.push("FREEMIUS_PRODUCT_ID");
  if (!env.FREEMIUS_PLAN_PRO_ID) missing.push("FREEMIUS_PLAN_PRO_ID");
  if (!env.FREEMIUS_PLAN_AGENCY_ID) missing.push("FREEMIUS_PLAN_AGENCY_ID");
  if (!env.FREEMIUS_PACK_10K_ID) missing.push("FREEMIUS_PACK_10K_ID");
  if (!env.FREEMIUS_PACK_60K_ID) missing.push("FREEMIUS_PACK_60K_ID");
  if (!env.FREEMIUS_PACK_150K_ID) missing.push("FREEMIUS_PACK_150K_ID");
  if (!env.FREEMIUS_SECRET_KEY) missing.push("FREEMIUS_SECRET_KEY");
  if (!env.FREEMIUS_PUBLIC_KEY) missing.push("FREEMIUS_PUBLIC_KEY");
  return {
    mode: billingMode(env),
    productConfigured: Boolean(env.FREEMIUS_PRODUCT_ID),
    plansConfigured: Boolean(
      env.FREEMIUS_PLAN_PRO_ID &&
        env.FREEMIUS_PLAN_AGENCY_ID &&
        env.FREEMIUS_PACK_10K_ID &&
        env.FREEMIUS_PACK_60K_ID &&
        env.FREEMIUS_PACK_150K_ID,
    ),
    secretConfigured: Boolean(env.FREEMIUS_SECRET_KEY),
    publicKeyConfigured: Boolean(env.FREEMIUS_PUBLIC_KEY),
    missing,
  };
}

export function freemiusProductId(env: Env): string {
  return env.FREEMIUS_PRODUCT_ID ?? "";
}

export function freemiusPlanId(env: Env, sku: BillingSku): string {
  switch (sku) {
    case "plan_pro":
      return env.FREEMIUS_PLAN_PRO_ID ?? "";
    case "plan_agency":
      return env.FREEMIUS_PLAN_AGENCY_ID ?? "";
    case "pack_10k":
      return env.FREEMIUS_PACK_10K_ID ?? "";
    case "pack_60k":
      return env.FREEMIUS_PACK_60K_ID ?? "";
    case "pack_150k":
      return env.FREEMIUS_PACK_150K_ID ?? "";
    default:
      return "";
  }
}

function skuForPlan(env: Env, planId: string): BillingSku | null {
  const mappings: Array<[BillingSku, string]> = [
    ["plan_pro", env.FREEMIUS_PLAN_PRO_ID ?? ""],
    ["plan_agency", env.FREEMIUS_PLAN_AGENCY_ID ?? ""],
    ["pack_10k", env.FREEMIUS_PACK_10K_ID ?? ""],
    ["pack_60k", env.FREEMIUS_PACK_60K_ID ?? ""],
    ["pack_150k", env.FREEMIUS_PACK_150K_ID ?? ""],
  ];
  return mappings.find(([, id]) => id && id === planId)?.[0] ?? null;
}

async function hmacHex(secret: string, body: string): Promise<string> {
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(body));
  return Array.from(new Uint8Array(mac), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export const freemiusProvider: BillingProvider = {
  id: "freemius",

  async checkout(env, input) {
    const product = freemiusProductId(env);
    const plan = freemiusPlanId(env, input.sku);
    if (!product || !plan) {
      throw new Error("BILLING_NOT_CONFIGURED");
    }
    const cycle = input.sku.startsWith("pack_") ? "lifetime" : "monthly";
    const params = new URLSearchParams({ billing_cycle: cycle });
    if (input.quantity > 1) params.set("licenses", String(Math.min(10, input.quantity)));
    if (billingMode(env) === "sandbox") {
      if (!env.FREEMIUS_SECRET_KEY || !env.FREEMIUS_PUBLIC_KEY) {
        throw new Error("BILLING_SANDBOX_NOT_CONFIGURED");
      }
      const ctx = Math.floor(Date.now() / 1000).toString();
      const token = md5(
        `${ctx}${product}${env.FREEMIUS_SECRET_KEY}${env.FREEMIUS_PUBLIC_KEY}checkout`,
      );
      params.set("sandbox", token);
      params.set("s_ctx_ts", ctx);
    }
    return {
      url: `https://checkout.freemius.com/product/${encodeURIComponent(product)}/plan/${encodeURIComponent(plan)}/?${params.toString()}`,
    };
  },

  async verify(rawBody, headers, secret) {
    const signature = headers.get("x-signature") ?? "";
    if (!secret || !signature) return false;
    const digest = await hmacHex(secret, rawBody);
    if (digest.length !== signature.length) return false;
    let diff = 0;
    for (let index = 0; index < digest.length; index += 1) {
      diff |= digest.charCodeAt(index) ^ signature.charCodeAt(index);
    }
    return diff === 0;
  },

  parse(env, rawBody) {
    const payload = JSON.parse(rawBody) as {
      type?: string;
      objects?: {
        user?: { email?: string };
        payment?: { id?: string | number; plan_id?: string | number; quantity?: number; type?: string };
        subscription?: { id?: string | number; plan_id?: string | number; next_payment?: string; renewal_date?: string };
        license?: { id?: string | number; plan_id?: string | number; quota?: number; expiration?: string };
      };
      metadata?: { account_id?: string };
    };
    const type = payload.type ?? "";
    const planId = String(
      payload.objects?.subscription?.plan_id ??
        payload.objects?.license?.plan_id ??
        payload.objects?.payment?.plan_id ??
        "",
    );
    const sku = skuForPlan(env, planId);
    if (!sku) return [];
    const quantity = Math.max(
      1,
      Number(payload.objects?.license?.quota ?? payload.objects?.payment?.quantity) || 1,
    );
    const providerRef = String(
      payload.objects?.payment?.id ?? payload.objects?.subscription?.id ?? payload.objects?.license?.id ?? "",
    );
    const periodEndMs = Date.parse(
      payload.objects?.subscription?.next_payment ??
        payload.objects?.subscription?.renewal_date ??
        payload.objects?.license?.expiration ??
        "",
    );
    const refund =
      payload.objects?.payment?.type === "refund" ||
      payload.objects?.payment?.type === "chargeback" ||
      type.includes("refund");
    const base = {
      eventId: `${type}:${providerRef}:${Date.now()}`,
      sku,
      quantity,
      accountId: payload.metadata?.account_id,
      email: payload.objects?.user?.email,
      providerRef,
      periodEndMs: Number.isFinite(periodEndMs) ? periodEndMs : undefined,
    };
    if (refund) return [{ ...base, type: "payment.refunded" }];
    if (sku.startsWith("pack_")) {
      return type === "payment.created" ? [{ ...base, type: "credits.purchased" }] : [];
    }
    if (type === "subscription.created" || type === "license.activated") {
      return [{ ...base, type: "subscription.activated" }];
    }
    if (type === "subscription.updated" || type === "payment.created") {
      return [{ ...base, type: "subscription.renewed" }];
    }
    if (type === "subscription.cancelled" || type === "license.cancelled") {
      return [{ ...base, type: "subscription.cancelled" }];
    }
    return [];
  },
};
