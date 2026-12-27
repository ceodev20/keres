// Client access HTTP surface (Stage 32G). Owner routes live under the
// organization/workspace path and require an authenticated Keres account.
// Client routes use an opaque HttpOnly cookie scoped to one client seat.
//
// The invite code and passkey are accepted only in request bodies, never in
// URLs, and are never returned after the single creation/setup response.

import { fail, json } from "../security.js";
import type { Env } from "../types.js";
import {
  parseClientRole,
  type AgencyMessage,
  type ClientSeat,
  type WorkspaceAccessKey,
} from "./model.js";
import { ClientAccessError, ClientAccessService } from "./service.js";
import { pushConfigured, validPushEndpoint } from "../pwa/push.js";
import { CloudError, type CloudService } from "../cloud/service.js";

const CLIENT_COOKIE = "keres_client";
const windows = new Map<string, { count: number; resetMs: number }>();

function limited(key: string, limit: number, windowMs: number, nowMs: number): boolean {
  const entry = windows.get(key);
  if (!entry || nowMs >= entry.resetMs) {
    windows.set(key, { count: 1, resetMs: nowMs + windowMs });
    return true;
  }
  entry.count += 1;
  return entry.count <= limit;
}

async function readJson(req: Request): Promise<Record<string, unknown>> {
  try {
    return (await req.json()) as Record<string, unknown>;
  } catch {
    return {};
  }
}

function readCookie(req: Request): string {
  const raw = req.headers.get("cookie") ?? "";
  for (const part of raw.split(";")) {
    const [key, ...value] = part.trim().split("=");
    if (key === CLIENT_COOKIE) return decodeURIComponent(value.join("="));
  }
  return "";
}

function sessionCookie(req: Request, env: Env, token: string, maxAgeSeconds: number): string {
  const secure =
    (env.PWA_ORIGIN ?? "").startsWith("https://") || new URL(req.url).protocol === "https:";
  return (
    `${CLIENT_COOKIE}=${encodeURIComponent(token)}; Path=/; HttpOnly; SameSite=Lax` +
    `${secure ? "; Secure" : ""}; Max-Age=${Math.max(0, Math.floor(maxAgeSeconds))}`
  );
}

function keyJson(key: WorkspaceAccessKey) {
  return {
    keyId: key.keyId,
    orgId: key.orgId,
    workspaceId: key.workspaceId,
    label: key.label,
    role: key.role,
    status: key.status,
    expiresAtMs: key.expiresAtMs,
    createdAtMs: key.createdAtMs,
    consumedAtMs: key.consumedAtMs || null,
    lastUsedAtMs: key.lastUsedAtMs || null,
    revokedAtMs: key.revokedAtMs || null,
  };
}

function seatJson(seat: ClientSeat) {
  return {
    seatId: seat.seatId,
    label: seat.label,
    role: seat.role,
    status: seat.status,
    deviceName: seat.deviceName,
    createdAtMs: seat.createdAtMs,
    lastSeenAtMs: seat.lastSeenAtMs || null,
    revokedAtMs: seat.revokedAtMs || null,
  };
}

function messageJson(message: AgencyMessage) {
  return {
    messageId: message.messageId,
    title: message.title,
    body: message.body,
    priority: message.priority,
    link: message.link,
    seatId: message.seatId || null,
    createdAtMs: message.createdAtMs,
    expiresAtMs: message.expiresAtMs,
  };
}

export interface ClientAccessDeps {
  serviceFor: (env: Env) => ClientAccessService;
  cloudFor?: (env: Env) => CloudService | null;
  verifySession: (req: Request, env: Env) => Promise<string | null>;
  /** Billing SKU for an organization; client access keys are Agency-only. */
  planSkuFor?: (env: Env, orgId: string) => Promise<string>;
  now?: () => number;
}

export function createClientAccessGateway(deps: ClientAccessDeps) {
  const nowMs = () => (deps.now ?? Date.now)();

  return async function clientAccess(
    req: Request,
    env: Env,
    path: string,
    _url: URL,
  ): Promise<Response | null> {
    const service = deps.serviceFor(env);
    try {
      if (path.startsWith("/v1/client")) {
        return await handleClient(req, env, path, service);
      }

      const owner =
        /^\/v1\/orgs\/([^/]+)\/workspaces\/([^/]+)\/(access-keys|seats|messages)(?:\/([^/]+))?(?:\/(receipts))?\/?$/.exec(
          path,
        );
      if (!owner) return null;
      const accountId = await deps.verifySession(req, env);
      if (!accountId) return fail("AUTH_REQUIRED", "Sign in to manage this workspace.", 401);
      const orgId = decodeURIComponent(owner[1]);
      const workspaceId = decodeURIComponent(owner[2]);
      const section = owner[3];
      const id = owner[4] ? decodeURIComponent(owner[4]) : "";
      const receipts = owner[5] === "receipts";

      if (section === "access-keys") {
        if (!id && req.method === "GET") {
          const keys = await service.listKeys(accountId, workspaceId);
          await service.ownerWorkspaceInOrg(accountId, orgId, workspaceId, "workspace.read");
          return json({ keys: keys.map(keyJson) });
        }
        if (!id && req.method === "POST") {
          if (deps.planSkuFor) {
            const sku = await deps.planSkuFor(env, orgId);
            if (sku !== "plan_pro" && sku !== "plan_agency") {
              return fail(
                "CLIENT_ACCESS_REQUIRES_PRO",
                "Client access keys are available on the Pro plan.",
                403,
              );
            }
          }
          await service.ownerWorkspaceInOrg(accountId, orgId, workspaceId, "client_key.manage");
          const body = await readJson(req);
          const created = await service.createKey(accountId, workspaceId, {
            label: body.label,
            role: parseClientRole(body.role) ?? "viewer",
            expiresInDays: body.expiresInDays,
          });
          return json({ ...keyJson(created.key), code: created.code }, 201);
        }
        if (id && req.method === "DELETE") {
          await service.ownerWorkspaceInOrg(accountId, orgId, workspaceId, "client_key.manage");
          await service.revokeKey(accountId, workspaceId, id);
          return json({ ok: true });
        }
      }

      if (section === "seats") {
        if (req.method === "GET") {
          const seats = await service.listSeats(accountId, workspaceId);
          await service.ownerWorkspaceInOrg(accountId, orgId, workspaceId, "workspace.read");
          return json({ seats: seats.map(seatJson) });
        }
        if (id && req.method === "DELETE") {
          await service.ownerWorkspaceInOrg(accountId, orgId, workspaceId, "client_key.manage");
          await service.revokeSeat(accountId, workspaceId, id);
          return json({ ok: true });
        }
      }

      if (section === "messages") {
        if (!id && req.method === "GET") {
          const messages = await service.listOwnerMessages(accountId, workspaceId);
          await service.ownerWorkspaceInOrg(accountId, orgId, workspaceId, "message.read");
          const withReceipts = [];
          for (const message of messages) {
            const receiptsFor = await service.messageReceipts(
              accountId,
              workspaceId,
              message.messageId,
            );
            withReceipts.push({
              ...messageJson(message),
              delivered: receiptsFor.length,
              read: receiptsFor.filter((receipt) => receipt.readAtMs > 0).length,
              acknowledged: receiptsFor.filter((receipt) => receipt.acknowledgedAtMs > 0).length,
            });
          }
          return json({ messages: withReceipts });
        }
        if (!id && req.method === "POST") {
          await service.ownerWorkspaceInOrg(accountId, orgId, workspaceId, "message.send");
          const body = await readJson(req);
          const message = await service.sendMessage(accountId, workspaceId, body);
          void service.notifyMessage(env, message).catch(() => undefined);
          return json(messageJson(message), 201);
        }
        if (id && receipts && req.method === "GET") {
          await service.ownerWorkspaceInOrg(accountId, orgId, workspaceId, "message.read");
          const list = await service.messageReceipts(accountId, workspaceId, id);
          return json({
            receipts: list.map((receipt) => ({
              seatId: receipt.seatId,
              deliveredAtMs: receipt.deliveredAtMs,
              readAtMs: receipt.readAtMs || null,
              acknowledgedAtMs: receipt.acknowledgedAtMs || null,
            })),
          });
        }
        if (id && req.method === "DELETE") {
          await service.ownerWorkspaceInOrg(accountId, orgId, workspaceId, "message.send");
          await service.archiveMessage(accountId, workspaceId, id);
          return json({ ok: true });
        }
      }

      return fail("NOT_FOUND", "Unknown endpoint.", 404);
    } catch (error) {
      return failure(error);
    }
  };

  async function handleClient(
    req: Request,
    env: Env,
    path: string,
    service: ClientAccessService,
  ): Promise<Response> {
    if (req.method === "POST" && path === "/v1/client/auth/key") {
      const body = await readJson(req);
      if (!limited(`client-key:${String(body.key ?? "").slice(0, 8)}`, 10, 60_000, nowMs())) {
        return fail("CLIENT_RATE_LIMITED", "Too many attempts. Try again shortly.", 429);
      }
      const result = await service.exchangeKey(env, body);
      return json(result, 201);
    }

    if (req.method === "POST" && path === "/v1/client/seat/passkey") {
      const body = await readJson(req);
      const result = await service.setSeatPasskey(env, body);
      return jsonWithHeaders(
        {
          seatId: result.seat.seatId,
          workspaceId: result.seat.workspaceId,
          role: result.seat.role,
          expiresAtMs: result.session.absoluteExpiresAtMs,
        },
        200,
        { "set-cookie": sessionCookie(req, env, result.token, 30 * 86_400) },
      );
    }

    if (req.method === "POST" && path === "/v1/client/auth/passkey") {
      const body = await readJson(req);
      const result = await service.loginSeat(env, body);
      return jsonWithHeaders(
        {
          seatId: result.seat.seatId,
          workspaceId: result.seat.workspaceId,
          role: result.seat.role,
          expiresAtMs: result.session.absoluteExpiresAtMs,
        },
        200,
        { "set-cookie": sessionCookie(req, env, result.token, 30 * 86_400) },
      );
    }

    if (req.method === "GET" && path === "/v1/client/push/public-key") {
      return json({ publicKey: env.VAPID_PUBLIC_KEY ?? "", configured: pushConfigured(env) });
    }

    if (req.method === "POST" && path === "/v1/client/push/subscribe") {
      const context = await service.resolveSession(env, readCookie(req), { allowPaused: true });
      const body = await readJson(req);
      const keys = (body.keys ?? {}) as { p256dh?: unknown; auth?: unknown };
      const endpoint = typeof body.endpoint === "string" ? body.endpoint : "";
      if (
        !validPushEndpoint(endpoint) ||
        typeof keys.p256dh !== "string" ||
        typeof keys.auth !== "string"
      ) {
        return fail("CLIENT_PUSH_INVALID", "A complete push subscription is required.", 400);
      }
      await service.savePush(context.seat.seatId, {
        endpoint,
        p256dh: keys.p256dh,
        auth: keys.auth,
        userAgent: req.headers.get("user-agent") ?? "",
      });
      return json({ ok: true }, 201);
    }

    if (req.method === "DELETE" && path === "/v1/client/push/subscribe") {
      const context = await service.resolveSession(env, readCookie(req), { allowPaused: true });
      const body = await readJson(req);
      if (typeof body.endpoint === "string") {
        await service.revokePush(context.seat.seatId, body.endpoint);
      }
      return json({ ok: true });
    }

    if (req.method === "POST" && path === "/v1/client/logout") {
      await service.logout(env, readCookie(req));
      return jsonWithHeaders({ ok: true }, 200, { "set-cookie": sessionCookie(req, env, "", 0) });
    }

    if (req.method === "POST" && path === "/v1/client/browser/session") {
      const context = await service.resolveSession(env, readCookie(req));
      const cloud = deps.cloudFor?.(env);
      if (!cloud) return fail("CLOUD_NOT_CONFIGURED", "Cloud is not available.", 503);
      const body = await readJson(req);
      const owner = await service.ownerAccountForWorkspace(context.workspace.workspaceId);
      const status = await cloud.status(owner, context.workspace.workspaceId);
      const machine = status.machines[0];
      if (!machine)
        return fail("CLIENT_CLOUD_UNAVAILABLE", "Cloud is not set up for this workspace.", 409);
      const profileId =
        typeof body.profileId === "string" && body.profileId
          ? body.profileId.slice(0, 128)
          : machine.profileGroupId;
      const loginUrl =
        typeof body.loginUrl === "string" ? body.loginUrl.slice(0, 2048) : "about:blank";
      const created = await cloud.createRemoteLogin(
        owner,
        machine.machineId,
        profileId,
        loginUrl,
        true,
        null,
      );
      const origin =
        env.PUBLIC_ORIGIN && env.PUBLIC_ORIGIN.startsWith("https://")
          ? env.PUBLIC_ORIGIN.replace(/\/$/, "")
          : new URL(req.url).origin;
      const sessionId = encodeURIComponent(created.session.sessionId);
      const token = encodeURIComponent(created.token);
      const vncPath = `v1/cloud/sessions/${sessionId}/vnc/websockify?token=${created.token}`;
      return json({
        sessionId: created.session.sessionId,
        viewUrl:
          `${origin}/v1/cloud/sessions/${sessionId}/vnc/vnc.html?token=${token}` +
          `&path=${encodeURIComponent(vncPath)}&resize=scale&autoconnect=true&reconnect=true`,
        expiresAtMs: created.session.expiresAtMs,
      });
    }

    if (path === "/v1/client/me" && req.method === "GET") {
      const context = await service.resolveSession(env, readCookie(req), { allowPaused: true });
      return json(service.clientMe(context));
    }

    if (path === "/v1/client/messages" && req.method === "GET") {
      const context = await service.resolveSession(env, readCookie(req));
      return json({ messages: await service.clientMessages(context) });
    }

    const mark = /^\/v1\/client\/messages\/([^/]+)\/(read|acknowledge)\/?$/.exec(path);
    if (mark && req.method === "POST") {
      const context = await service.resolveSession(env, readCookie(req));
      const receipt = await service.markMessage(
        context,
        decodeURIComponent(mark[1]),
        mark[2] === "acknowledge" ? "acknowledge" : "read",
      );
      return json({
        readAtMs: receipt.readAtMs || null,
        acknowledgedAtMs: receipt.acknowledgedAtMs || null,
      });
    }

    return fail("NOT_FOUND", "Unknown endpoint.", 404);
  }

  function failure(error: unknown): Response {
    if (error instanceof ClientAccessError) {
      return fail(error.code, error.message, error.status);
    }
    if (error instanceof CloudError) {
      return fail(error.code, error.message, error.status);
    }
    return fail("CLIENT_ERROR", "Something went wrong.", 500);
  }
}

export function jsonWithHeaders(
  data: unknown,
  status: number,
  headers: Record<string, string>,
): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: { "content-type": "application/json; charset=utf-8", ...headers },
  });
}
