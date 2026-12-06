// Tenancy HTTP surface (Stage 32A). All routes require an authenticated
// Keres account; the organization/workspace ids in the URL are re-resolved
// through the service on every request and never trusted on their own.

import { fail, json } from "../security.js";
import type { Env } from "../types.js";
import { parseOrgRole, type WorkspaceAvailability } from "./model.js";
import { TenancyError, TenancyService } from "./service.js";
import type { TenancyStore } from "./store.js";

export interface TenancyDeps {
  storeFor: (env: Env) => TenancyStore;
  verifySession: (req: Request, env: Env) => Promise<string | null>;
  now?: () => number;
  /** Current plan limits for an organization, resolved from billing. */
  planFor?: (env: Env, orgId: string) => Promise<{ workspaceLimit: number }>;
}

async function readJson(req: Request): Promise<Record<string, unknown>> {
  try {
    return (await req.json()) as Record<string, unknown>;
  } catch {
    return {};
  }
}

function text(value: unknown, max = 200): string {
  return typeof value === "string" ? value.trim().slice(0, max) : "";
}

function orgViewJson(view: Awaited<ReturnType<TenancyService["orgView"]>>) {
  return {
    org: {
      orgId: view.org.orgId,
      name: view.org.name,
      plan: view.org.plan,
      ownerAccountId: view.org.ownerAccountId,
      createdAtMs: view.org.createdAtMs,
      updatedAtMs: view.org.updatedAtMs,
    },
    role: view.role,
    workspaces: view.workspaces.map(({ workspace, role }) => ({
      workspaceId: workspace.workspaceId,
      orgId: workspace.orgId,
      name: workspace.name,
      status: workspace.status,
      personal: workspace.settings.personal === true,
      availability: workspace.settings.availability ?? null,
      llmRoutingMode:
        typeof workspace.settings.llmRoutingMode === "string"
          ? workspace.settings.llmRoutingMode
          : "managed",
      creditBudget: Math.max(0, Math.floor(Number(workspace.settings.creditBudget) || 0)),
      role,
      createdAtMs: workspace.createdAtMs,
      updatedAtMs: workspace.updatedAtMs,
    })),
  };
}

export function createTenancyGateway(deps: TenancyDeps) {
  return async function tenancy(
    req: Request,
    env: Env,
    path: string,
    url: URL,
  ): Promise<Response | null> {
    if (!path.startsWith("/v1/orgs")) return null;
    const accountId = await deps.verifySession(req, env);
    if (!accountId) return fail("AUTH_REQUIRED", "Sign in to manage organizations.", 401);
    const service = new TenancyService(deps.storeFor(env), deps.now);

    try {
      if (req.method === "GET" && (path === "/v1/orgs" || path === "/v1/orgs/")) {
        const views = await service.listOrgs(accountId);
        return json({ organizations: views.map(orgViewJson) });
      }

      if (req.method === "POST" && (path === "/v1/orgs" || path === "/v1/orgs/")) {
        const body = await readJson(req);
        const view = await service.createOrg(accountId, text(body.name, 80) || "Organization");
        return json(orgViewJson(view), 201);
      }

      const orgMatch = /^\/v1\/orgs\/([^/]+)\/?$/.exec(path);
      if (orgMatch) {
        const orgId = decodeURIComponent(orgMatch[1]);
        if (req.method === "GET") {
          return json(orgViewJson(await service.orgView(accountId, orgId)));
        }
      }

      const workspacesMatch = /^\/v1\/orgs\/([^/]+)\/workspaces\/?$/.exec(path);
      if (workspacesMatch) {
        const orgId = decodeURIComponent(workspacesMatch[1]);
        if (req.method === "GET") {
          return json(orgViewJson(await service.orgView(accountId, orgId)));
        }
        if (req.method === "POST") {
          if (deps.planFor) {
            const [view, plan] = await Promise.all([
              service.orgView(accountId, orgId),
              deps.planFor(env, orgId),
            ]);
            if (view.workspaces.length >= plan.workspaceLimit) {
              return fail(
                "TENANCY_WORKSPACE_LIMIT",
                `Your plan includes ${plan.workspaceLimit} workspace${
                  plan.workspaceLimit === 1 ? "" : "s"
                }. Upgrade to add more.`,
                409,
              );
            }
          }
          const body = await readJson(req);
          const workspace = await service.createWorkspace(
            accountId,
            orgId,
            text(body.name, 80) || "Workspace",
          );
          return json(
            {
              workspaceId: workspace.workspaceId,
              orgId: workspace.orgId,
              name: workspace.name,
              status: workspace.status,
              createdAtMs: workspace.createdAtMs,
              updatedAtMs: workspace.updatedAtMs,
            },
            201,
          );
        }
      }

      const workspaceMatch = /^\/v1\/orgs\/([^/]+)\/workspaces\/([^/]+)\/?$/.exec(path);
      if (workspaceMatch) {
        const orgId = decodeURIComponent(workspaceMatch[1]);
        const workspaceId = decodeURIComponent(workspaceMatch[2]);
        if (req.method === "GET") {
          const access = await service.workspaceFor(accountId, workspaceId);
          if (access.org.orgId !== orgId) {
            return fail("TENANCY_WORKSPACE_NOT_FOUND", "Workspace not found.", 404);
          }
          return json({
            workspaceId: access.workspace.workspaceId,
            orgId: access.workspace.orgId,
            name: access.workspace.name,
            status: access.workspace.status,
            personal: access.workspace.settings.personal === true,
            availability: access.workspace.settings.availability ?? null,
            llmRoutingMode:
              typeof access.workspace.settings.llmRoutingMode === "string"
                ? access.workspace.settings.llmRoutingMode
                : "managed",
            creditBudget: Math.max(
              0,
              Math.floor(Number(access.workspace.settings.creditBudget) || 0),
            ),
            role: access.role,
            createdAtMs: access.workspace.createdAtMs,
            updatedAtMs: access.workspace.updatedAtMs,
          });
        }
        if (req.method === "PATCH") {
          const body = await readJson(req);
          const status =
            body.status === "active" || body.status === "paused" || body.status === "archived"
              ? body.status
              : undefined;
          const settings =
            body.settings && typeof body.settings === "object" && !Array.isArray(body.settings)
              ? (body.settings as Record<string, unknown>)
              : undefined;
          const workspace = await service.updateWorkspace(accountId, workspaceId, {
            name: typeof body.name === "string" ? body.name : undefined,
            status,
            settings,
          });
          return json({
            workspaceId: workspace.workspaceId,
            orgId: workspace.orgId,
            name: workspace.name,
            status: workspace.status,
            availability: workspace.settings.availability ?? null,
            updatedAtMs: workspace.updatedAtMs,
          });
        }
      }

      const availabilityMatch =
        /^\/v1\/orgs\/([^/]+)\/workspaces\/([^/]+)\/availability\/?$/.exec(path);
      if (availabilityMatch && (req.method === "PUT" || req.method === "POST")) {
        const orgId = decodeURIComponent(availabilityMatch[1]);
        const workspaceId = decodeURIComponent(availabilityMatch[2]);
        const body = await readJson(req);
        const patch: Partial<WorkspaceAvailability> = {};
        if (body.mode === "always" || body.mode === "scheduled" || body.mode === "paused") {
          patch.mode = body.mode;
        }
        if (typeof body.timezone === "string") patch.timezone = body.timezone.slice(0, 64);
        if (Array.isArray(body.windows)) patch.windows = body.windows as WorkspaceAvailability["windows"];
        if (typeof body.pauseClientAccess === "boolean") {
          patch.pauseClientAccess = body.pauseClientAccess;
        }
        if (typeof body.pauseExecution === "boolean") {
          patch.pauseExecution = body.pauseExecution;
        }
        if (typeof body.pausedUntilMs === "number") patch.pausedUntilMs = body.pausedUntilMs;
        if (typeof body.reason === "string") patch.reason = body.reason;
        const workspace = await service.setAvailability(accountId, workspaceId, patch);
        const access = await service.workspaceFor(accountId, workspaceId);
        if (access.org.orgId !== orgId) {
          return fail("TENANCY_WORKSPACE_NOT_FOUND", "Workspace not found.", 404);
        }
        return json({
          workspaceId: workspace.workspaceId,
          status: workspace.status,
          availability: workspace.settings.availability,
          updatedAtMs: workspace.updatedAtMs,
        });
      }

      const wsMembersMatch =
        /^\/v1\/orgs\/([^/]+)\/workspaces\/([^/]+)\/members\/?$/.exec(path);
      if (wsMembersMatch) {
        const workspaceId = decodeURIComponent(wsMembersMatch[2]);
        if (req.method === "GET") {
          const members = await service.listWorkspaceMembers(accountId, workspaceId);
          return json({
            members: members.map((member) => ({
              accountId: member.accountId,
              role: member.role,
              createdAtMs: member.createdAtMs,
            })),
          });
        }
      }

      const wsMemberMatch =
        /^\/v1\/orgs\/([^/]+)\/workspaces\/([^/]+)\/members\/([^/]+)\/?$/.exec(path);
      if (wsMemberMatch) {
        const workspaceId = decodeURIComponent(wsMemberMatch[2]);
        const target = decodeURIComponent(wsMemberMatch[3]);
        if (req.method === "PUT" || req.method === "POST") {
          const body = await readJson(req);
          const role = parseOrgRole(body.role);
          if (!role) return fail("TENANCY_INVALID_REQUEST", "Unknown role.", 400);
          const member = await service.addWorkspaceMember(
            accountId,
            workspaceId,
            target,
            role,
          );
          return json({ accountId: member.accountId, role: member.role });
        }
        if (req.method === "DELETE") {
          await service.removeWorkspaceMember(accountId, workspaceId, target);
          return json({ ok: true });
        }
      }

      const membersMatch = /^\/v1\/orgs\/([^/]+)\/members\/?$/.exec(path);
      if (membersMatch) {
        const orgId = decodeURIComponent(membersMatch[1]);
        if (req.method === "GET") {
          const members = await service.listMembers(accountId, orgId);
          return json({
            members: members.map((member) => ({
              accountId: member.accountId,
              role: member.role,
              status: member.status,
              createdAtMs: member.createdAtMs,
            })),
          });
        }
      }

      const memberMatch = /^\/v1\/orgs\/([^/]+)\/members\/([^/]+)\/?$/.exec(path);
      if (memberMatch) {
        const orgId = decodeURIComponent(memberMatch[1]);
        const target = decodeURIComponent(memberMatch[2]);
        if (req.method === "PUT" || req.method === "POST") {
          const body = await readJson(req);
          const role = parseOrgRole(body.role);
          if (!role) return fail("TENANCY_INVALID_REQUEST", "Unknown role.", 400);
          const membership = await service.upsertMember(accountId, orgId, target, role);
          return json({
            accountId: membership.accountId,
            role: membership.role,
            status: membership.status,
          });
        }
        if (req.method === "DELETE") {
          await service.removeMember(accountId, orgId, target);
          return json({ ok: true });
        }
      }

      const auditMatch = /^\/v1\/orgs\/([^/]+)\/audit\/?$/.exec(path);
      if (auditMatch && req.method === "GET") {
        const orgId = decodeURIComponent(auditMatch[1]);
        const limit = Number(url.searchParams.get("limit")) || 50;
        const events = await service.auditTail(accountId, orgId, limit);
        return json({
          events: events.map((event) => ({
            eventId: event.eventId,
            orgId: event.orgId,
            workspaceId: event.workspaceId,
            actorId: event.actorId,
            action: event.action,
            resourceType: event.resourceType,
            resourceId: event.resourceId,
            result: event.result,
            metadata: event.metadata,
            createdAtMs: event.createdAtMs,
          })),
        });
      }

      return fail("NOT_FOUND", "Unknown endpoint.", 404);
    } catch (error) {
      if (error instanceof TenancyError) {
        return fail(error.code, error.message, error.status);
      }
      return fail("TENANCY_ERROR", "Something went wrong.", 500);
    }
  };
}
