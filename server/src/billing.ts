// Lemon Squeezy billing boundary.
// One Pro subscription variant (ID from env, created in the LS dashboard —
// products can't be created via API). The Worker creates test/live checkouts
// with the account id attached, and the webhook flips entitlements after
// verifying the HMAC signature. Prices live in Lemon Squeezy, never here.

import type { Env } from "./types.js";
import { fetchEntitlement } from "./supabase.js";
import { limitsFor, isCloudPack } from "./cloud/packs.js";
import { entitlementForPlan } from "./entitlements.js";

const LS_API = "https://api.lemonsqueezy.com/v1";

export function baseVariant(env: Env): string {
  return env.LEMON_SQUEEZY_BASE_VARIANT_ID || env.LEMON_SQUEEZY_VARIANT_ID || "";
}

export function billingProductForVariant(
  env: Env,
  variantId: string | number | undefined,
): "base" | "compute" | "storage" | "compute_once" | "storage_once" | null {
  const id = String(variantId ?? "");
  if (!id) return null;
  if (id === baseVariant(env)) return "base";
  if (id === (env.LEMON_SQUEEZY_COMPUTE_VARIANT_ID ?? "")) return "compute";
  if (id === (env.LEMON_SQUEEZY_STORAGE_VARIANT_ID ?? "")) return "storage";
  if (id === (env.LEMON_SQUEEZY_COMPUTE_ONCE_VARIANT_ID ?? "")) return "compute_once";
  if (id === (env.LEMON_SQUEEZY_STORAGE_ONCE_VARIANT_ID ?? "")) return "storage_once";
  return null;
}

export function billingConfigured(env: Env): boolean {
  return Boolean(env.LEMON_SQUEEZY_API_KEY && env.LEMON_SQUEEZY_STORE_ID && baseVariant(env));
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
  return createCloudCheckout(env, accountId, email, origin, "base", 1, purchaser);
}

export async function createCloudCheckout(
  env: Env,
  accountId: string,
  email: string | null,
  origin: string,
  productKey: "base" | "compute" | "storage" | "compute_once" | "storage_once",
  quantity: number,
  purchaser?: { deviceId?: string; installId?: string },
): Promise<
  { ok: true; url: string } | { ok: false; code: string; message: string; status: number }
> {
  const variantId =
    productKey === "base"
      ? baseVariant(env)
      : productKey === "compute"
        ? (env.LEMON_SQUEEZY_COMPUTE_VARIANT_ID ?? "")
        : productKey === "storage"
          ? (env.LEMON_SQUEEZY_STORAGE_VARIANT_ID ?? "")
          : productKey === "compute_once"
            ? (env.LEMON_SQUEEZY_COMPUTE_ONCE_VARIANT_ID ?? "")
            : (env.LEMON_SQUEEZY_STORAGE_ONCE_VARIANT_ID ?? "");
  if (!variantId) {
    return {
      ok: false,
      code: "BILLING_NOT_CONFIGURED",
      message: "That cloud plan is not configured in this build yet.",
      status: 503,
    };
  }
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
              enabled_variants: [Number(variantId)],
              redirect_url: `${origin}/billing/success`,
              receipt_thank_you_note: "Welcome to Keres Pro — return to the app and press Refresh.",
            },
            checkout_data: {
              ...(email ? { email } : {}),
              custom: {
                account_id: accountId,
                product_key: productKey,
                ...(purchaser?.deviceId ? { purchasing_device_id: purchaser.deviceId } : {}),
                ...(purchaser?.installId ? { purchasing_install_id: purchaser.installId } : {}),
              },
              variant_quantities: [
                { variant_id: Number(variantId), quantity: Math.max(1, Math.floor(quantity)) },
              ],
            },
          },
          relationships: {
            store: { data: { type: "stores", id: String(env.LEMON_SQUEEZY_STORE_ID) } },
            variant: { data: { type: "variants", id: String(variantId) } },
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

function billingHeaders(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
    Prefer: "resolution=merge-duplicates",
  };
}

interface BillingSubscriptionRow {
  product_key: "base" | "compute" | "storage";
  status: string;
  quantity: number;
  renews_at?: string | null;
  updated_at_ms?: number | null;
}

const PAST_DUE_GRACE_MS = 7 * 24 * 60 * 60 * 1000;

function subscriptionIsActive(row: BillingSubscriptionRow, now: number): boolean {
  if (row.status === "active" || row.status === "on_trial") return true;
  if (row.status === "past_due") {
    return now - (Number(row.updated_at_ms) || 0) < PAST_DUE_GRACE_MS;
  }
  return false;
}

function subtractOneMonth(ms: number): number {
  const date = new Date(ms);
  const day = date.getUTCDate();
  date.setUTCMonth(date.getUTCMonth() - 1);
  if (date.getUTCDate() !== day) {
    // Feb 31 -> Feb 28/29: clamp to the last valid day, not a spillover month.
    date.setUTCDate(0);
  }
  return date.getTime();
}

interface AddonGrantRow {
  product_key: "compute_once" | "storage_once";
  quantity: number;
  expires_at_ms: number;
}

async function upsertBillingSubscription(
  env: Env,
  accountId: string,
  subscriptionId: string,
  productKey: "base" | "compute" | "storage" | "compute_once" | "storage_once",
  variantId: string,
  subscriptionItemId: string,
  quantity: number,
  status: string,
  renewsAt: string | null,
): Promise<boolean> {
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_ROLE_KEY) return false;
  const active = ["active", "on_trial", "past_due"].includes(status);
  const res = await fetch(
    `${env.SUPABASE_URL}/rest/v1/keres_billing_subscriptions?on_conflict=provider_subscription_id`,
    {
      method: "POST",
      headers: billingHeaders(env),
      body: JSON.stringify({
        provider_subscription_id: subscriptionId,
        account_id: accountId,
        product_key: productKey,
        variant_id: variantId,
        subscription_item_id: subscriptionItemId,
        quantity: Math.max(0, Math.floor(quantity)),
        status: active ? "active" : "inactive",
        renews_at: renewsAt,
        cancelled_at: active ? null : new Date().toISOString(),
        updated_at_ms: Date.now(),
      }),
    },
  );
  return res.ok || res.status === 409;
}

async function recomputeCloudEntitlement(env: Env, accountId: string): Promise<boolean> {
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_ROLE_KEY) return false;
  const existing = await fetchEntitlement(env, accountId);
  if (!existing) return false;
  const now = Date.now();
  const rowsRes = await fetch(
    `${env.SUPABASE_URL}/rest/v1/keres_billing_subscriptions?account_id=eq.${encodeURIComponent(accountId)}&select=product_key,status,quantity,renews_at,updated_at_ms`,
    { headers: billingHeaders(env) },
  );
  if (!rowsRes.ok) return false;
  const rows = (await rowsRes.json()) as BillingSubscriptionRow[];
  const active = rows.filter((row) => subscriptionIsActive(row, now));
  const baseRow = active.find((row) => row.product_key === "base");
  const baseActive = Boolean(baseRow);
  const computeQuantity = active
    .filter((row) => row.product_key === "compute")
    .reduce((sum, row) => sum + (Number(row.quantity) || 0), 0);
  const storageQuantity = active
    .filter((row) => row.product_key === "storage")
    .reduce((sum, row) => sum + (Number(row.quantity) || 0), 0);
  const storageActive = storageQuantity > 0;
  const basePeriodEndMs = baseRow?.renews_at ? Date.parse(baseRow.renews_at) : 0;
  const basePeriodStartMs = basePeriodEndMs > 0 ? subtractOneMonth(basePeriodEndMs) : 0;
  const grantsRes = await fetch(
    `${env.SUPABASE_URL}/rest/v1/keres_cloud_addon_grants?account_id=eq.${encodeURIComponent(accountId)}&revoked_at_ms=is.null&expires_at_ms=gt.${now}&select=product_key,quantity,expires_at_ms`,
    { headers: billingHeaders(env) },
  );
  const grants = grantsRes.ok ? ((await grantsRes.json()) as AddonGrantRow[]) : [];
  const oneTimeComputeMinutes = grants
    .filter((grant) => grant.product_key === "compute_once")
    .reduce((sum, grant) => sum + (Number(grant.quantity) || 0) * 6000, 0);
  const oneTimeStorageUntilMs = grants
    .filter((grant) => grant.product_key === "storage_once")
    .reduce((max, grant) => Math.max(max, Number(grant.expires_at_ms) || 0), 0);
  const oneTimeExpiresAtMs = grants.reduce(
    (max, grant) => Math.max(max, Number(grant.expires_at_ms) || 0),
    0,
  );
  const pack = isCloudPack(existing.cloudPack) ? existing.cloudPack : "balanced";
  const limits = limitsFor(
    pack,
    computeQuantity,
    storageQuantity,
    oneTimeComputeMinutes,
    oneTimeStorageUntilMs > now,
  );
  const plan = baseActive ? "pro" : "free";
  const base = entitlementForPlan(plan);
  const ent = await fetch(`${env.SUPABASE_URL}/rest/v1/keres_entitlements?on_conflict=account_id`, {
    method: "POST",
    headers: billingHeaders(env),
    body: JSON.stringify({
      account_id: accountId,
      plan: base.plan,
      plan_version: base.planVersion,
      profile_cap: base.profileCap,
      sync_enabled: base.syncEnabled,
      cli_enabled: base.cliEnabled,
      cloud_enabled: base.cloudEnabled,
      pro_expires_at_ms: 0,
      granted_by: "",
      granted_at_ms: 0,
      cloud_pack: pack,
      addon_compute_quantity: computeQuantity,
      addon_storage_active: storageActive,
      addon_storage_quantity: storageQuantity,
      addon_compute_once_minutes: oneTimeComputeMinutes,
      addon_storage_once_until_ms: oneTimeStorageUntilMs,
      addon_once_expires_at_ms: oneTimeExpiresAtMs,
      cloud_period_start_ms: basePeriodStartMs,
      cloud_period_end_ms: basePeriodEndMs,
      compute_minutes_limit: limits.computeMinutes,
      volume_gb: limits.volumeGb,
      cloud_files_quota_bytes: limits.cloudFilesBytes,
      updated_at_ms: now,
    }),
  });
  if (!ent.ok) return false;
  const sub = await fetch(
    `${env.SUPABASE_URL}/rest/v1/keres_subscriptions?on_conflict=account_id`,
    {
      method: "POST",
      headers: billingHeaders(env),
      body: JSON.stringify({
        account_id: accountId,
        status: baseActive ? "active" : "inactive",
        provider: "lemonsqueezy",
        provider_ref: "cloud-subscriptions",
        updated_at_ms: now,
      }),
    },
  );
  return sub.ok;
}

async function recordBillingEvent(
  env: Env,
  eventId: string,
  accountId: string,
  eventName: string,
): Promise<boolean> {
  if (!eventId || !env.SUPABASE_URL || !env.SUPABASE_SERVICE_ROLE_KEY) return true;
  const res = await fetch(`${env.SUPABASE_URL}/rest/v1/keres_billing_events?on_conflict=event_id`, {
    method: "POST",
    headers: { ...billingHeaders(env), Prefer: "resolution=ignore-duplicates" },
    body: JSON.stringify({
      event_id: eventId,
      account_id: accountId,
      event_name: eventName,
      received_at_ms: Date.now(),
    }),
  });
  return res.ok || res.status === 409;
}

async function grantOneTimeAddon(
  env: Env,
  accountId: string,
  orderId: string,
  productKey: "compute_once" | "storage_once",
  quantity: number,
  basePeriodEndMs: number,
): Promise<boolean> {
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_ROLE_KEY) return false;
  const now = Date.now();
  // A one-time block is a pass for the current Base period only. It can never
  // push the Base expiry forward. Cap at 30 days for deployments without a
  // known renewal date; the Base cloud flag still gates access.
  const thirtyDays = now + 30 * 24 * 60 * 60 * 1000;
  const expiresAtMs = basePeriodEndMs > now ? Math.min(basePeriodEndMs, thirtyDays) : thirtyDays;
  const res = await fetch(
    `${env.SUPABASE_URL}/rest/v1/keres_cloud_addon_grants?on_conflict=grant_id`,
    {
      method: "POST",
      headers: { ...billingHeaders(env), Prefer: "resolution=merge-duplicates" },
      body: JSON.stringify({
        grant_id: `grant_${orderId}_${productKey}`,
        account_id: accountId,
        provider_order_id: orderId,
        product_key: productKey,
        quantity: Math.max(1, Math.floor(quantity)),
        granted_at_ms: now,
        expires_at_ms: expiresAtMs,
        revoked_at_ms: null,
      }),
    },
  );
  if (!res.ok && res.status !== 409) return false;
  return recomputeCloudEntitlement(env, accountId);
}

async function revokeOneTimeAddon(env: Env, accountId: string, orderId: string): Promise<boolean> {
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_ROLE_KEY) return false;
  const res = await fetch(
    `${env.SUPABASE_URL}/rest/v1/keres_cloud_addon_grants?account_id=eq.${encodeURIComponent(accountId)}&provider_order_id=eq.${encodeURIComponent(orderId)}`,
    {
      method: "PATCH",
      headers: { ...billingHeaders(env), Prefer: "return=minimal" },
      body: JSON.stringify({ revoked_at_ms: Date.now() }),
    },
  );
  if (!res.ok) return false;
  return recomputeCloudEntitlement(env, accountId);
}

async function deactivateBillingSubscription(
  env: Env,
  accountId: string,
  subscriptionId: string,
): Promise<boolean> {
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_ROLE_KEY) return false;
  const res = await fetch(
    `${env.SUPABASE_URL}/rest/v1/keres_billing_subscriptions?account_id=eq.${encodeURIComponent(accountId)}&provider_subscription_id=eq.${encodeURIComponent(subscriptionId)}`,
    {
      method: "PATCH",
      headers: { ...billingHeaders(env), Prefer: "return=minimal" },
      body: JSON.stringify({
        status: "inactive",
        cancelled_at: new Date().toISOString(),
        updated_at_ms: Date.now(),
      }),
    },
  );
  if (!res.ok) return false;
  return recomputeCloudEntitlement(env, accountId);
}

/** Applies a verified Lemon Squeezy webhook. Returns true when stored. */
export async function applyBillingEvent(
  env: Env,
  eventName: string,
  meta: {
    custom_data?: {
      account_id?: unknown;
      product_key?: unknown;
      purchasing_device_id?: unknown;
      purchasing_install_id?: unknown;
    };
    webhook_id?: unknown;
    event_id?: unknown;
  },
  data: {
    attributes?: {
      status?: string;
      variant_id?: string | number;
      first_order_item?: { id?: string | number; variant_id?: string | number; quantity?: number };
      first_subscription_item?: { id?: string | number; quantity?: number };
      subscription_id?: string | number;
      renews_at?: string | null;
    };
    id?: string;
  },
): Promise<boolean> {
  const accountId = meta.custom_data?.account_id;
  if (typeof accountId !== "string" || !accountId) return false;
  // The account must exist; webhooks never create identities.
  const existing = await fetchEntitlement(env, accountId);
  if (!existing) return false;

  const customProduct =
    meta.custom_data?.product_key === "base" ||
    meta.custom_data?.product_key === "compute" ||
    meta.custom_data?.product_key === "storage" ||
    meta.custom_data?.product_key === "compute_once" ||
    meta.custom_data?.product_key === "storage_once"
      ? meta.custom_data.product_key
      : null;
  const variantId = data.attributes?.variant_id ?? data.attributes?.first_order_item?.variant_id;
  const productKey = billingProductForVariant(env, variantId) ?? customProduct;
  const orderId = data.id ?? "";
  const refundEvent =
    eventName === "order_refunded" ||
    eventName === "order_deleted" ||
    eventName === "order_cancelled";

  if (productKey === "compute_once" || productKey === "storage_once") {
    if (!orderId) return false;
    const eventId =
      (typeof meta.webhook_id === "string" && meta.webhook_id) ||
      (typeof meta.event_id === "string" && meta.event_id) ||
      `${eventName}:${orderId}`;
    await recordBillingEvent(env, eventId, accountId, eventName);
    // Refunds revoke the credit. Only a paid order grants it. Replaying a
    // refund can never become a fresh grant.
    if (refundEvent) return revokeOneTimeAddon(env, accountId, orderId);
    if (eventName !== "order_created" && eventName !== "order_paid") return true;
    const quantity = Math.max(1, Number(data.attributes?.first_order_item?.quantity) || 1);
    return grantOneTimeAddon(
      env,
      accountId,
      orderId,
      productKey,
      quantity,
      existing.cloudPeriodEndMs ?? 0,
    );
  }

  if (productKey) {
    const subscriptionId = String(data.attributes?.subscription_id ?? data.id ?? "") || "";
    if (!subscriptionId) return false;
    const eventId =
      (typeof meta.webhook_id === "string" && meta.webhook_id) ||
      (typeof meta.event_id === "string" && meta.event_id) ||
      `${eventName}:${subscriptionId}:${data.attributes?.status ?? ""}`;
    await recordBillingEvent(env, eventId, accountId, eventName);
    // An order-level refund for a recurring product must deactivate its
    // subscription row; it must never write a new row keyed by order id.
    if (refundEvent) {
      return deactivateBillingSubscription(env, accountId, subscriptionId);
    }
    if (!eventName.startsWith("subscription_")) return true;
    const quantity = Math.max(
      1,
      Number(
        data.attributes?.first_subscription_item?.quantity ??
          data.attributes?.first_order_item?.quantity,
      ) || 1,
    );
    const ok = await upsertBillingSubscription(
      env,
      accountId,
      subscriptionId,
      productKey,
      String(variantId ?? ""),
      String(
        data.attributes?.first_subscription_item?.id ?? data.attributes?.first_order_item?.id ?? "",
      ),
      quantity,
      data.attributes?.status ?? "inactive",
      data.attributes?.renews_at ?? null,
    );
    if (!ok) return false;
    return recomputeCloudEntitlement(env, accountId);
  }

  // Legacy single-variant / one-time orders remain supported.
  const write = eventToWrite(eventName, data);
  if (!write) return true; // recognized-but-irrelevant event: ack, change nothing
  return writeEntitlement(env, accountId, write);
}
