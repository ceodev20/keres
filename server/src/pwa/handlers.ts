// Keres Remote HTTP boundary. The PWA is a first-class remote surface, not a
// second runtime: every operation resolves to an account and uses the same
// cloud, files, and schedule services as the Desktop and CLI.

import type { BackendEntitlement, Env } from "../types.js";
import { publicOrigin } from "../cloud/handlers.js";
import { visibleTo, type Broadcast, type BroadcastStore } from "../notifications.js";
import { fail, json, LINK_TTL_MS, newLinkId, validDeviceId } from "../security.js";
import { sendMagicLink, validEmail } from "../supabase-auth.js";
import type { LinkStore } from "../store.js";
import { parseAlertPolicy, onRunStarted, onRunTerminal, clearRunAlerts } from "./alerts.js";
import {
  cancelApproval,
  createApproval,
  decideApproval,
  getApproval,
  listApprovals,
} from "./approvals.js";
import {
  ABSOLUTE_SESSION_TTL_MS,
  MAX_PASSKEY_FAILURES,
  PASSKEY_ITERATIONS,
  PASSKEY_LOCK_MS,
  SESSION_TTL_MS,
  clearSessionCookie,
  derivePasskey,
  hashSessionToken,
  originAllowed,
  passkeySalt,
  randomToken,
  readPwaCookie,
  requestCountry,
  safeEqual,
  sessionCookie,
  validPasskey,
} from "./auth.js";
import { notifyAccount, pushConfigured, validPushEndpoint } from "./push.js";
import {
  accountDisplayLabel,
  createAlert,
  createDevicePasskey,
  createSession,
  clearPastAlerts,
  deletePasskey,
  getAlert,
  getDevicePasskey,
  getPasskey,
  listAlerts,
  listDevicePasskeys,
  listSessions,
  markBroadcastRead,
  readBroadcasts,
  revokeAllSessions,
  revokeDevicePasskey,
  revokePasskeyById,
  pushSubscriptionStatus,
  revokePushByEndpoint,
  revokePushForSession,
  revokeSession,
  revokeSessionsForPasskey,
  savePasskey,
  savePushSubscription,
  setAlertState,
  sessionByHash,
  touchSession,
  updateDevicePasskey,
  updatePasskey,
  type SessionRow,
} from "./store.js";

export interface PwaDeps {
  now: () => number;
  links: LinkStore;
  broadcasts: (env: Env) => BroadcastStore;
  verifyCaller: (env: Env, token: string) => Promise<string | null>;
  entitlement: (env: Env, accountId: string) => Promise<BackendEntitlement | null>;
  /** Organization billing SKU, when billing is configured. */
  planSku?: (env: Env, accountId: string) => Promise<string>;
}

interface AccountContext {
  accountId: string;
  session: SessionRow | null;
}

const authWindows = new Map<string, { count: number; resetMs: number }>();

function limited(key: string, limit: number, windowMs: number): boolean {
  const now = Date.now();
  const entry = authWindows.get(key);
  if (!entry || now >= entry.resetMs) {
    authWindows.set(key, { count: 1, resetMs: now + windowMs });
    return true;
  }
  entry.count += 1;
  return entry.count <= limit;
}

async function readJson(req: Request): Promise<Record<string, unknown>> {
  try {
    const body = await req.json();
    if (!body || typeof body !== "object") throw new Error("not object");
    return body as Record<string, unknown>;
  } catch {
    throw new Error("Request body must be JSON.");
  }
}

function text(value: unknown, max: number): string {
  return typeof value === "string" ? value.trim().slice(0, max) : "";
}

function msToIso(ms: number): string {
  return new Date(ms).toISOString();
}

async function sessionContext(
  req: Request,
  env: Env,
  deps: PwaDeps,
): Promise<AccountContext | null> {
  const token = readPwaCookie(req, env);
  if (!token) return null;
  const hash = await hashSessionToken(env, token);
  const session = await sessionByHash(env, hash);
  if (!session) return null;
  const now = deps.now();
  if (
    session.revokedAt ||
    Date.parse(session.expiresAt) <= now ||
    Date.parse(session.absoluteExpiresAt) <= now
  ) {
    await revokeSession(env, session.accountId, session.sessionId);
    return null;
  }
  const lastSeen = Date.parse(session.lastSeenAt);
  if (!Number.isFinite(lastSeen) || now - lastSeen > 5 * 60_000) {
    const nextExpiry = Math.min(Date.parse(session.absoluteExpiresAt), now + SESSION_TTL_MS);
    await touchSession(env, session.sessionId, msToIso(nextExpiry), msToIso(now));
  }
  return { accountId: session.accountId, session };
}

async function accountContext(
  req: Request,
  env: Env,
  deps: PwaDeps,
  allowBearer = false,
): Promise<AccountContext | null> {
  const session = await sessionContext(req, env, deps);
  if (session) return session;
  if (!allowBearer) return null;
  const header = req.headers.get("authorization") ?? "";
  const [scheme, token] = header.split(" ", 2);
  if (scheme !== "Bearer" || !token) return null;
  const accountId = await deps.verifyCaller(env, token);
  return accountId ? { accountId, session: null } : null;
}

async function bearerAccount(req: Request, env: Env, deps: PwaDeps): Promise<string | null> {
  const header = req.headers.get("authorization") ?? "";
  const [scheme, token] = header.split(" ", 2);
  if (scheme !== "Bearer" || !token) return null;
  return deps.verifyCaller(env, token);
}

function newDevicePasskey(
  accountId: string,
  label: string,
): {
  row: import("./store.js").DevicePasskeyRow;
  secret: string;
} {
  const id = `pk_${randomToken(9)}`;
  const secret = randomToken(24);
  const now = new Date().toISOString();
  return {
    secret: `kp_${id}.${secret}`,
    row: {
      id,
      accountId,
      label: label.slice(0, 80) || "Keres Remote device",
      saltB64: passkeySalt(),
      hashB64: "",
      iterations: PASSKEY_ITERATIONS,
      deviceId: "",
      deviceName: "",
      status: "active",
      failedAttempts: 0,
      lockedUntil: null,
      createdAt: now,
      lastUsedAt: null,
      revokedAt: null,
    },
  };
}
function requireOrigin(req: Request, env: Env): Response | null {
  return originAllowed(req, env) ? null : fail("AUTH_FORBIDDEN", "Origin not allowed.", 403);
}

function publicSession(row: SessionRow, current: string) {
  return {
    sessionId: row.sessionId,
    deviceId: row.deviceId,
    deviceName: row.deviceName || "Keres Remote",
    platform: row.platform,
    browser: row.browser,
    country: row.country,
    createdAt: row.createdAt,
    lastSeenAt: row.lastSeenAt,
    expiresAt: row.expiresAt,
    current: row.sessionId === current,
  };
}

function broadcastItem(item: Broadcast, read: boolean) {
  return {
    id: item.id,
    kind: "admin",
    severity: item.priority === "high" ? "critical" : "info",
    priority: item.priority,
    title: item.title,
    body: item.body,
    link: item.link,
    createdAtMs: item.createdAtMs,
    read,
  };
}

export async function pwaAccountId(req: Request, env: Env, deps: PwaDeps): Promise<string | null> {
  const ctx = await sessionContext(req, env, deps);
  return ctx?.accountId ?? null;
}

export function createPwaGateway(deps: PwaDeps) {
  return async function handlePwaRequest(
    req: Request,
    env: Env,
    path: string,
    url: URL,
  ): Promise<Response | null> {
    if (!path.startsWith("/v1/pwa")) return null;

    const bearer = (req.headers.get("authorization") ?? "").startsWith("Bearer ");
    if (!bearer && req.method !== "GET" && req.method !== "HEAD") {
      const needOrigin = requireOrigin(req, env);
      if (needOrigin) return needOrigin;
    }

    if (
      path === "/v1/pwa/auth/start" ||
      path === "/v1/pwa/auth/poll" ||
      path === "/v1/pwa/auth/unlock"
    ) {
      return fail(
        "PWA_PASSKEY_REQUIRED",
        "Use a device passkey generated in Keres Desktop  -  Settings  -  Remote access.",
        410,
      );
    }

    if (req.method === "POST" && path === "/v1/pwa/auth/passkey") {
      if (!limited("pwa:passkey-login", 20, 60_000)) {
        return fail("AUTH_RATE_LIMITED", "Too many sign-in attempts. Try again shortly.", 429);
      }
      let body: Record<string, unknown>;
      try {
        body = await readJson(req);
      } catch (error) {
        return fail("AUTH_INVALID_REQUEST", (error as Error).message, 400);
      }
      const raw = text(body.passkey, 240);
      const match = /^kp_(pk_[A-Za-z0-9_-]+)\.([A-Za-z0-9_-]+)$/.exec(raw);
      if (!match) {
        return fail("AUTH_FORBIDDEN", "That device passkey is not valid.", 403);
      }
      const id = match[1];
      const secret = match[2];
      const record = await getDevicePasskey(env, id);
      if (!record || record.status !== "active") {
        return fail("AUTH_FORBIDDEN", "That device passkey is no longer active.", 403);
      }
      const now = deps.now();
      if (record.lockedUntil && Date.parse(record.lockedUntil) > now) {
        return fail("AUTH_RATE_LIMITED", "Too many attempts. Try again in a few minutes.", 429);
      }
      const candidate = await derivePasskey(secret, record.saltB64, record.iterations);
      if (!safeEqual(candidate, record.hashB64)) {
        const failures = record.failedAttempts + 1;
        await updateDevicePasskey(env, id, {
          failed_attempts: failures,
          locked_until: failures >= MAX_PASSKEY_FAILURES ? msToIso(now + PASSKEY_LOCK_MS) : null,
        });
        return fail(
          failures >= MAX_PASSKEY_FAILURES ? "AUTH_RATE_LIMITED" : "AUTH_FORBIDDEN",
          failures >= MAX_PASSKEY_FAILURES
            ? "Too many attempts. Try again in 15 minutes."
            : "That device passkey is not valid.",
          failures >= MAX_PASSKEY_FAILURES ? 429 : 403,
        );
      }
      const deviceId = validDeviceId(body.deviceId) ? body.deviceId : `pwa_${randomToken(9)}`;
      if (record.deviceId && record.deviceId !== deviceId) {
        return fail(
          "PASSKEY_ALREADY_BOUND",
          "This passkey is already connected to another device. Generate a new passkey in Desktop.",
          409,
        );
      }
      if (!record.deviceId) {
        await updateDevicePasskey(env, id, {
          device_id: deviceId,
          device_name: text(body.deviceName, 120) || "Keres Remote",
        });
      }
      await updateDevicePasskey(env, id, {
        failed_attempts: 0,
        locked_until: null,
        last_used_at: msToIso(now),
      });
      const token = randomToken(32);
      const sessionId = `ps_${randomToken(12)}`;
      const row: SessionRow = {
        sessionId,
        sessionHash: await hashSessionToken(env, token),
        accountId: record.accountId,
        deviceId,
        deviceName: text(body.deviceName, 120) || record.deviceName || "Keres Remote",
        platform: text(body.platform, 80) || "web",
        browser: req.headers.get("user-agent")?.slice(0, 300) ?? "",
        country: requestCountry(req),
        passkeyVersion: 1,
        passkeyId: record.id,
        createdAt: msToIso(now),
        lastSeenAt: msToIso(now),
        expiresAt: msToIso(now + SESSION_TTL_MS),
        absoluteExpiresAt: msToIso(now + ABSOLUTE_SESSION_TTL_MS),
        revokedAt: null,
      };
      if (!(await createSession(env, row))) {
        return fail("AUTH_SESSION_INVALID", "Could not create the remote session.", 502);
      }
      const entitlement = (await deps.entitlement(env, record.accountId)) ?? null;
      const displayLabel = await accountDisplayLabel(env, record.accountId);
      return new Response(
        JSON.stringify({
          accountId: record.accountId,
          displayLabel,
          deviceId,
          entitlement,
          passkeyConfigured: true,
        }),
        {
          status: 200,
          headers: {
            "content-type": "application/json; charset=utf-8",
            "set-cookie": sessionCookie(env, token, SESSION_TTL_MS / 1000),
            "cache-control": "no-store",
          },
        },
      );
    }

    if (req.method === "GET" && path === "/v1/pwa/passkeys") {
      const accountId = await bearerAccount(req, env, deps);
      if (!accountId) return fail("AUTH_REQUIRED", "Sign in to manage passkeys.", 401);
      const passkeys = await listDevicePasskeys(env, accountId);
      return json({
        passkeys: passkeys.map((passkey) => ({
          id: passkey.id,
          label: passkey.label,
          deviceId: passkey.deviceId,
          deviceName: passkey.deviceName,
          createdAt: passkey.createdAt,
          lastUsedAt: passkey.lastUsedAt,
        })),
      });
    }

    if (req.method === "POST" && path === "/v1/pwa/passkeys") {
      const accountId = await bearerAccount(req, env, deps);
      if (!accountId) return fail("AUTH_REQUIRED", "Sign in to create a passkey.", 401);
      let body: Record<string, unknown> = {};
      try {
        body = await readJson(req);
      } catch {
        body = {};
      }
      const created = newDevicePasskey(accountId, text(body.label, 80));
      created.row.hashB64 = await derivePasskey(
        created.secret.split(".")[1],
        created.row.saltB64,
        created.row.iterations,
      );
      if (!(await createDevicePasskey(env, created.row))) {
        return fail("AUTH_SESSION_INVALID", "Could not create the passkey.", 502);
      }
      return json(
        {
          id: created.row.id,
          label: created.row.label,
          passkey: created.secret,
          createdAt: created.row.createdAt,
        },
        201,
      );
    }

    {
      const match = /^\/v1\/pwa\/passkeys\/([^/]+)\/?$/.exec(path);
      if (match && req.method === "DELETE") {
        const accountId = await bearerAccount(req, env, deps);
        if (!accountId) return fail("AUTH_REQUIRED", "Sign in to revoke a passkey.", 401);
        const id = decodeURIComponent(match[1]);
        const revoked = await revokeDevicePasskey(env, accountId, id);
        if (!revoked) return fail("AUTH_INVALID_REQUEST", "Unknown passkey.", 404);
        await revokeSessionsForPasskey(env, id);
        return json({ ok: true });
      }
    }
    if (req.method === "POST" && path === "/v1/pwa/auth/start") {
      if (!limited("pwa:start", 20, 60_000)) {
        return fail("AUTH_RATE_LIMITED", "Too many sign-in attempts. Try again shortly.", 429);
      }
      let body: Record<string, unknown>;
      try {
        body = await readJson(req);
      } catch (error) {
        return fail("AUTH_INVALID_REQUEST", (error as Error).message, 400);
      }
      const email = body.email;
      if (!validEmail(email)) {
        return fail("AUTH_INVALID_REQUEST", "A valid email address is required.", 400);
      }
      const deviceId = validDeviceId(body.deviceId) ? body.deviceId : `pwa_${randomToken(9)}`;
      const linkId = newLinkId();
      const expiresAtMs = deps.now() + LINK_TTL_MS;
      const origin = publicOrigin(req, env);
      const sent = await sendMagicLink(
        env,
        String(email).trim().toLowerCase(),
        `${origin}/v1/auth/callback/${linkId}`,
      );
      if (!sent.ok) return fail(sent.code, sent.message, sent.status);
      await deps.links.save({
        linkId,
        deviceId,
        email: String(email).trim().toLowerCase(),
        expiresAtMs,
        accountId: null,
        displayLabel: null,
        accessToken: null,
        refreshToken: null,
        accessExpiresAtMs: 0,
        name: text(body.deviceName, 120),
        platform: text(body.platform, 80),
        client: "pwa",
        appVersion: text(body.appVersion, 32),
        installId: text(body.installId, 128),
      });
      return json({ linkId, expiresAtMs }, 201);
    }

    if (req.method === "GET" && path === "/v1/pwa/auth/poll") {
      const linkId = url.searchParams.get("link_id") ?? "";
      const link = await deps.links.load(linkId);
      if (!link || link.client !== "pwa") {
        return fail("AUTH_SESSION_INVALID", "Unknown or expired sign-in request.", 404);
      }
      if (deps.now() > link.expiresAtMs) {
        await deps.links.remove(linkId);
        return fail("AUTH_SESSION_INVALID", "Sign-in request expired.", 410);
      }
      if (!link.accountId || !link.refreshToken) {
        return json({ status: "pending" });
      }
      const passkey = await getPasskey(env, link.accountId);
      return json({
        status: "complete",
        accountId: link.accountId,
        displayLabel: link.displayLabel ?? "Keres User",
        passkeyConfigured: Boolean(passkey),
        lockedUntilMs: passkey?.lockedUntil ? Date.parse(passkey.lockedUntil) : 0,
      });
    }

    if (req.method === "POST" && path === "/v1/pwa/auth/unlock") {
      if (!limited("pwa:unlock", 30, 60_000)) {
        return fail("AUTH_RATE_LIMITED", "Too many attempts. Try again shortly.", 429);
      }
      let body: Record<string, unknown>;
      try {
        body = await readJson(req);
      } catch (error) {
        return fail("AUTH_INVALID_REQUEST", (error as Error).message, 400);
      }
      const linkId = text(body.linkId, 128);
      const link = await deps.links.load(linkId);
      if (!link || link.client !== "pwa" || !link.accountId || !link.refreshToken) {
        return fail("AUTH_SESSION_INVALID", "Complete the email sign-in first.", 401);
      }
      if (deps.now() > link.expiresAtMs) {
        await deps.links.remove(linkId);
        return fail("AUTH_SESSION_INVALID", "Sign-in request expired.", 410);
      }
      const passkey = text(body.passkey, 128);
      if (!validPasskey(passkey)) {
        return fail(
          "AUTH_INVALID_REQUEST",
          "The Remote Passkey must be at least 8 characters.",
          400,
        );
      }
      let record = await getPasskey(env, link.accountId);
      const reset = body.reset === true;
      const setup = body.setup === true;
      const now = deps.now();
      if (record?.lockedUntil && Date.parse(record.lockedUntil) > now) {
        return fail(
          "AUTH_RATE_LIMITED",
          "Too many passkey attempts. Try again in a few minutes.",
          429,
        );
      }
      if (!record) {
        if (!setup) {
          return json({ needsSetup: true }, 409);
        }
        record = {
          accountId: link.accountId,
          version: 1,
          saltB64: passkeySalt(),
          hashB64: "",
          iterations: PASSKEY_ITERATIONS,
          failedAttempts: 0,
          lockedUntil: null,
          createdAt: msToIso(now),
          updatedAt: msToIso(now),
          lastUsedAt: null,
        };
        record.hashB64 = await derivePasskey(passkey, record.saltB64, record.iterations);
        await savePasskey(env, record);
      } else if (reset) {
        record = {
          ...record,
          version: record.version + 1,
          saltB64: passkeySalt(),
          hashB64: "",
          iterations: PASSKEY_ITERATIONS,
          failedAttempts: 0,
          lockedUntil: null,
          updatedAt: msToIso(now),
          lastUsedAt: msToIso(now),
        };
        record.hashB64 = await derivePasskey(passkey, record.saltB64, record.iterations);
        await savePasskey(env, record);
        await revokeAllSessions(env, record.accountId);
      } else {
        const candidate = await derivePasskey(passkey, record.saltB64, record.iterations);
        if (!safeEqual(candidate, record.hashB64)) {
          const failures = record.failedAttempts + 1;
          await updatePasskey(env, record.accountId, {
            failed_attempts: failures,
            locked_until: failures >= MAX_PASSKEY_FAILURES ? msToIso(now + PASSKEY_LOCK_MS) : null,
            updated_at: msToIso(now),
          });
          return fail(
            "AUTH_FORBIDDEN",
            failures >= MAX_PASSKEY_FAILURES
              ? "Too many passkey attempts. Try again in 15 minutes."
              : "That passkey is not correct.",
            403,
          );
        }
        await updatePasskey(env, record.accountId, {
          failed_attempts: 0,
          locked_until: null,
          last_used_at: msToIso(now),
          updated_at: msToIso(now),
        });
      }

      const token = randomToken(32);
      const sessionId = `ps_${randomToken(12)}`;
      const expiresAt = Math.min(now + SESSION_TTL_MS, now + ABSOLUTE_SESSION_TTL_MS);
      const row: SessionRow = {
        sessionId,
        sessionHash: await hashSessionToken(env, token),
        accountId: link.accountId,
        deviceId: link.deviceId,
        deviceName: link.name ?? "Keres Remote",
        platform: link.platform ?? "web",
        browser: req.headers.get("user-agent")?.slice(0, 300) ?? "",
        country: requestCountry(req),
        passkeyVersion: record.version,
        passkeyId: "",
        createdAt: msToIso(now),
        lastSeenAt: msToIso(now),
        expiresAt: msToIso(expiresAt),
        absoluteExpiresAt: msToIso(now + ABSOLUTE_SESSION_TTL_MS),
        revokedAt: null,
      };
      if (!(await createSession(env, row))) {
        return fail("AUTH_SESSION_INVALID", "Could not create the remote session.", 502);
      }
      await deps.links.remove(linkId);
      const entitlement = (await deps.entitlement(env, link.accountId)) ?? null;
      return new Response(
        JSON.stringify({
          accountId: link.accountId,
          displayLabel: link.displayLabel ?? "Keres User",
          deviceId: link.deviceId,
          entitlement,
          passkeyConfigured: true,
        }),
        {
          status: 200,
          headers: {
            "content-type": "application/json; charset=utf-8",
            "set-cookie": sessionCookie(env, token, SESSION_TTL_MS / 1000),
            "cache-control": "no-store",
          },
        },
      );
    }

    if (req.method === "GET" && path === "/v1/pwa/session") {
      const ctx = await sessionContext(req, env, deps);
      if (!ctx?.session) return fail("AUTH_REQUIRED", "Sign in to Keres Remote.", 401);
      const [entitlement, displayLabel, planSku] = await Promise.all([
        deps.entitlement(env, ctx.accountId),
        accountDisplayLabel(env, ctx.accountId),
        deps.planSku ? deps.planSku(env, ctx.accountId).catch(() => "") : Promise.resolve(""),
      ]);
      return json({
        accountId: ctx.accountId,
        deviceId: ctx.session.deviceId,
        displayLabel,
        entitlement,
        planSku,
        passkeyConfigured: Boolean(ctx.session.passkeyId),
        session: publicSession(ctx.session, ctx.session.sessionId),
      });
    }

    if (req.method === "POST" && path === "/v1/pwa/logout") {
      const ctx = await sessionContext(req, env, deps);
      if (ctx?.session) {
        await revokeSession(env, ctx.accountId, ctx.session.sessionId);
        await revokePushForSession(env, ctx.session.sessionId);
      }
      return new Response(JSON.stringify({ ok: true }), {
        status: 200,
        headers: {
          "content-type": "application/json; charset=utf-8",
          "set-cookie": clearSessionCookie(env),
          "cache-control": "no-store",
        },
      });
    }

    if (req.method === "GET" && path === "/v1/pwa/devices") {
      const ctx = await accountContext(req, env, deps, true);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to manage devices.", 401);
      const sessions = await listSessions(env, ctx.accountId);
      const current = ctx.session?.sessionId ?? "";
      return json({
        count: sessions.length,
        devices: sessions.map((session) => publicSession(session, current)),
      });
    }

    {
      const match = /^\/v1\/pwa\/devices\/([^/]+)\/?$/.exec(path);
      if (match && req.method === "DELETE") {
        const ctx = await accountContext(req, env, deps, true);
        if (!ctx) return fail("AUTH_REQUIRED", "Sign in to manage devices.", 401);
        const sessionId = decodeURIComponent(match[1]);
        const ok = await revokeSession(env, ctx.accountId, sessionId);
        const target = (await listSessions(env, ctx.accountId)).find(
          (item) => item.sessionId === sessionId,
        );
        if (!ok) return fail("AUTH_INVALID_REQUEST", "Unknown device.", 404);
        await revokePushForSession(env, sessionId);
        if (target?.passkeyId) {
          await revokePasskeyById(env, target.passkeyId);
          await revokeSessionsForPasskey(env, target.passkeyId);
        }
        return json({ ok: true });
      }
    }

    if (req.method === "POST" && path === "/v1/pwa/passkey") {
      const ctx = await accountContext(req, env, deps, true);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to change the passkey.", 401);
      let body: Record<string, unknown>;
      try {
        body = await readJson(req);
      } catch (error) {
        return fail("AUTH_INVALID_REQUEST", (error as Error).message, 400);
      }
      const next = text(body.newPasskey, 128);
      if (!validPasskey(next)) {
        return fail(
          "AUTH_INVALID_REQUEST",
          "The Remote Passkey must be at least 8 characters.",
          400,
        );
      }
      const existing = await getPasskey(env, ctx.accountId);
      if (existing) {
        const current = text(body.currentPasskey, 128);
        const candidate = await derivePasskey(current, existing.saltB64, existing.iterations);
        if (!safeEqual(candidate, existing.hashB64)) {
          return fail("AUTH_FORBIDDEN", "The current passkey is not correct.", 403);
        }
      }
      const now = deps.now();
      const record = {
        accountId: ctx.accountId,
        version: (existing?.version ?? 0) + 1,
        saltB64: passkeySalt(),
        hashB64: "",
        iterations: PASSKEY_ITERATIONS,
        failedAttempts: 0,
        lockedUntil: null,
        createdAt: existing?.createdAt ?? msToIso(now),
        updatedAt: msToIso(now),
        lastUsedAt: msToIso(now),
      };
      record.hashB64 = await derivePasskey(next, record.saltB64, record.iterations);
      if (!(await savePasskey(env, record))) {
        return fail("AUTH_SESSION_INVALID", "Could not save the passkey.", 502);
      }
      await revokeAllSessions(env, ctx.accountId, ctx.session?.sessionId ?? "");
      return json({ ok: true, version: record.version });
    }

    if (req.method === "DELETE" && path === "/v1/pwa/passkey") {
      const ctx = await accountContext(req, env, deps, true);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to reset remote access.", 401);
      await deletePasskey(env, ctx.accountId);
      await revokeAllSessions(env, ctx.accountId);
      return new Response(JSON.stringify({ ok: true }), {
        status: 200,
        headers: {
          "content-type": "application/json; charset=utf-8",
          "set-cookie": clearSessionCookie(env),
          "cache-control": "no-store",
        },
      });
    }

    if (req.method === "GET" && path === "/v1/pwa/push/public-key") {
      return json({ publicKey: env.VAPID_PUBLIC_KEY ?? "", configured: pushConfigured(env) });
    }

    if (req.method === "GET" && path === "/v1/pwa/push/status") {
      const ctx = await sessionContext(req, env, deps);
      if (!ctx?.session) return fail("AUTH_REQUIRED", "Sign in to check notifications.", 401);
      const status = await pushSubscriptionStatus(env, ctx.accountId);
      return json({
        configured: pushConfigured(env),
        active: status.active,
        lastSeenAt: status.lastSeenAt,
      });
    }

    if (req.method === "POST" && path === "/v1/pwa/push/test") {
      const ctx = await sessionContext(req, env, deps);
      if (!ctx?.session) return fail("AUTH_REQUIRED", "Sign in to test notifications.", 401);
      if (!pushConfigured(env)) {
        return fail("PUSH_NOT_CONFIGURED", "Push is not configured on this deployment.", 503);
      }
      const result = await notifyAccount(env, ctx.accountId, {
        data: {
          type: "test",
          title: "Keres Remote notifications are working",
          body: "This is a test alert from Keres Remote.",
          url: "/mobile/alerts",
        },
        options: { ttl: 120, urgency: "normal", topic: "keres-test" },
      });
      if (result.delivered === 0) {
        return fail(
          "PUSH_NOT_DELIVERED",
          "No browser subscription accepted the test alert. Re-enable background alerts on this device.",
          502,
        );
      }
      return json({ ok: true, ...result });
    }

    if (req.method === "POST" && path === "/v1/pwa/push/subscribe") {
      const ctx = await sessionContext(req, env, deps);
      if (!ctx?.session) return fail("AUTH_REQUIRED", "Sign in to enable notifications.", 401);
      let body: Record<string, unknown>;
      try {
        body = await readJson(req);
      } catch (error) {
        return fail("AUTH_INVALID_REQUEST", (error as Error).message, 400);
      }
      const endpoint = text(body.endpoint, 4096);
      const keys = (body.keys ?? {}) as Record<string, unknown>;
      if (!validPushEndpoint(endpoint) || !keys.p256dh || !keys.auth) {
        return fail("AUTH_INVALID_REQUEST", "A complete push subscription is required.", 400);
      }
      const now = deps.now();
      const saved = await savePushSubscription(env, {
        id: `psub_${randomToken(10)}`,
        accountId: ctx.accountId,
        sessionId: ctx.session.sessionId,
        endpoint,
        p256dh: String(keys.p256dh),
        auth: String(keys.auth),
        userAgent: req.headers.get("user-agent")?.slice(0, 300) ?? "",
        country: requestCountry(req),
        createdAt: msToIso(now),
        lastSeenAt: msToIso(now),
        revokedAt: null,
      });
      if (!saved) return fail("AUTH_SESSION_INVALID", "Could not save notifications.", 502);
      return json({ ok: true });
    }

    if (req.method === "DELETE" && path === "/v1/pwa/push/subscribe") {
      const ctx = await sessionContext(req, env, deps);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to manage notifications.", 401);
      let body: Record<string, unknown>;
      try {
        body = await readJson(req);
      } catch (error) {
        return fail("AUTH_INVALID_REQUEST", (error as Error).message, 400);
      }
      await revokePushByEndpoint(env, ctx.accountId, text(body.endpoint, 4096));
      return json({ ok: true });
    }

    if (req.method === "POST" && path === "/v1/pwa/approvals") {
      const ctx = await accountContext(req, env, deps, true);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to request approval.", 401);
      const body = await readJson(req);
      const executionId = String(body.executionId ?? "").trim();
      const tool = String(body.tool ?? "").trim();
      if (!executionId || !tool)
        return fail("AUTH_INVALID_REQUEST", "executionId and tool are required.", 400);
      const row = await createApproval(env, {
        accountId: ctx.accountId,
        workspaceId: String(body.workspaceId ?? ""),
        executionId,
        agentId: String(body.agentId ?? ""),
        tool: tool.slice(0, 200),
        risk: String(body.risk ?? "normal").slice(0, 40),
        reason: String(body.reason ?? "").slice(0, 500),
        preview: String(body.preview ?? "").slice(0, 1200),
        ttlMs: Number(body.ttlMs) || undefined,
      });
      if (!row)
        return fail("APPROVAL_NOT_RECORDED", "The approval request could not be recorded.", 502);
      return json({ approval: { ...row, accountId: undefined } }, 201);
    }
    if (req.method === "GET" && path === "/v1/pwa/approvals") {
      const ctx = await accountContext(req, env, deps, true);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to view approvals.", 401);
      const view = url.searchParams.get("view") === "all" ? "all" : "pending";
      const rows = await listApprovals(
        env,
        ctx.accountId,
        url.searchParams.get("workspaceId") ?? "",
        view,
      );
      return json({ approvals: rows.map((row) => ({ ...row, accountId: undefined })) });
    }
    {
      const match = /^\/v1\/pwa\/approvals\/([^/]+)\/?$/.exec(path);
      if (match && req.method === "GET") {
        const ctx = await accountContext(req, env, deps, true);
        if (!ctx) return fail("AUTH_REQUIRED", "View approval requires sign in.", 401);
        const row = await getApproval(
          env,
          ctx.accountId,
          url.searchParams.get("workspaceId") ?? "",
          decodeURIComponent(match[1]),
        );
        if (!row) return fail("AUTH_INVALID_REQUEST", "Unknown approval.", 404);
        return json({ approval: { ...row, accountId: undefined } });
      }
    }
    {
      const match = /^\/v1\/pwa\/approvals\/([^/]+)\/decision\/?$/.exec(path);
      if (match && req.method === "POST") {
        const ctx = await accountContext(req, env, deps, true);
        if (!ctx) return fail("AUTH_REQUIRED", "Sign in to decide approval.", 401);
        const body = await readJson(req);
        const decision =
          body.decision === "denied" ? "denied" : body.decision === "approved" ? "approved" : "";
        if (!decision)
          return fail("AUTH_INVALID_REQUEST", "decision must be approved or denied.", 400);
        const row = await decideApproval(
          env,
          ctx.accountId,
          url.searchParams.get("workspaceId") ?? "",
          decodeURIComponent(match[1]),
          decision,
          ctx.session?.sessionId ?? "bearer",
        );
        if (!row)
          return fail(
            "APPROVAL_CONFLICT",
            "Approval is expired, already decided, or not found.",
            409,
          );
        return json({ approval: { ...row, accountId: undefined } });
      }
    }
    {
      const match = /^\/v1\/pwa\/approvals\/([^/]+)\/cancel\/?$/.exec(path);
      if (match && req.method === "POST") {
        const ctx = await accountContext(req, env, deps, true);
        if (!ctx) return fail("AUTH_REQUIRED", "Sign in to cancel approval.", 401);
        const row = await cancelApproval(
          env,
          ctx.accountId,
          url.searchParams.get("workspaceId") ?? "",
          decodeURIComponent(match[1]),
        );
        if (!row)
          return fail(
            "APPROVAL_CONFLICT",
            "Approval is expired, already decided, or not found.",
            409,
          );
        return json({ approval: { ...row, accountId: undefined } });
      }
    }
    if (req.method === "GET" && path === "/v1/pwa/alerts") {
      const ctx = await accountContext(req, env, deps, true);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to view alerts.", 401);
      const view = url.searchParams.get("view") === "past" ? "past" : "current";
      const workspaceId = url.searchParams.get("workspaceId") ?? "";
      const [alerts, broadcasts, reads, entitlement] = await Promise.all([
        listAlerts(env, ctx.accountId, workspaceId, view),
        deps.broadcasts(env).list(deps.now()),
        readBroadcasts(env, ctx.accountId),
        deps.entitlement(env, ctx.accountId),
      ]);
      const slice = entitlement?.plan === "pro" || entitlement?.plan === "plus" ? "pro" : "free";
      const visibleBroadcasts = broadcasts.filter(
        (item) =>
          (item.accountIds ?? []).includes(ctx.accountId) ||
          ((item.accountIds ?? []).length === 0 && visibleTo(item, slice)),
      );
      return json({
        alerts: alerts.map((alert) => ({
          ...alert,
          accountId: undefined,
        })),
        broadcasts: visibleBroadcasts.map((item) =>
          broadcastItem(item, reads.has(item.id) || view === "past"),
        ),
      });
    }

    {
      const match = /^\/v1\/pwa\/alerts\/([^/]+)\/(acknowledge|resolve)\/?$/.exec(path);
      if (match && req.method === "POST") {
        const ctx = await accountContext(req, env, deps, true);
        if (!ctx) return fail("AUTH_REQUIRED", "Sign in to manage alerts.", 401);
        const alertId = decodeURIComponent(match[1]);
        const action = match[2];
        const workspaceId = url.searchParams.get("workspaceId") ?? "";
        const current = await getAlert(env, ctx.accountId, workspaceId, alertId);
        if (!current) return fail("AUTH_INVALID_REQUEST", "Unknown alert.", 404);
        const updated = await setAlertState(
          env,
          ctx.accountId,
          workspaceId,
          alertId,
          action === "resolve" ? "resolved" : "acknowledged",
        );
        return json({ alert: updated });
      }
    }

    {
      const match = /^\/v1\/pwa\/alerts\/([^/]+)\/read\/?$/.exec(path);
      if (match && req.method === "POST") {
        const ctx = await accountContext(req, env, deps, true);
        if (!ctx) return fail("AUTH_REQUIRED", "Sign in to manage alerts.", 401);
        await markBroadcastRead(env, ctx.accountId, decodeURIComponent(match[1]));
        return json({ ok: true });
      }
    }

    if (req.method === "POST" && path === "/v1/pwa/alerts/clear-past") {
      const ctx = await accountContext(req, env, deps, true);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to manage alerts.", 401);
      await clearPastAlerts(env, ctx.accountId, url.searchParams.get("workspaceId") ?? "");
      return json({ ok: true });
    }
    {
      const match = /^\/v1\/pwa\/schedules\/([^/]+)\/alerts\/archive-run\/?$/.exec(path);
      if (match && req.method === "POST") {
        const ctx = await accountContext(req, env, deps, true);
        if (!ctx) return fail("AUTH_REQUIRED", "Sign in to manage alerts.", 401);
        const scheduleId = decodeURIComponent(match[1]);
        await clearRunAlerts(env, ctx.accountId, scheduleId);
        return json({ ok: true });
      }
    }

    if (req.method === "POST" && path === "/v1/pwa/notifications") {
      const ctx = await accountContext(req, env, deps, true);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to send Keres alerts.", 401);
      let body: Record<string, unknown>;
      try {
        body = await readJson(req);
      } catch (error) {
        return fail("AUTH_INVALID_REQUEST", (error as Error).message, 400);
      }
      const title = text(body.title, 200);
      const message = text(body.body, 2_000);
      if (!title || !message) {
        return fail("AUTH_INVALID_REQUEST", "Alert title and body are required.", 400);
      }
      const taskId = text(body.taskId, 128);
      const stepSeq = Math.max(0, Number(body.stepSeq) || 0);
      const severity =
        body.severity === "critical" || body.severity === "warning" ? body.severity : "info";
      const dedupeKey =
        text(body.dedupeKey, 160) ||
        `workflow-alert:${ctx.accountId}:${taskId}:${stepSeq}:${title.slice(0, 80)}`;
      const alert = await createAlert(env, {
        accountId: ctx.accountId,
        workspaceId: text(body.workspaceId, 128),
        kind: "workflow_alert",
        severity,
        taskId,
        title,
        body: message,
        deepLink: "/mobile/alerts",
        dedupeKey,
      });
      if (!alert) {
        return fail("ALERT_NOT_RECORDED", "The alert could not be recorded.", 502);
      }
      await notifyAccount(env, ctx.accountId, {
        data: {
          type: "alert",
          id: alert.id,
          title: alert.title,
          body: alert.body,
          severity: alert.severity,
          url: "/mobile/alerts",
        },
        options: {
          ttl: 86_400,
          urgency: severity === "critical" ? "high" : "normal",
          topic: `keres-alert-${taskId || alert.id}`,
        },
      });
      return json({ ok: true, alertId: alert.id });
    }

    if (req.method === "POST" && path === "/v1/pwa/events") {
      const ctx = await accountContext(req, env, deps, true);
      if (!ctx) return fail("AUTH_REQUIRED", "Sign in to report schedule events.", 401);
      let body: Record<string, unknown>;
      try {
        body = await readJson(req);
      } catch (error) {
        return fail("AUTH_INVALID_REQUEST", (error as Error).message, 400);
      }
      const scheduleId = text(body.scheduleId, 128);
      const taskId = text(body.taskId, 128);
      const taskName = text(body.taskName, 120);
      if (!scheduleId || !taskId) {
        return fail("AUTH_INVALID_REQUEST", "scheduleId and taskId are required.", 400);
      }
      const runId = text(body.runId, 160) || `manual:${deps.now()}`;
      const runNumber = Math.max(0, Number(body.runNumber) || 0);
      const policy = parseAlertPolicy(body.alertPolicy);
      const input = {
        accountId: ctx.accountId,
        workspaceId: text(body.workspaceId, 128),
        scheduleId,
        taskId,
        taskName,
        runId,
        runNumber,
        summary: text(body.summary, 500),
        policy,
      };
      if (body.event === "run_started") {
        await onRunStarted(env, input);
      } else {
        const status = text(body.status, 24) as
          "completed" | "failed" | "missed" | "needs_login" | "needs_unlock" | "cancelled";
        if (
          !["completed", "failed", "missed", "needs_login", "needs_unlock", "cancelled"].includes(
            status,
          )
        ) {
          return fail("AUTH_INVALID_REQUEST", "Unknown run status.", 400);
        }
        await onRunTerminal(env, {
          ...input,
          status,
          errorCode: text(body.errorCode, 80),
          summary: text(body.summary, 500),
        });
      }
      return json({ ok: true });
    }

    if (req.method === "POST" && path === "/v1/pwa/admin/preview") {
      // Test seam only: operator broadcasts are delivered by the admin route.
      return fail("NOT_FOUND", "Unknown endpoint.", 404);
    }

    return fail("NOT_FOUND", "Unknown Keres Remote endpoint.", 404);
  };
}
