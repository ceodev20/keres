// Billing HTTP surface (Stage 33). Provider-neutral.

import { fail, json } from "../security.js";
import type { Env } from "../types.js";
import { BillingError, BillingService } from "./service.js";
import { isSku, type BillingSku } from "./catalog.js";

export interface BillingDeps {
  serviceFor: (env: Env) => BillingService;
  verifySession: (req: Request, env: Env) => Promise<string | null>;
  now?: () => number;
}

async function readJson(req: Request): Promise<Record<string, unknown>> {
  try {
    return (await req.json()) as Record<string, unknown>;
  } catch {
    return {};
  }
}

export function createBillingGateway(deps: BillingDeps) {
  return async function billing(
    req: Request,
    env: Env,
    path: string,
    _url: URL,
  ): Promise<Response | null> {
    const service = deps.serviceFor(env);
    try {
      if (req.method === "GET" && path === "/v1/billing/catalog") {
        return json(service.catalog());
      }

      if (req.method === "POST" && path === "/v1/billing/checkout") {
        const accountId = await deps.verifySession(req, env);
        if (!accountId) return fail("AUTH_REQUIRED", "Sign in to change your plan.", 401);
        const body = await readJson(req);
        const sku = body.sku;
        if (!isSku(sku) || sku === "plan_free") {
          return fail("BILLING_INVALID_SKU", "Choose a plan or credit pack.", 400);
        }
        const orgId =
          typeof body.orgId === "string" && body.orgId
            ? body.orgId
            : await service.orgForAccount(accountId);
        const quantity = Math.max(1, Math.min(10, Math.floor(Number(body.quantity) || 1)));
        const result = await service.checkout(
          accountId,
          orgId,
          sku as BillingSku,
          quantity,
          typeof body.email === "string" ? body.email : null,
          typeof body.origin === "string" ? body.origin : "https://app.keresruntime.com",
        );
        return json(result);
      }

      const summary = /^\/v1\/orgs\/([^/]+)\/billing\/?$/.exec(path);
      if (summary && req.method === "GET") {
        const accountId = await deps.verifySession(req, env);
        if (!accountId) return fail("AUTH_REQUIRED", "Sign in to view billing.", 401);
        const orgId = decodeURIComponent(summary[1]);
        const ownOrg = await service.orgForAccount(accountId);
        if (ownOrg !== orgId) {
          return fail("BILLING_FORBIDDEN", "You cannot view this billing account.", 403);
        }
        return json(await service.summary(orgId));
      }

      if (req.method === "POST" && path === "/v1/webhooks/billing/freemius") {
        const raw = await req.text();
        const result = await service.handleWebhook(raw, req.headers);
        return json(result);
      }

      return null;
    } catch (error) {
      if (error instanceof BillingError) {
        return fail(error.code, error.message, error.status);
      }
      return fail("BILLING_ERROR", "Billing could not complete that request.", 500);
    }
  };
}
