// Credit wallet HTTP surface (Stage 32E). Agencies can read their wallet and
// ledger; billing owners can top up. Operator top-ups use ADMIN_API_KEY.

import { adminAuthorized } from "../admin.js";
import { audit } from "../admin-console.js";
import { authorizeOrg } from "../tenancy/service.js";
import type { TenancyStore } from "../tenancy/store.js";
import { TenancyError } from "../tenancy/service.js";
import { fail, json } from "../security.js";
import type { Env } from "../types.js";
import type { CreditService } from "./credits.js";

export interface CreditDeps {
  serviceFor: (env: Env) => CreditService;
  tenancyFor: (env: Env) => TenancyStore;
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

function amountOf(value: unknown): number {
  const amount = Math.floor(Number(value));
  return Number.isFinite(amount) && amount > 0 && amount <= 1_000_000 ? amount : 0;
}

export function createCreditGateway(deps: CreditDeps) {
  const nowMs = () => (deps.now ?? Date.now)();

  return async function credits(
    req: Request,
    env: Env,
    path: string,
    _url: URL,
  ): Promise<Response | null> {
    const service = deps.serviceFor(env);
    const tenancyStore = deps.tenancyFor(env);
    try {
      // Operator preview/apply for duplicate plan lots. Preview never writes.
      const adminReconcile =
        /^\/v1\/admin\/orgs\/([^/]+)\/credits\/reconcile\/?$/.exec(path);
      if (adminReconcile && (req.method === "GET" || req.method === "POST")) {
        if (!adminAuthorized(req, env)) {
          return fail("AUTH_REQUIRED", "Operator authorization required.", 401);
        }
        const orgId = decodeURIComponent(adminReconcile[1]);
        if (!/^[A-Za-z0-9:_-]{1,128}$/.test(orgId)) {
          return fail("AUTH_INVALID_REQUEST", "Organization reference is invalid.", 400);
        }
        const body = req.method === "POST" ? await readJson(req) : {};
        const reconciliation = await service.reconcilePlanLots(
          orgId,
          req.method === "POST",
        );
        let refund: { refundedCredits: number; alreadyRefunded: boolean } | null = null;
        if (req.method === "POST" && typeof body.refundRunId === "string" && body.refundRunId) {
          const credits = amountOf(body.refundCredits);
          if (!credits) {
            return fail("CREDIT_INVALID", "Refund credits must be positive.", 400);
          }
          const result = await service.refundRun(
            orgId,
            body.refundRunId.slice(0, 160),
            credits,
            typeof body.refundReason === "string"
              ? body.refundReason.slice(0, 240)
              : "Failed run refund",
          );
          refund = {
            refundedCredits: result.refundedCredits,
            alreadyRefunded: result.alreadyRefunded,
          };
        }
        if (req.method === "POST") {
          const reason =
            typeof body.reason === "string" && body.reason.trim()
              ? body.reason.trim().slice(0, 240)
              : "Plan-lot reconciliation";
          await audit(env, {
            action: "org.credits.reconcile",
            orgId,
            target: orgId,
            actor: req.headers.get("x-operator-id") || "operator",
            detail: {
              reason,
              walletBefore: reconciliation.walletBefore.balanceCredits,
              walletAfter: reconciliation.walletAfter.balanceCredits,
              keepSourceRef: reconciliation.keepSourceRef,
              revoked: reconciliation.revoke,
              refund,
            },
          });
        }
        return json({ reconciliation, refund });
      }

      // Operator top-up (packs, compensation, manual reconciliation).
      const adminTopup = /^\/v1\/admin\/orgs\/([^/]+)\/credits\/topup\/?$/.exec(path);
      if (adminTopup && req.method === "POST") {
        if (!adminAuthorized(req, env)) {
          return fail("AUTH_REQUIRED", "Operator authorization required.", 401);
        }
        const orgId = decodeURIComponent(adminTopup[1]);
        const body = await readJson(req);
        const amount = amountOf(body.credits);
        if (!amount) return fail("CREDIT_INVALID", "Credits must be positive.", 400);
        const key =
          typeof body.idempotencyKey === "string" && body.idempotencyKey.trim()
            ? body.idempotencyKey.trim().slice(0, 160)
            : `admin:${orgId}:${nowMs()}`;
        const wallet = await service.topUp(orgId, amount, key);
        await audit(env, {
          action: "org.credits.topup",
          orgId,
          target: orgId,
          actor: req.headers.get("x-operator-id") || "operator",
          detail: {
            credits: amount,
            reason: typeof body.reason === "string" ? body.reason.slice(0, 240) : "",
            idempotencyKey: key,
            balance: wallet.balanceCredits,
          },
        });
        return json({ wallet });
      }

      // Agency routes.
      const orgCredits = /^\/v1\/orgs\/([^/]+)\/credits\/?$/.exec(path);
      if (orgCredits && req.method === "GET") {
        const accountId = await deps.verifySession(req, env);
        if (!accountId) return fail("AUTH_REQUIRED", "Sign in to view credits.", 401);
        const orgId = decodeURIComponent(orgCredits[1]);
        await authorizeOrg(tenancyStore, accountId, orgId, "organization.read");
        return json(await service.summary(orgId));
      }

      const workspaceCredits = /^\/v1\/orgs\/([^/]+)\/workspaces\/([^/]+)\/credits\/?$/.exec(
        path,
      );
      if (workspaceCredits && req.method === "GET") {
        const accountId = await deps.verifySession(req, env);
        if (!accountId) return fail("AUTH_REQUIRED", "Sign in to view credits.", 401);
        const orgId = decodeURIComponent(workspaceCredits[1]);
        const workspaceId = decodeURIComponent(workspaceCredits[2]);
        const access = await authorizeOrg(
          tenancyStore,
          accountId,
          orgId,
          "workspace.read",
        );
        const workspace = await tenancyStore.getWorkspace(workspaceId);
        if (!workspace || workspace.orgId !== orgId) {
          return fail("TENANCY_WORKSPACE_NOT_FOUND", "Workspace not found.", 404);
        }
        void access;
        return json(await service.summary(orgId, workspaceId));
      }

      return null;
    } catch (error) {
      if (error instanceof TenancyError) {
        return fail(error.code, error.message, error.status);
      }
      return fail("CREDIT_ERROR", "Something went wrong.", 500);
    }
  };
}

