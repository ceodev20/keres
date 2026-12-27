// Provider-neutral billing service (Stage 33). Keres owns plan state, workspace
// caps, and credit grants; Freemius is only checkout + webhook.

import type { Env } from "../types.js";
import { CreditService, type CreditLot } from "./credits.js";
import { CATALOG, isSku, productFor, type BillingSku } from "./catalog.js";
import {
  billingConfigStatus,
  billingMode,
  freemiusProvider,
  type BillingEvent,
} from "./provider.js";
import { entitlementForPlan } from "../entitlements.js";

export class BillingError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
}

function serviceHeaders(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
    Prefer: "return=minimal",
  };
}

function rest(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}

async function rows<T>(env: Env, path: string): Promise<T[]> {
  const res = await fetch(`${rest(env)}${path}`, { headers: serviceHeaders(env) });
  if (!res.ok) return [];
  return (await res.json()) as T[];
}

async function upsert(env: Env, table: string, row: Record<string, unknown>): Promise<boolean> {
  const res = await fetch(`${rest(env)}/${table}`, {
    method: "POST",
    headers: { ...serviceHeaders(env), Prefer: "resolution=merge-duplicates" },
    body: JSON.stringify(row),
  });
  return res.ok || res.status === 409;
}

export class BillingService {
  constructor(
    private env: Env,
    private credits: CreditService,
    private now: () => number = Date.now,
  ) {}

  catalog() {
    return {
      provider: "freemius",
      configured: Boolean(
        this.env.FREEMIUS_PRODUCT_ID &&
        this.env.FREEMIUS_PLAN_PRO_ID &&
        this.env.FREEMIUS_SECRET_KEY,
      ),
      products: CATALOG.map((product) => ({
        sku: product.sku,
        kind: product.kind,
        name: product.name,
        priceCents: product.priceCents,
        currency: product.currency,
        credits: product.credits,
        period: product.period,
        workspaceLimit: product.workspaceLimit,
        bonusPercent: product.bonusPercent,
        alwaysOnIncluded: product.alwaysOnIncluded,
      })),
    };
  }

  billingStatus() {
    return billingConfigStatus(this.env);
  }

  async testCheckout(sku: BillingSku = "plan_pro") {
    const result = await freemiusProvider.checkout(this.env, {
      sku,
      quantity: 1,
      accountId: "admin-selftest",
      orgId: "admin-selftest",
      email: null,
      successUrl: "https://app.keresruntime.com/billing/success",
      cancelUrl: "https://app.keresruntime.com/billing/cancel",
    });
    const url = new URL(result.url);
    return {
      url: result.url,
      mode: billingMode(this.env),
      sandboxTokenPresent: Boolean(url.searchParams.get("sandbox")),
      sandboxContextPresent: Boolean(url.searchParams.get("s_ctx_ts")),
    };
  }

  async orgForAccount(accountId: string): Promise<string> {
    const members = await rows<{ org_id: string }>(
      this.env,
      `/keres_memberships?account_id=eq.${encodeURIComponent(accountId)}` +
        `&status=eq.active&select=org_id&order=created_at.asc&limit=1`,
    );
    return members[0]?.org_id ?? `org_personal_${accountId.replace(/-/g, "")}`;
  }

  async accountForEmail(email: string): Promise<string | null> {
    const normalized = email.trim().toLowerCase();
    if (!normalized) return null;
    const found = await rows<{ id: string }>(
      this.env,
      `/keres_accounts?display_label=ilike.${encodeURIComponent(normalized)}&select=id&limit=1`,
    );
    return found[0]?.id ?? null;
  }

  async checkout(
    accountId: string,
    orgId: string,
    sku: BillingSku,
    quantity = 1,
    email: string | null = null,
    origin = "https://app.keresruntime.com",
  ): Promise<{ url: string }> {
    if (!isSku(sku) || sku === "plan_free") {
      throw new BillingError("BILLING_INVALID_SKU", "Unknown plan or pack.", 400);
    }
    const membership = await rows<{ org_id: string }>(
      this.env,
      `/keres_memberships?account_id=eq.${encodeURIComponent(accountId)}` +
        `&org_id=eq.${encodeURIComponent(orgId)}&status=eq.active&select=org_id&limit=1`,
    );
    if (membership.length === 0) {
      throw new BillingError("BILLING_FORBIDDEN", "You cannot bill this workspace.", 403);
    }
    if (sku === "pack_10k" || sku === "addon_always_on") {
      const [billing] = await rows<{ plan_sku?: string }>(
        this.env,
        `/keres_org_billing?org_id=eq.${encodeURIComponent(orgId)}&select=plan_sku&limit=1`,
      );
      const planSku = String(billing?.plan_sku ?? "plan_free");
      if (planSku !== "plan_plus" && planSku !== "plan_pro" && planSku !== "plan_agency") {
        throw new BillingError(
          "BILLING_PLAN_REQUIRED",
          "Cloud credits and Always-On workspaces are available on Plus and Pro. Upgrade your plan first.",
          402,
        );
      }
    }
    try {
      return await freemiusProvider.checkout(this.env, {
        sku,
        quantity: Math.max(1, Math.min(10, Math.floor(quantity))),
        accountId,
        orgId,
        email,
        successUrl: `${origin}/billing/success`,
        cancelUrl: `${origin}/billing/cancel`,
      });
    } catch (error) {
      if (error instanceof Error && error.message === "BILLING_SANDBOX_NOT_CONFIGURED") {
        throw new BillingError(
          "BILLING_SANDBOX_NOT_CONFIGURED",
          "Sandbox checkout is missing the Freemius secret or public key.",
          503,
        );
      }
      throw new BillingError(
        "BILLING_NOT_CONFIGURED",
        "Checkout is not configured yet. Try again shortly.",
        503,
      );
    }
  }

  private async recordWebhook(
    event: BillingEvent,
    environment: "sandbox" | "live",
  ): Promise<boolean> {
    const id = `wh_${event.eventId}`.slice(0, 200);
    const res = await fetch(`${rest(this.env)}/keres_processed_webhooks`, {
      method: "POST",
      headers: serviceHeaders(this.env),
      body: JSON.stringify({
        id,
        provider: "freemius",
        event_id: event.eventId,
        event_type: event.type,
        environment,
        result: "processed",
      }),
    });
    return res.ok || res.status === 409;
  }

  private async alreadyProcessed(event: BillingEvent): Promise<boolean> {
    const found = await rows<{ id: string }>(
      this.env,
      `/keres_processed_webhooks?provider=eq.freemius` +
        `&event_id=eq.${encodeURIComponent(event.eventId)}&select=id&limit=1`,
    );
    return found.length > 0;
  }

  async handleWebhook(rawBody: string, headers: Headers): Promise<{ handled: number }> {
    const secret = this.env.FREEMIUS_SECRET_KEY ?? "";
    const valid = await freemiusProvider.verify(rawBody, headers, secret);
    if (!valid) throw new BillingError("BILLING_SIGNATURE", "Invalid webhook signature.", 401);
    let events: BillingEvent[];
    const sandboxMode = this.env.FREEMIUS_SANDBOX !== "false";
    let payload: Record<string, unknown> = {};
    try {
      payload = JSON.parse(rawBody) as Record<string, unknown>;
      events = freemiusProvider.parse(this.env, rawBody);
    } catch {
      throw new BillingError("BILLING_PAYLOAD", "Invalid webhook payload.", 400);
    }
    const objects = (payload.objects ?? {}) as Record<string, unknown>;
    const payment = (objects.payment ?? {}) as Record<string, unknown>;
    const marker =
      payload.is_sandbox === true || payload.sandbox === true || payment.is_sandbox === true;
    const explicitLive = payload.is_sandbox === false || payment.is_sandbox === false;
    if ((sandboxMode && explicitLive) || (!sandboxMode && marker)) {
      throw new BillingError(
        "BILLING_ENVIRONMENT",
        "Webhook environment does not match billing mode.",
        400,
      );
    }
    const environment: "sandbox" | "live" = sandboxMode ? "sandbox" : "live";
    let handled = 0;
    for (const event of events) {
      if (await this.alreadyProcessed(event)) continue;
      const accountId =
        event.accountId ?? (event.email ? await this.accountForEmail(event.email) : null);
      if (!accountId) continue;
      const orgId = await this.orgForAccount(accountId);
      await this.recordWebhook(event, environment);
      await this.applyEvent(event, accountId, orgId);
      handled += 1;
    }
    return { handled };
  }

  private async applyEvent(event: BillingEvent, accountId: string, orgId: string): Promise<void> {
    if (event.type === "credits.purchased") {
      const product = productFor(event.sku);
      await this.credits.grant({
        orgId,
        credits: product.credits * Math.max(1, event.quantity),
        sourceKind: "pack",
        sourceRef: `${event.sku}:${event.providerRef}`,
        expiresAtMs: 0,
        idempotencyKey: `pack:${event.sku}:${event.providerRef}`,
      });
      return;
    }
    if (event.type === "payment.refunded") {
      await this.credits.revokeLot(orgId, "pack", `${event.sku}:${event.providerRef}`);
      return;
    }
    if (event.sku === "addon_always_on") {
      const now = this.now();
      const active =
        event.type !== "subscription.cancelled" && event.type !== "subscription.payment_failed";
      const quantity = active ? Math.max(0, Math.floor(Number(event.quantity) || 1)) : 0;
      const periodEnd =
        event.periodEndMs && event.periodEndMs > now ? event.periodEndMs : now + 30 * 86_400_000;
      await upsert(this.env, "keres_entitlements", {
        account_id: accountId,
        addon_always_on_active: active,
        addon_always_on_quantity: quantity,
        addon_always_on_period_end_ms: active ? periodEnd : 0,
        updated_at_ms: now,
      });
      return;
    }
    const planSku = event.sku === "plan_pro" ? "plan_pro" : "plan_plus";
    const product = productFor(planSku);
    const now = this.now();
    const periodEnd =
      event.periodEndMs && event.periodEndMs > now ? event.periodEndMs : now + 30 * 86_400_000;
    const status =
      event.type === "subscription.cancelled"
        ? "cancelled"
        : event.type === "subscription.payment_failed"
          ? "past_due"
          : "active";
    await upsert(this.env, "keres_org_billing", {
      org_id: orgId,
      plan_sku: planSku,
      provider: "freemius",
      external_customer_id: accountId,
      external_subscription_id: event.providerRef,
      status,
      period_start_ms: now,
      period_end_ms: periodEnd,
      workspace_limit: product.workspaceLimit,
      updated_at: new Date(now).toISOString(),
    });
    const entitlement = entitlementForPlan(
      status === "active" ? (planSku === "plan_pro" ? "pro" : "plus") : "free",
    );
    await upsert(this.env, "keres_entitlements", {
      account_id: accountId,
      plan: entitlement.plan,
      plan_version: entitlement.planVersion,
      profile_cap: entitlement.profileCap,
      sync_enabled: entitlement.syncEnabled,
      cli_enabled: entitlement.cliEnabled,
      cloud_enabled: entitlement.cloudEnabled,
      always_on_included: entitlement.alwaysOnIncluded ?? 0,
      always_on_slots: entitlement.alwaysOnSlots ?? 0,
      updated_at_ms: now,
    });
    if (status === "active") {
      await this.credits.replacePlan({
        orgId,
        credits: product.credits,
        sourceRef: `${event.providerRef}:${periodEnd}`,
        expiresAtMs: periodEnd + 3 * 86_400_000,
        idempotencyKey: `plan:${event.providerRef}:${periodEnd}`,
      });
    } else if (status === "cancelled") {
      const summary = await this.credits.summary(orgId);
      for (const lot of summary.lots) {
        if (lot.sourceKind === "plan" && !lot.revokedAtMs && lot.creditsRemaining > 0) {
          await this.credits.revokeLot(orgId, "plan", lot.sourceRef);
        }
      }
    }
  }

  async summary(orgId: string) {
    const [billing] = await rows<Record<string, unknown>>(
      this.env,
      `/keres_org_billing?org_id=eq.${encodeURIComponent(orgId)}&select=*&limit=1`,
    );
    const credits = await this.credits.summary(orgId);
    return {
      plan: {
        sku: String(billing?.plan_sku ?? "plan_free"),
        status: String(billing?.status ?? "inactive"),
        periodEndMs: Number(billing?.period_end_ms) || 0,
        workspaceLimit: Number(billing?.workspace_limit) || 1,
      },
      credits: {
        balance: credits.wallet.balanceCredits,
        reserved: credits.wallet.reservedCredits,
        lots: credits.lots.map((lot: CreditLot) => ({
          lotId: lot.lotId,
          sourceKind: lot.sourceKind,
          sourceRef: lot.sourceRef,
          creditsTotal: lot.creditsTotal,
          creditsRemaining: lot.creditsRemaining,
          createdAtMs: lot.createdAtMs,
          expiresAtMs: lot.expiresAtMs,
          revokedAtMs: lot.revokedAtMs,
        })),
      },
    };
  }
}
