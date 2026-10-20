// Lemon Squeezy billing boundary.
// One Pro subscription variant (ID from env, created in the LS dashboard —
// products can't be created via API). The Worker creates test/live checkouts
// with the account id attached, and the webhook flips entitlements after
// verifying the HMAC signature. Prices live in Lemon Squeezy, never here.

import type { Env } from "./types.js";
import { fetchEntitlement } from "./supabase.js";
import { entitlementForPlan } from "./entitlements.js";

const LS_API = "https://api.lemonsqueezy.com/v1";

export function billingConfigured(env: Env): boolean {
  return Boolean(
    env.LEMON_SQUEEZY_API_KEY && env.LEMON_SQUEEZY_STORE_ID && env.LEMON_SQUEEZY_VARIANT_ID,
  );
}

function lsHeaders(env: Env): Record<string, string> {
  return {
    Authorization: `Bearer ${env.LEMON_SQUEEZY_API_KEY ?? ""}`,
    Accept: "application/vnd.api+json",
    "Content-Type": "application/vnd.api+json",
  };
}

/** Creates a checkout for the Pro subscription. Returns the hosted URL.
 * `purchaser` binds the buying device/install so the webhook can activate
 * exactly that machine when payment clears (paid restore) — a buyer never
 * lands on the owner-approval dead end. */
export async function createProCheckout(
  env: Env,
  accountId: string,
  email: string | null,
  origin: string,
  purchaser?: { deviceId?: string; installId?: string },
): Promise<
  { ok: true; url: string } | { ok: false; code: string; message: string; status: number }
> {
  if (!billingConfigured(env)) {
    return {
      ok: false,
      code: "BILLING_NOT_CONFIGURED",
      message: "Upgrades are not available in this build yet.",
      status: 503,
    };
  }
  const testMode = (env.LEMON_SQUEEZY_TEST_MODE ?? "true") !== "false";
  let res: Response;
  try {
    res = await fetch(`${LS_API}/checkouts`, {
      method: "POST",
      headers: lsHeaders(env),
      body: JSON.stringify({
        data: {
          type: "checkouts",
          attributes: {
            test_mode: testMode,
            product_options: {
              enabled_variants: [Number(env.LEMON_SQUEEZY_VARIANT_ID)],
              redirect_url: `${origin}/billing/success`,
              receipt_thank_you_note: "Welcome to Keres Pro — return to the app and press Refresh.",
            },
            checkout_data: {
              ...(email ? { email } : {}),
              custom: {
                account_id: accountId,
                ...(purchaser?.deviceId ? { purchasing_device_id: purchaser.deviceId } : {}),
                ...(purchaser?.installId ? { purchasing_install_id: purchaser.installId } : {}),
              },
            },
          },
          relationships: {
            store: { data: { type: "stores", id: String(env.LEMON_SQUEEZY_STORE_ID) } },
            variant: { data: { type: "variants", id: String(env.LEMON_SQUEEZY_VARIANT_ID) } },
          },
        },
      }),
    });
  } catch {
    return {
      ok: false,
      code: "BILLING_UNREACHABLE",
      message: "Could not reach the payment service. Try again.",
      status: 502,
    };
  }
  if (!res.ok) {
    return {
      ok: false,
      code: "BILLING_FAILED",
      message: "Could not start checkout. Try again.",
      status: 502,
    };
  }
  const body = (await res.json()) as { data?: { attributes?: { url?: string } } };
  const url = body.data?.attributes?.url;
  if (!url) {
    return {
      ok: false,
      code: "BILLING_FAILED",
      message: "Could not start checkout. Try again.",
      status: 502,
    };
  }
  return { ok: true, url };
}

/** Verifies the X-Signature header (HMAC-SHA256 hex of the raw body). */
export async function verifyWebhookSignature(
  secret: string,
  rawBody: string,
  signature: string | null,
): Promise<boolean> {
  if (!secret || !signature) return false;
  try {
    const key = await crypto.subtle.importKey(
      "raw",
      new TextEncoder().encode(secret),
      { name: "HMAC", hash: "SHA-256" },
      false,
      ["sign"],
    );
    const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(rawBody));
    const digest = Array.from(new Uint8Array(mac), (b) => b.toString(16).padStart(2, "0")).join("");
    if (digest.length !== signature.length) return false;
    let diff = 0;
    for (let i = 0; i < digest.length; i++) diff |= digest.charCodeAt(i) ^ signature.charCodeAt(i);
    return diff === 0;
  } catch {
    return false;
  }
}

interface BillingWrite {
  plan: "free" | "pro";
  status: string;
  providerRef: string;
}

function eventToWrite(
  eventName: string,
  data: {
    attributes?: { status?: string; order_id?: number; identifier?: string };
    id?: string;
  },
): BillingWrite | null {
  const attrs = data.attributes ?? {};
  switch (eventName) {
    case "subscription_created":
    case "subscription_updated":
    case "subscription_resumed":
      // Active-ish states grant Pro; everything else (cancelled, expired,
      // paused, past_due beyond grace) falls back to Free honestly.
      if (attrs.status === "active" || attrs.status === "on_trial" || attrs.status === "past_due") {
        return { plan: "pro", status: attrs.status, providerRef: `ls:sub:${data.id ?? ""}` };
      }
      return {
        plan: "free",
        status: attrs.status ?? "inactive",
        providerRef: `ls:sub:${data.id ?? ""}`,
      };
    case "subscription_cancelled":
      return { plan: "free", status: "cancelled", providerRef: `ls:sub:${data.id ?? ""}` };
    case "order_created":
      // One-time Pro purchase (no subscription attached at this point).
      return { plan: "pro", status: "active", providerRef: `ls:order:${data.id ?? ""}` };
    case "order_refunded":
      return { plan: "free", status: "cancelled", providerRef: `ls:order:${data.id ?? ""}` };
    default:
      return null; // ignore everything else (renewals confirm via updated)
  }
}

/** True when the event grants Pro (drives purchaser activation). */
export function isProGrant(
  eventName: string,
  data: { attributes?: { status?: string; order_id?: number; identifier?: string }; id?: string },
): boolean {
  return eventToWrite(eventName, data)?.plan === "pro";
}

async function writeEntitlement(
  env: Env,
  accountId: string,
  write: BillingWrite,
): Promise<boolean> {
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_ROLE_KEY) return false;
  const headers = {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY,
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY}`,
    "Content-Type": "application/json",
    Prefer: "resolution=merge-duplicates",
  };
  const base = entitlementForPlan(write.plan);
  const now = Date.now();
  const ent = await fetch(`${env.SUPABASE_URL}/rest/v1/keres_entitlements?on_conflict=account_id`, {
    method: "POST",
    headers,
    body: JSON.stringify({
      account_id: accountId,
      plan: base.plan,
      plan_version: base.planVersion,
      profile_cap: base.profileCap,
      sync_enabled: base.syncEnabled,
      cli_enabled: base.cliEnabled,
      cloud_enabled: base.cloudEnabled,
      // A real purchase is the source of truth: any operator grant
      // window ends here so expiry can never downgrade a paying account.
      pro_expires_at_ms: 0,
      granted_by: "",
      granted_at_ms: 0,
      updated_at_ms: now,
    }),
  });
  if (!ent.ok) return false;
  const sub = await fetch(
    `${env.SUPABASE_URL}/rest/v1/keres_subscriptions?on_conflict=account_id`,
    {
      method: "POST",
      headers,
      body: JSON.stringify({
        account_id: accountId,
        status: write.status,
        provider: "lemonsqueezy",
        provider_ref: write.providerRef,
        updated_at_ms: now,
      }),
    },
  );
  return sub.ok;
}

/** Applies a verified Lemon Squeezy webhook. Returns true when stored. */
export async function applyBillingEvent(
  env: Env,
  eventName: string,
  meta: {
    custom_data?: {
      account_id?: unknown;
      purchasing_device_id?: unknown;
      purchasing_install_id?: unknown;
    };
  },
  data: { attributes?: { status?: string }; id?: string },
): Promise<boolean> {
  const accountId = meta.custom_data?.account_id;
  if (typeof accountId !== "string" || !accountId) return false;
  // The account must exist — webhooks never create identities.
  const existing = await fetchEntitlement(env, accountId);
  if (!existing) return false;
  const write = eventToWrite(eventName, data);
  if (!write) return true; // recognized-but-irrelevant event: ack, change nothing
  return writeEntitlement(env, accountId, write);
}
