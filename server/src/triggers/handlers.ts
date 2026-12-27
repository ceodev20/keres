// HTTP surface for custom webhook triggers.

import { bearerToken, fail, json } from "../security.js";
import type { Env } from "../types.js";
import type { CloudService } from "../cloud/service.js";
import { TriggerError, TriggerService, type CreateTriggerInput } from "./service.js";
import { MemoryTriggerStore, type TriggerStore } from "./store.js";

export interface TriggerRequestContext {
  storeFor: (env: Env) => TriggerStore;
  cloudFor: (env: Env) => CloudService | null;
  verifySession: (req: Request, env: Env) => Promise<string | null>;
  resolveWorkspace: (
    accountId: string,
    requested?: string,
    permission?: "cloud.read" | "cloud.run" | "cloud.manage",
  ) => Promise<{ orgId: string; workspaceId: string }>;
  now: () => number;
}

const MAX_WEBHOOK_BYTES = 512 * 1024;

async function readRaw(req: Request): Promise<string> {
  const text = await req.text();
  if (text.length > MAX_WEBHOOK_BYTES) {
    throw new TriggerError("TRIGGER_PAYLOAD_TOO_LARGE", "The event payload is too large.", 413);
  }
  return text;
}

async function readJson(req: Request): Promise<Record<string, unknown>> {
  const text = await readRaw(req);
  if (!text.trim()) return {};
  try {
    const body = JSON.parse(text) as unknown;
    return body && typeof body === "object" && !Array.isArray(body)
      ? (body as Record<string, unknown>)
      : {};
  } catch {
    throw new TriggerError("TRIGGER_INVALID", "The request body is not valid JSON.", 400);
  }
}

export async function handleTriggerRequest(
  ctx: TriggerRequestContext,
  req: Request,
  env: Env,
  path: string,
  url: URL,
): Promise<Response | null> {
  if (!path.startsWith("/v1/triggers") && !path.startsWith("/v1/hooks/")) {
    return null;
  }
  const service = new TriggerService(ctx.storeFor(env), ctx.cloudFor(env), env, ctx.now);
  try {
    const hook = /^\/v1\/hooks\/([^/]+)\/?$/.exec(path);
    if (hook && req.method === "POST") {
      // Draft webhook setup only captures a sample, so it must work before
      // Cloud is configured. TriggerService fails active runs honestly when
      // no Cloud service is available, after recording the event/sample.
      const result = await service.ingestCustom(
        decodeURIComponent(hook[1]),
        await readRaw(req),
        req.headers,
        url.origin,
      );
      return json(result, 202);
    }

    const accountId = await ctx.verifySession(req, env);
    if (!accountId) {
      const token = bearerToken(req);
      if (!token) throw new TriggerError("AUTH_REQUIRED", "Sign in to manage webhooks.", 401);
      throw new TriggerError("AUTH_REQUIRED", "Sign in to manage webhooks.", 401);
    }
    if (path === "/v1/triggers/status" && req.method === "GET") {
      const scope = await ctx.resolveWorkspace(
        accountId,
        url.searchParams.get("workspaceId") ?? undefined,
        "cloud.read",
      );
      return json(await service.status(accountId, scope.workspaceId));
    }
    if (path === "/v1/triggers" && req.method === "GET") {
      const scope = await ctx.resolveWorkspace(
        accountId,
        url.searchParams.get("workspaceId") ?? undefined,
        "cloud.read",
      );
      const triggers = await service.list(accountId, {
        workspaceId: scope.workspaceId,
        taskId: url.searchParams.get("taskId") ?? undefined,
      });
      return json({ triggers });
    }
    if (path === "/v1/triggers" && req.method === "POST") {
      const body = await readJson(req);
      const scope = await ctx.resolveWorkspace(
        accountId,
        typeof body.workspaceId === "string" ? body.workspaceId : undefined,
        "cloud.manage",
      );
      const input: CreateTriggerInput = {
        workspaceId: scope.workspaceId,
        taskId: String(body.taskId ?? ""),
        taskName: typeof body.taskName === "string" ? body.taskName : "",
        profileGroupId: typeof body.profileGroupId === "string" ? body.profileGroupId : "",
        name: typeof body.name === "string" ? body.name : "",
        overlapPolicy: body.overlapPolicy === "skip" ? "skip" : "queue",
        cooldownSeconds: Number(body.cooldownSeconds) || 0,
        maxPending: Number(body.maxPending) || 10,
        signing: body.signing === true,
      };
      return json(
        await service.create(accountId, scope.orgId, scope.workspaceId, input, url.origin),
        201,
      );
    }
    const detail = /^\/v1\/triggers\/([^/]+)(?:\/(sample|events))?\/?$/.exec(path);
    if (detail) {
      const triggerId = decodeURIComponent(detail[1]);
      const action = detail[2] ?? "";
      const trigger = await ctx.storeFor(env).get(accountId, triggerId);
      if (!trigger) throw new TriggerError("TRIGGER_NOT_FOUND", "Webhook not found.", 404);
      await ctx.resolveWorkspace(
        accountId,
        trigger.workspaceId,
        action === "events" || req.method === "GET" ? "cloud.read" : "cloud.manage",
      );
      if (req.method === "GET" && !action) return json(await service.get(accountId, triggerId));
      if (req.method === "GET" && action === "events") {
        return json({ events: await service.events(accountId, triggerId) });
      }
      if (req.method === "POST" && action === "sample") {
        return json(await service.sample(accountId, triggerId));
      }
      if (req.method === "PATCH" && !action) {
        const body = await readJson(req);
        return json(
          await service.update(accountId, triggerId, {
            name: typeof body.name === "string" ? body.name : undefined,
            enabled: typeof body.enabled === "boolean" ? body.enabled : undefined,
            overlapPolicy:
              body.overlapPolicy === "skip"
                ? "skip"
                : body.overlapPolicy === "queue"
                  ? "queue"
                  : undefined,
            cooldownSeconds:
              body.cooldownSeconds !== undefined ? Number(body.cooldownSeconds) : undefined,
            maxPending: body.maxPending !== undefined ? Number(body.maxPending) : undefined,
          }),
        );
      }
      if (req.method === "DELETE" && !action) {
        await service.remove(accountId, triggerId);
        return json({ ok: true });
      }
    }
    return fail("NOT_FOUND", "Unknown webhook endpoint.", 404);
  } catch (error) {
    if (error instanceof TriggerError) return fail(error.code, error.message, error.status);
    return fail("TRIGGER_FAILED", "The webhook request could not be completed.", 502);
  }
}

export function memoryTriggerStore(): TriggerStore {
  return new MemoryTriggerStore();
}
