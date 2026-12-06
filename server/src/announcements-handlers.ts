// Platform announcement routes (Stage 32I, ADR-084).
// Operator routes require ADMIN_API_KEY plus an operator identity header.
// Account and client routes resolve the audience server-side.

import { adminAuthorized } from "./admin.js";
import {
  createAnnouncement,
  sanitizeAnnouncement,
  visibleToAccount,
  visibleToSeat,
  type Announcement,
  type AnnouncementStore,
} from "./announcements.js";
import { fail, json } from "./security.js";
import { notifyBroadcast } from "./pwa/push.js";
import type { ClientAccessService } from "./client/service.js";
import type { Env } from "./types.js";
import { TenancyService } from "./tenancy/service.js";
import type { TenancyStore } from "./tenancy/store.js";

export interface AnnouncementDeps {
  storeFor: (env: Env) => AnnouncementStore;
  tenancyFor: (env: Env) => TenancyStore;
  clientServiceFor: (env: Env) => ClientAccessService;
  verifySession: (req: Request, env: Env) => Promise<string | null>;
  now?: () => number;
}

const CLIENT_COOKIE = "keres_client";

function clientToken(req: Request): string {
  const raw = req.headers.get("cookie") ?? "";
  for (const part of raw.split(";")) {
    const [key, ...value] = part.trim().split("=");
    if (key === CLIENT_COOKIE) return decodeURIComponent(value.join("="));
  }
  return "";
}

async function readJson(req: Request): Promise<Record<string, unknown>> {
  try {
    return (await req.json()) as Record<string, unknown>;
  } catch {
    return {};
  }
}

function itemJson(item: Announcement, read: boolean) {
  return {
    announcementId: item.announcementId,
    title: item.title,
    body: item.body,
    priority: item.priority,
    link: item.link,
    createdAtMs: item.createdAtMs,
    expiresAtMs: item.expiresAtMs,
    read,
  };
}

/**
 * Resolves push recipients for audiences this Worker can enumerate without a
 * global scan. `all` is represented by an empty list (deliver to every
 * subscription); `agencies` and `seats` remain feed-only for now.
 */
export async function resolveAnnouncementAccountIds(
  store: TenancyStore,
  item: Announcement,
): Promise<string[]> {
  const ids = new Set<string>();
  if (item.audienceKind === "all") return [];
  if (item.audienceKind === "orgs") {
    for (const orgId of item.audienceIds.slice(0, 50)) {
      for (const member of await store.listOrgMembers(orgId)) {
        if (member.status === "active") ids.add(member.accountId);
      }
    }
  }
  if (item.audienceKind === "workspaces") {
    for (const workspaceId of item.audienceIds.slice(0, 50)) {
      for (const member of await store.listWorkspaceMembers(workspaceId)) {
        ids.add(member.accountId);
      }
    }
  }
  return [...ids].slice(0, 5000);
}

async function pushAnnouncement(
  env: Env,
  store: TenancyStore,
  item: Announcement,
  clientService?: ClientAccessService,
): Promise<void> {
  if (clientService && ["client_seats", "seats", "workspaces"].includes(item.audienceKind)) {
    try {
      await clientService.notifyAnnouncement(env, item);
    } catch {
      // Client push is best-effort.
    }
  }
  if (item.audienceKind === "agencies" || item.audienceKind === "seats" || item.audienceKind === "client_seats") {
    return;
  }
  try {
    const accountIds = await resolveAnnouncementAccountIds(store, item);
    await notifyBroadcast(env, {
      title: item.title,
      body: item.body,
      priority: item.priority,
      link: item.link,
      accountIds,
    });
  } catch {
    // Push is best-effort; the authenticated feed is authoritative.
  }
}

export function createAnnouncementGateway(deps: AnnouncementDeps) {
  const nowMs = () => (deps.now ?? Date.now)();

  return async function announcements(
    req: Request,
    env: Env,
    path: string,
    _url: URL,
  ): Promise<Response | null> {
    const store = deps.storeFor(env);

    // --- operator -----------------------------------------------------------
    if (path === "/v1/admin/announcements" || path.startsWith("/v1/admin/announcements/")) {
      if (!adminAuthorized(req, env)) {
        return fail("AUTH_REQUIRED", "Operator authorization required.", 401);
      }
      if (req.method === "GET" && path === "/v1/admin/announcements") {
        return json({ announcements: await store.listLive(nowMs()) });
      }
      if (req.method === "POST" && path === "/v1/admin/announcements") {
        const body = await readJson(req);
        const parsed = sanitizeAnnouncement(body);
        if (!parsed.ok) return fail(parsed.code, parsed.message, 400);
        const operator =
          (req.headers.get("x-operator-id") ?? "").trim().slice(0, 120) || "operator";
        const item = createAnnouncement(parsed.value, operator, nowMs());
        await store.create(item);
        await pushAnnouncement(env, deps.tenancyFor(env), item, deps.clientServiceFor(env));
        return json({ announcement: item }, 201);
      }
      const match = /^\/v1\/admin\/announcements\/([^/]+)\/?$/.exec(path);
      if (match && req.method === "DELETE") {
        const removed = await store.archive(decodeURIComponent(match[1]));
        if (!removed) return fail("ANNOUNCEMENT_NOT_FOUND", "Announcement not found.", 404);
        return json({ ok: true });
      }
      return fail("NOT_FOUND", "Unknown endpoint.", 404);
    }

    // --- account clients (desktop/PWA staff) --------------------------------
    if (path === "/v1/announcements" && req.method === "GET") {
      const accountId = await deps.verifySession(req, env);
      if (!accountId) return fail("AUTH_REQUIRED", "Sign in to view announcements.", 401);
      const views = await new TenancyService(
        deps.tenancyFor(env),
        deps.now ?? Date.now,
      ).listOrgs(accountId);
      const memberships = views.map((view) => ({
        orgId: view.org.orgId,
        accountId,
        role: view.role,
        status: "active" as const,
        createdAtMs: 0,
        updatedAtMs: 0,
      }));
      const workspaces = views.flatMap((view) => view.workspaces.map((entry) => entry.workspace));
      const reads = await store.readsFor("account", accountId);
      const live = (await store.listLive(nowMs())).filter((item) =>
        visibleToAccount(item, memberships, workspaces),
      );
      return json({ announcements: live.map((item) => itemJson(item, reads.has(item.announcementId))) });
    }

    const accountRead = /^\/v1\/announcements\/([^/]+)\/read\/?$/.exec(path);
    if (accountRead && req.method === "POST") {
      const accountId = await deps.verifySession(req, env);
      if (!accountId) return fail("AUTH_REQUIRED", "Sign in to view announcements.", 401);
      await store.markRead(decodeURIComponent(accountRead[1]), "account", accountId, nowMs());
      return json({ ok: true });
    }

    // --- client seats -------------------------------------------------------
    if (path === "/v1/client/announcements" && req.method === "GET") {
      const context = await deps
        .clientServiceFor(env)
        .resolveSession(env, clientToken(req), { allowPaused: true });
      const reads = await store.readsFor("client_seat", context.seat.seatId);
      const live = (await store.listLive(nowMs())).filter((item) =>
        visibleToSeat(
          item,
          context.org.orgId,
          context.workspace.workspaceId,
          context.seat.seatId,
        ),
      );
      return json({
        announcements: live.map((item) => itemJson(item, reads.has(item.announcementId))),
      });
    }

    const clientRead = /^\/v1\/client\/announcements\/([^/]+)\/read\/?$/.exec(path);
    if (clientRead && req.method === "POST") {
      const context = await deps
        .clientServiceFor(env)
        .resolveSession(env, clientToken(req), { allowPaused: true });
      await store.markRead(
        decodeURIComponent(clientRead[1]),
        "client_seat",
        context.seat.seatId,
        nowMs(),
      );
      return json({ ok: true });
    }

    return null;
  };
}
