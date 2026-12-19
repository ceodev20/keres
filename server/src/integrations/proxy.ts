// Managed integrations proxy (ADR-072).
//
// The Keres platform holds ONE Composio project key as a Worker secret. The
// desktop never sees it. Every user-scoped call is rewritten to that user's
// namespace (`keres-<accountId>`): clients can never choose `user_id`, so one
// user cannot list, execute, or delete another user's connected accounts.
//
// Only a strict allowlist of Composio paths is forwarded. Reads are free;
// executions count against the Free monthly allowance (Pro is unlimited).

import type { BackendEntitlement, Env } from "../types.js";
import { bearerToken, fail, json } from "../security.js";
import type { CloudService } from "../cloud/service.js";
import { CloudError } from "../cloud/service.js";
import type { CreditService } from "../billing/credits.js";
import { noteExecution, usageFor } from "./usage.js";

const COMPOSIO_BASE = "https://backend.composio.dev/api/v3.1";
const MAX_BODY_CHARS = 512 * 1024;

export interface IntegrationsContext {
  verifySession: (req: Request, env: Env) => Promise<string | null>;
  entitlement: (env: Env, accountId: string) => Promise<BackendEntitlement | null>;
  cloud: CloudService | null;
  now: () => number;
  fetchImpl?: typeof fetch;
  /** Credit wallet used for managed app actions on Plus/Pro. */
  creditServiceFor: (env: Env) => CreditService;
  orgForAccount: (env: Env, accountId: string) => Promise<string>;
}

function personalWorkspaceId(accountId: string): string {
  return `ws_personal_${accountId.replace(/-/g, "")}`;
}

/** Best-effort provider execution id for idempotent metering. */
function executionIdOf(payload: string): string {
  try {
    const body = JSON.parse(payload) as Record<string, unknown>;
    const data = (body.data && typeof body.data === "object" ? body.data : {}) as Record<
      string,
      unknown
    >;
    const id = body.id ?? body.execution_id ?? body.executionId ?? data.id ?? data.execution_id;
    return typeof id === "string" && id.length > 0 ? id.slice(0, 120) : "";
  } catch {
    return "";
  }
}

const ALLOWED: Array<{ method: string; pattern: RegExp; execute?: boolean }> = [
  { method: "GET", pattern: /^\/toolkits(\?[^#]*)?$/ },
  { method: "GET", pattern: /^\/tools(\?[^#]*)?$/ },
  { method: "GET", pattern: /^\/tools\/[^/?]+$/ },
  { method: "POST", pattern: /^\/tools\/execute\/[^/?]+$/, execute: true },
  { method: "GET", pattern: /^\/auth_configs(\?[^#]*)?$/ },
  { method: "POST", pattern: /^\/auth_configs$/ },
  { method: "GET", pattern: /^\/toolkits\/[^/?]+$/ },
  { method: "GET", pattern: /^\/connected_accounts(\?[^#]*)?$/ },
  { method: "POST", pattern: /^\/connected_accounts$/ },
  { method: "POST", pattern: /^\/connected_accounts\/link$/ },
  { method: "DELETE", pattern: /^\/connected_accounts\/[^/?]+$/ },
  { method: "PATCH", pattern: /^\/connected_accounts\/[^/?]+\/status$/ },
  { method: "POST", pattern: /^\/connected_accounts\/[^/?]+\/revoke$/ },
  { method: "POST", pattern: /^\/files\/upload\/request$/ },
];

export async function handleIntegrationsRequest(
  ctx: IntegrationsContext,
  req: Request,
  env: Env,
  path: string,
): Promise<Response | null> {
  if (!path.startsWith("/v1/integrations")) return null;
  try {
    if (req.method === "GET" && path === "/v1/integrations/status") {
      const accountId = await accountFor(ctx, req, env);
      const entitlement = await ctx.entitlement(env, accountId);
      const usage = await usageFor(env, accountId, entitlement?.plan, ctx.now());
      return json({ configured: Boolean(env.COMPOSIO_API_KEY), mode: "managed", usage });
    }
    if (req.method === "GET" && path === "/v1/integrations/usage") {
      const accountId = await accountFor(ctx, req, env);
      const entitlement = await ctx.entitlement(env, accountId);
      return json(await usageFor(env, accountId, entitlement?.plan, ctx.now()));
    }
    if (req.method === "POST" && path === "/v1/integrations/call") {
      return await handleCall(ctx, req, env);
    }
    return null;
  } catch (error) {
    if (error instanceof CloudError) {
      return fail(error.code, error.message, error.status);
    }
    return fail("INTEGRATION_PROXY_FAILED", "The integration service failed.", 502);
  }
}

async function accountFor(ctx: IntegrationsContext, req: Request, env: Env): Promise<string> {
  const token = bearerToken(req);
  if (!token) throw new CloudError("AUTH_FORBIDDEN", "Sign in required.", 401);

  // Cloud runner: machine token + job token. Delivery executes under the
  // account that owns the job, never a client-supplied id.
  const jobId = req.headers.get("x-keres-job-id");
  const jobToken = req.headers.get("x-keres-job-token");
  if (jobId && jobToken && ctx.cloud) {
    const machine = await ctx.cloud.authenticateMachine(token);
    await ctx.cloud.verifyJobToken(machine, jobId, jobToken);
    return machine.accountId;
  }

  const accountId = await ctx.verifySession(req, env);
  if (!accountId) throw new CloudError("AUTH_FORBIDDEN", "Sign in required.", 401);
  return accountId;
}

interface CallBody {
  method: string;
  path: string;
  body?: unknown;
}

interface CachedAuthConfig {
  composio_auth_config_id: string;
  toolkit: string;
  auth_scheme: string;
  name: string;
  managed: boolean;
  status: string;
}

function supabaseAuth(env: Env): { url: string; key: string } | null {
  const url = env.SUPABASE_URL?.trim().replace(/\/$/, "");
  const key = env.SUPABASE_SERVICE_ROLE_KEY?.trim();
  return url && key ? { url, key } : null;
}

function authConfigEnvironment(env: Env): string {
  return env.KERES_ENVIRONMENT === "staging" ? "staging" : "production";
}

async function cachedAuthConfig(
  env: Env,
  toolkit: string,
): Promise<CachedAuthConfig | null> {
  const db = supabaseAuth(env);
  if (!db) return null;
  const res = await fetch(
    `${db.url}/rest/v1/keres_connector_auth_configs?environment=eq.${encodeURIComponent(authConfigEnvironment(env))}` +
      `&toolkit=eq.${encodeURIComponent(toolkit)}&status=eq.ENABLED&select=composio_auth_config_id,toolkit,auth_scheme,name,managed,status` +
      `&order=last_used_at.desc&limit=1`,
    { headers: { apikey: db.key, authorization: `Bearer ${db.key}` } },
  );
  if (!res.ok) return null;
  const rows = (await res.json()) as CachedAuthConfig[];
  return rows[0] ?? null;
}

async function rememberAuthConfig(
  env: Env,
  toolkit: string,
  payload: unknown,
): Promise<void> {
  const db = supabaseAuth(env);
  if (!db) return;
  const root = payload && typeof payload === "object" ? (payload as Record<string, unknown>) : {};
  const config = (root.auth_config && typeof root.auth_config === "object"
    ? root.auth_config
    : {}) as Record<string, unknown>;
  const id = typeof config.id === "string" ? config.id : "";
  if (!id) return;
  const authScheme =
    typeof config.auth_scheme === "string"
      ? config.auth_scheme
      : typeof config.authScheme === "string"
        ? config.authScheme
        : "";
  const name = typeof config.name === "string" ? config.name : "";
  const managed =
    config.is_composio_managed === true || config.isComposioManaged === true;
  const now = new Date().toISOString();
  await fetch(
    `${db.url}/rest/v1/keres_connector_auth_configs?on_conflict=environment,toolkit,auth_scheme`,
    {
      method: "POST",
      headers: {
        apikey: db.key,
        authorization: `Bearer ${db.key}`,
        "content-type": "application/json",
        prefer: "resolution=merge-duplicates,return=minimal",
      },
      body: JSON.stringify({
        id: `${authConfigEnvironment(env)}:${toolkit}:${authScheme || "managed"}`,
        environment: authConfigEnvironment(env),
        toolkit,
        auth_scheme: authScheme,
        composio_auth_config_id: id,
        name,
        managed,
        status: "ENABLED",
        last_used_at: now,
      }),
    },
  );
}

function authConfigResponse(cached: CachedAuthConfig): Response {
  return json({
    toolkit: { slug: cached.toolkit },
    auth_config: {
      id: cached.composio_auth_config_id,
      name: cached.name,
      auth_scheme: cached.auth_scheme,
      is_composio_managed: cached.managed,
      status: cached.status,
    },
  });
}
async function handleCall(ctx: IntegrationsContext, req: Request, env: Env): Promise<Response> {
  const key = env.COMPOSIO_API_KEY?.trim();
  if (!key) {
    return fail(
      "INTEGRATION_NOT_CONFIGURED",
      "Managed app integrations are not configured on this deployment.",
      503,
    );
  }

  const text = await req.text();
  if (text.length > MAX_BODY_CHARS) {
    return fail("INTEGRATION_REQUEST_TOO_LARGE", "The integration request is too large.", 413);
  }
  let parsed: CallBody;
  try {
    parsed = JSON.parse(text) as CallBody;
  } catch {
    return fail("INTEGRATION_INVALID_REQUEST", "The integration request is invalid.", 400);
  }
  const method = String(parsed.method ?? "GET").toUpperCase();
  const rawPath = String(parsed.path ?? "");
  if (!rawPath.startsWith("/") || rawPath.includes("..")) {
    return fail("INTEGRATION_INVALID_REQUEST", "The integration path is invalid.", 400);
  }
  const rule = ALLOWED.find((entry) => entry.method === method && entry.pattern.test(rawPath));
  if (!rule) {
    return fail("INTEGRATION_PATH_DENIED", "That integration operation is not allowed.", 403);
  }

  const accountId = await accountFor(ctx, req, env);
  const entitlement = await ctx.entitlement(env, accountId);
  const namespace = `keres-${accountId}`;
  const doFetch = ctx.fetchImpl ?? fetch;

  let path = rawPath;
  // GET calls carry no body; `null` from JSON means "no body", not a literal.
  let body: unknown = parsed.body ?? undefined;

  // --- identity rewriting: the caller can never pick another user ---------
  if (method === "GET" && path.startsWith("/connected_accounts")) {
    path = `/connected_accounts?user_ids=${encodeURIComponent(namespace)}`;
  } else if (method === "POST" && path === "/connected_accounts") {
    const record = (body && typeof body === "object" ? body : {}) as Record<string, unknown>;
    const connection = (
      record.connection && typeof record.connection === "object" ? record.connection : {}
    ) as Record<string, unknown>;
    record.user_id = namespace;
    record.connection = { ...connection, user_id: namespace };
    body = record;
  } else if (method === "POST" && path === "/connected_accounts/link") {
    const record = (body && typeof body === "object" ? body : {}) as Record<string, unknown>;
    body = { ...record, user_id: namespace };
  } else if (method === "POST" && path.startsWith("/tools/execute/")) {
    const record = (body && typeof body === "object" ? body : {}) as Record<string, unknown>;
    const pinned =
      typeof record.connected_account_id === "string" ? record.connected_account_id : "";
    if (pinned) {
      if (!(await ownsAccount(doFetch, key, namespace, pinned))) {
        return fail("INTEGRATION_ACCOUNT_NOT_FOUND", "That connection was not found.", 404);
      }
      body = { ...record, user_id: namespace };
    } else {
      body = { ...record, user_id: namespace };
    }
  } else {
    const account = accountIdInPath(path);
    if (account && !(await ownsAccount(doFetch, key, namespace, account))) {
      return fail("INTEGRATION_ACCOUNT_NOT_FOUND", "That connection was not found.", 404);
    }
  }

  // --- allowance ----------------------------------------------------------
  if (rule.execute) {
    const usage = await usageFor(env, accountId, entitlement?.plan, ctx.now());
    if (usage.quota !== null && usage.used >= usage.quota) {
      return fail(
        "INTEGRATION_QUOTA_EXHAUSTED",
        "This month's free app actions are used up. Upgrade to Plus or Pro, or connect your own Composio key.",
        402,
      );
    }
  }

  let authConfigToolkit = "";
  if (method === "POST" && path === "/auth_configs" && body && typeof body === "object") {
    const record = body as Record<string, unknown>;
    const toolkit = record.toolkit;
    if (typeof toolkit === "string") authConfigToolkit = toolkit.trim().toLowerCase();
    else if (toolkit && typeof toolkit === "object") {
      const slug = (toolkit as Record<string, unknown>).slug;
      if (typeof slug === "string") authConfigToolkit = slug.trim().toLowerCase();
    }
  }
  if (authConfigToolkit) {
    const cached = await cachedAuthConfig(env, authConfigToolkit);
    if (cached) return authConfigResponse(cached);
  }

  const init: RequestInit = {
    method,
    headers: { "x-api-key": key, accept: "application/json" },
  };
  if (body !== undefined) {
    init.headers = { ...init.headers, "content-type": "application/json" };
    init.body = JSON.stringify(body);
  }

  const upstream = await doFetch(`${COMPOSIO_BASE}${path}`, init);
  const payload = await upstream.text();

  if (upstream.ok && rule.execute) {
    await noteExecution(env, accountId, ctx.now());
    const plan = entitlement?.plan ?? "free";
    if (env.CLOUD_CREDITS_ENFORCED === "1" && plan !== "free") {
      try {
        const orgId = await ctx.orgForAccount(env, accountId);
        const runId = `action:${accountId}:${executionIdOf(payload) || ctx.now()}`;
        await ctx
          .creditServiceFor(env)
          .chargeUsage(orgId, personalWorkspaceId(accountId), runId, [
            { kind: "tool", quantity: 1 },
          ]);
      } catch {
        // Metering failures never break a successful provider response.
      }
    }
  }
  if (upstream.ok && method === "POST" && path === "/auth_configs" && authConfigToolkit) {
    try {
      await rememberAuthConfig(env, authConfigToolkit, JSON.parse(payload || "{}"));
    } catch {
      // Cache write must never block the successful provider response.
    }
  }
  if (!upstream.ok) {
    return new Response(payload || JSON.stringify({ error: "provider_error" }), {
      status: upstream.status,
      headers: { "content-type": upstream.headers.get("content-type") ?? "application/json" },
    });
  }
  return new Response(payload || "{}", {
    status: 200,
    headers: { "content-type": "application/json" },
  });
}

function accountIdInPath(path: string): string | null {
  const match = /^\/connected_accounts\/([^/?]+)(\/(status|revoke))?$/.exec(path);
  return match ? decodeURIComponent(match[1]) : null;
}

async function ownsAccount(
  doFetch: typeof fetch,
  key: string,
  namespace: string,
  accountId: string,
): Promise<boolean> {
  const res = await doFetch(
    `${COMPOSIO_BASE}/connected_accounts?user_ids=${encodeURIComponent(namespace)}`,
    { headers: { "x-api-key": key, accept: "application/json" } },
  );
  if (!res.ok) return false;
  const body = (await res.json()) as { items?: unknown; data?: unknown };
  const items = Array.isArray(body.items) ? body.items : Array.isArray(body.data) ? body.data : [];
  return items.some((item) => {
    const record = item as { id?: unknown };
    return String(record.id ?? "") === accountId;
  });
}




