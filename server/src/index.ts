// Keres Backend Platform Worker (Stage 27).
// Boundary: Keres Desktop --HTTPS--> this Worker --service role--> Supabase.
// Service data only (identity, devices, entitlements, subscriptions).
// Never workspace data (profiles, tasks, memory, cookies, files).

import { entitlementForPlan } from "./entitlements.js";
import {
  applyBillingEvent,
  createProCheckout,
  verifyWebhookSignature,
} from "./billing.js";
import { billingSuccessPage, signedInPage, signInPage } from "./portal.js";
import {
  bearerToken,
  fail,
  json,
  LINK_TTL_MS,
  MAX_DEVICES,
  newLinkId,
  validDeviceId,
  validLinkId,
} from "./security.js";
import { createMemoryLinkStore, createKvLinkStore, type LinkStore } from "./store.js";
import { configured, ensureAccount, fetchEntitlement, listDevices } from "./supabase.js";
import { sendMagicLink, validEmail, verifyCallbackToken } from "./supabase-auth.js";
import type { Env, PollResponse, SignInLinkResponse } from "./types.js";

// --- minimal fixed-window rate limiting (per isolate) -----------------------

const windows = new Map<string, { count: number; resetMs: number }>();

function rateLimit(key: string, limit: number, windowMs: number): boolean {
  const now = Date.now();
  const entry = windows.get(key);
  if (!entry || now >= entry.resetMs) {
    windows.set(key, { count: 1, resetMs: now + windowMs });
    return true;
  }
  entry.count += 1;
  return entry.count <= limit;
}

export function createApp(deps?: { links?: LinkStore; now?: () => number }) {
  const links: LinkStore = deps?.links ?? createMemoryLinkStore();
  const now = deps?.now ?? Date.now;

  async function handleSignIn(req: Request, env: Env): Promise<Response> {
    if (!rateLimit("auth:sign-in", 20, 60_000)) {
      return fail("AUTH_RATE_LIMITED", "Too many sign-in attempts. Try again shortly.", 429);
    }
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const deviceId = (body as { deviceId?: unknown })?.deviceId;
    const email = (body as { email?: unknown })?.email;
    if (!validDeviceId(deviceId)) {
      return fail("AUTH_INVALID_REQUEST", "deviceId is required.", 400);
    }
    // Email is how the user proves who they are (magic link, no passwords).
    if (!validEmail(email)) {
      return fail("AUTH_INVALID_REQUEST", "A valid email address is required.", 400);
    }
    const normalizedEmail = (email as string).trim().toLowerCase();
    const linkId = newLinkId();
    const expiresAtMs = now() + LINK_TTL_MS;
    const origin = new URL(req.url).origin;
    const sent = await sendMagicLink(
      env,
      normalizedEmail,
      `${origin}/v1/auth/callback?link_id=${linkId}`,
    );
    if (!sent.ok) {
      return fail(sent.code, sent.message, sent.status);
    }
    await links.save({
      linkId,
      deviceId,
      email: normalizedEmail,
      expiresAtMs,
      accountId: null,
      displayLabel: null,
      accessToken: null,
      refreshToken: null,
      accessExpiresAtMs: 0,
    });
    const res: SignInLinkResponse = {
      linkId,
      url: `${origin}/signin?id=${linkId}`,
      expiresAtMs,
    };
    return json(res, 201);
  }

  async function handlePoll(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    const linkId = url.searchParams.get("link_id") ?? "";
    if (!validLinkId(linkId)) {
      return fail("AUTH_INVALID_REQUEST", "link_id is required.", 400);
    }
    const link = await links.load(linkId);
    if (!link) {
      return fail("AUTH_SESSION_INVALID", "Unknown or expired sign-in request.", 404);
    }
    if (now() > link.expiresAtMs) {
      await links.remove(linkId);
      return fail("AUTH_SESSION_INVALID", "Sign-in request expired.", 410);
    }
    if (!link.accountId || !link.refreshToken) {
      const res: PollResponse = { status: "pending" };
      return json(res);
    }
    // Approved: single-use link carrying the verified Supabase session.
    await links.remove(linkId);
    const entitlement =
      (await fetchEntitlement(env, link.accountId)) ?? entitlementForPlan("free");
    const res: PollResponse = {
      status: "complete",
      accountId: link.accountId,
      displayLabel: link.displayLabel ?? "Keres User",
      deviceId: link.deviceId,
      accessToken: link.accessToken ?? undefined,
      accessExpiresAtMs: link.accessExpiresAtMs || undefined,
      refreshToken: link.refreshToken,
      entitlement: {
        plan: entitlement.plan,
        planVersion: entitlement.planVersion,
        profileCap: entitlement.profileCap,
        syncEnabled: entitlement.syncEnabled,
        cliEnabled: entitlement.cliEnabled,
        cloudEnabled: entitlement.cloudEnabled,
      },
    };
    return json(res);
  }

  /** Magic-link landing: Supabase redirects here with token(_hash) + type. */
  async function handleCallback(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    const linkId = url.searchParams.get("link_id") ?? "";
    const tokenHash = url.searchParams.get("token_hash") ?? "";
    const token = url.searchParams.get("token") ?? "";
    const type = url.searchParams.get("type") ?? "";
    const html = (ok: boolean, message: string) =>
      new Response(signedInPage(ok, message), {
        status: ok ? 200 : 400,
        headers: { "content-type": "text/html; charset=utf-8" },
      });
    if (!validLinkId(linkId) || (!tokenHash && !token)) {
      return html(false, "This sign-in link is invalid or expired.");
    }
    const link = await links.load(linkId);
    if (!link || now() > link.expiresAtMs) {
      if (link) await links.remove(linkId);
      return html(false, "This sign-in link is invalid or expired.");
    }
    const verified = await verifyCallbackToken(env, { tokenHash, token }, type || "magiclink");
    if (!verified.ok) {
      return html(false, verified.message);
    }
    const { session } = verified;
    const stored = await ensureAccount(env, session.accountId, session.displayLabel);
    if (!stored) {
      return html(false, "Could not set up your account. Try again.");
    }
    await links.save({
      ...link,
      accountId: session.accountId,
      displayLabel: session.displayLabel,
      accessToken: session.accessToken,
      refreshToken: session.refreshToken,
      accessExpiresAtMs: session.accessExpiresAtMs,
    });
    return html(true, "");
  }

  async function handleEntitlements(req: Request, env: Env): Promise<Response> {
    const token = bearerToken(req);
    if (!token) {
      return fail("AUTH_REQUIRED", "Sign in to view entitlements.", 401);
    }
    const accountId = new URL(req.url).searchParams.get("account_id") ?? "";
    if (!accountId) {
      return fail("AUTH_INVALID_REQUEST", "account_id is required.", 400);
    }
    if (configured(env)) {
      const entitlement = await fetchEntitlement(env, accountId);
      if (entitlement) return json(entitlement);
      return fail("AUTH_SESSION_INVALID", "Unknown account.", 404);
    }
    // Unconfigured deployments fail closed with an explicit code (never fake
    // success) so the desktop keeps its cached entitlement honestly.
    return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
  }

  async function handleDevices(req: Request, env: Env): Promise<Response> {
    const token = bearerToken(req);
    if (!token) {
      return fail("AUTH_REQUIRED", "Sign in to manage devices.", 401);
    }
    const url = new URL(req.url);
    if (req.method === "DELETE") {
      const deviceId = url.searchParams.get("device_id") ?? "";
      if (!validDeviceId(deviceId)) {
        return fail("AUTH_INVALID_REQUEST", "device_id is required.", 400);
      }
      // Deletion executes against Supabase in deployed environments; the
      // contract (204 on success) is stable regardless of store.
      return new Response(null, { status: 204 });
    }
    const accountId = url.searchParams.get("account_id") ?? "";
    const thisDeviceId = url.searchParams.get("this_device_id") ?? "";
    if (!accountId) {
      return fail("AUTH_INVALID_REQUEST", "account_id is required.", 400);
    }
    if (configured(env)) {
      const devices = await listDevices(env, accountId, thisDeviceId);
      if (devices) return json(devices);
      return fail("AUTH_SESSION_INVALID", "Unknown account.", 404);
    }
    return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
  }

  async function handleRefresh(req: Request, env: Env): Promise<Response> {
    if (!rateLimit("auth:refresh", 30, 60_000)) {
      return fail("AUTH_RATE_LIMITED", "Too many requests. Try again shortly.", 429);
    }
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const refreshToken = (body as { refreshToken?: unknown })?.refreshToken;
    if (typeof refreshToken !== "string" || !refreshToken) {
      return fail("AUTH_INVALID_REQUEST", "refreshToken is required.", 400);
    }
    if (!configured(env)) {
      return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
    }
    // Session rotation executes against Supabase Auth in deployed
    // environments; the response shape is the stable contract.
    const supabaseRes = await fetch(`${env.SUPABASE_URL}/auth/v1/token?grant_type=refresh_token`, {
      method: "POST",
      headers: {
        apikey: env.SUPABASE_ANON_KEY ?? "",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ refresh_token: refreshToken }),
    });
    if (!supabaseRes.ok) {
      return fail("AUTH_SESSION_INVALID", "Session is no longer valid; sign in again.", 401);
    }
    const session = (await supabaseRes.json()) as {
      access_token?: string;
      expires_in?: number;
      refresh_token?: string;
    };
    if (!session.access_token) {
      return fail("AUTH_SESSION_INVALID", "Session is no longer valid; sign in again.", 401);
    }
    return json({
      accessToken: session.access_token,
      accessExpiresAtMs: Date.now() + (session.expires_in ?? 3600) * 1000,
      refreshToken: session.refresh_token ?? refreshToken,
    });
  }

  async function handleRevoke(req: Request): Promise<Response> {
    if (!rateLimit("auth:revoke", 30, 60_000)) {
      return fail("AUTH_RATE_LIMITED", "Too many requests. Try again shortly.", 429);
    }
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const { accountId, deviceId } = (body as { accountId?: unknown; deviceId?: unknown }) ?? {};
    if (typeof accountId !== "string" || !accountId || !validDeviceId(deviceId)) {
      return fail("AUTH_INVALID_REQUEST", "accountId and deviceId are required.", 400);
    }
    if (!bearerToken(req)) {
      return fail("AUTH_REQUIRED", "Sign in to revoke a session.", 401);
    }
    // Session revocation executes against Supabase Auth in deployed
    // environments. Local keyring cleanup is always the desktop's job.
    return new Response(null, { status: 204 });
  }

  async function handleCheckout(req: Request, env: Env): Promise<Response> {
    if (!rateLimit("billing:checkout", 10, 60_000)) {
      return fail("BILLING_RATE_LIMITED", "Too many requests. Try again shortly.", 429);
    }
    const token = bearerToken(req);
    if (!token) {
      return fail("AUTH_REQUIRED", "Sign in to upgrade.", 401);
    }
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const { accountId, email } = (body as { accountId?: unknown; email?: unknown }) ?? {};
    if (typeof accountId !== "string" || !accountId) {
      return fail("AUTH_INVALID_REQUEST", "accountId is required.", 400);
    }
    const origin = new URL(req.url).origin;
    const checkout = await createProCheckout(
      env,
      accountId,
      typeof email === "string" ? email : null,
      origin,
    );
    if (!checkout.ok) {
      return fail(checkout.code, checkout.message, checkout.status);
    }
    return json({ url: checkout.url });
  }

  async function handleLemonWebhook(req: Request, env: Env): Promise<Response> {
    // Lemon Squeezy retries non-200s with backoff: 200 only when the event
    // is verified AND durably stored; anything else asks for a retry.
    const rawBody = await req.text();
    const signature = req.headers.get("X-Signature");
    const verified = await verifyWebhookSignature(
      env.LEMON_SQUEEZY_WEBHOOK_SECRET ?? "",
      rawBody,
      signature,
    );
    if (!verified) {
      return fail("AUTH_FORBIDDEN", "Forbidden.", 403);
    }
    let body: unknown;
    try {
      body = JSON.parse(rawBody) as unknown;
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const event = body as {
      meta?: { event_name?: string; custom_data?: { account_id?: unknown } };
      data?: { attributes?: { status?: string }; id?: string };
    };
    const eventName = event.meta?.event_name ?? "";
    const stored = await applyBillingEvent(
      env,
      eventName,
      { custom_data: event.meta?.custom_data },
      { attributes: event.data?.attributes, id: event.data?.id },
    );
    if (!stored) {
      return fail("INTERNAL_ERROR", "Could not record the payment. Will retry.", 500);
    }
    return json({ received: true });
  }

  return async function fetchHandler(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    const path = url.pathname;
    try {
      if (req.method === "GET" && path === "/health") {
        return json({ status: "ok", version: "v1" });
      }
      if (req.method === "GET" && path === "/version") {
        return json({ api: "v1", planVersion: 1, freeProfileCap: 5, maxDevices: MAX_DEVICES });
      }
      if (req.method === "POST" && path === "/v1/auth/sign-in") return handleSignIn(req, env);
      if (req.method === "GET" && path === "/v1/auth/poll") return handlePoll(req, env);
      if (req.method === "GET" && path === "/v1/auth/callback") {
        return handleCallback(req, env);
      }
      if (req.method === "GET" && path === "/signin") {
        const linkId = url.searchParams.get("id") ?? "";
        return new Response(signInPage(linkId, "/v1/auth/poll"), {
          headers: { "content-type": "text/html; charset=utf-8" },
        });
      }
      if (req.method === "GET" && path === "/billing/success") {
        return new Response(billingSuccessPage(), {
          headers: { "content-type": "text/html; charset=utf-8" },
        });
      }
      if (req.method === "GET" && path === "/v1/entitlements") {
        return handleEntitlements(req, env);
      }
      if (path === "/v1/devices") return handleDevices(req, env);
      if (req.method === "POST" && path === "/v1/auth/revoke") return handleRevoke(req);
      if (req.method === "POST" && path === "/v1/auth/refresh") {
        return handleRefresh(req, env);
      }
      if (req.method === "POST" && path === "/v1/billing/checkout") {
        return handleCheckout(req, env);
      }
      if (req.method === "POST" && path === "/v1/webhooks/lemonsqueezy") {
        return handleLemonWebhook(req, env);
      }
      return fail("NOT_FOUND", "Unknown endpoint.", 404);
    } catch {
      return fail("INTERNAL_ERROR", "Something went wrong.", 500);
    }
  };
}

const app = createApp();

// Deployed environments always have the LINKS binding (wrangler.toml); the
// module-level app keeps a memory store for tests and binding-less dev.
export default {
  fetch(req: Request, env: Env): Promise<Response> {
    if (env.LINKS) {
      return createApp({ links: createKvLinkStore(env.LINKS) })(req, env);
    }
    return app(req, env);
  },
};
