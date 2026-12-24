// Cloud control-plane HTTP boundary (Stage 31A).
// Desktop routes authenticate a Keres session; runner routes authenticate a
// short-lived machine token. Responses never include token hashes or key
// material.

import type { BackendEntitlement, Env } from "../types.js";
import { bearerToken, fail, json } from "../security.js";
import { updateCloudPack } from "../supabase.js";
import { createAlert } from "../pwa/store.js";
import { notifyAccount } from "../pwa/push.js";
import { CLOUD_PACKS, COMPUTE_ADDON_MINUTES, STORAGE_ADDON_GB, isCloudPack } from "./packs.js";
import {
  CLOUD_SAVE_RETRY_GRACE_MS,
  CloudError,
  CloudService,
  normalizePublicBaseUrl,
  type JobResultInput,
  type SyncBundleInput,
  type SyncScheduleInput,
} from "./service.js";
import type { CloudJob, CloudMachine, CloudScheduleDefinition, CloudSession } from "./model.js";
import { isPlausibleScheduleDefinition } from "./timezone.js";
import {
  deleteTaskCatalogEntry,
  profileCatalog,
  syncProfileCatalog,
  syncTaskCatalog,
  taskCatalog,
} from "../pwa/store.js";
import {
  cloudFilesQuota,
  cloudFilesUsage,
  contentTypeFor,
  copyCloudPath,
  createCloudFolder,
  deleteCloudPath,
  getCloudFile,
  listCloudFiles,
  moveCloudPath,
  putCloudFile,
} from "./files.js";

export interface CloudRequestContext {
  service: CloudService | null;
  verifySession: (req: Request, env: Env) => Promise<string | null>;
  entitlement: (env: Env, accountId: string) => Promise<BackendEntitlement | null>;
  /** Resolves the caller's workspace and enforces cloud permissions. */
  resolveWorkspace?: (
    accountId: string,
    requested?: string,
    permission?: "cloud.read" | "cloud.run" | "cloud.manage",
  ) => Promise<{ orgId: string; workspaceId: string }>;
  /** Keeps background cleanup alive after a response (Workers waitUntil). */
  waitUntil?: (task: Promise<unknown>) => void;
  now: () => number;
}

async function workspaceScope(
  ctx: CloudRequestContext,
  accountId: string,
  requested: string,
  permission: "cloud.read" | "cloud.run" | "cloud.manage",
): Promise<{ orgId: string; workspaceId: string }> {
  if (!ctx.resolveWorkspace) return { orgId: "", workspaceId: "" };
  return ctx.resolveWorkspace(accountId, requested || undefined, permission);
}

const MAX_SINGLE_UPLOAD_BYTES = 90_000_000;
const MAX_PART_BYTES = 25_000_000;

export function publicOrigin(req: Request, env: Env): string {
  const configured = env.PUBLIC_ORIGIN?.trim().replace(/\/$/, "");
  if (configured && /^https:\/\//i.test(configured)) return configured;
  return new URL(req.url).origin;
}
const DEFAULT_BYO_IMAGE =
  "ghcr.io/tunagy/keres-runner@sha256:0bb1220702f423bcd1028f406ea283ee164564ba296e80a5e8eb5a2b4ec78704";

function installScript(env: Env): string {
  const image = (env.KERES_BYO_IMAGE ?? DEFAULT_BYO_IMAGE).replace(/[^A-Za-z0-9@:/._-]/g, "");
  return `#!/usr/bin/env bash
set -euo pipefail
TOKEN=""
MODE="byo"
CONTROL_URL="https://api.keresruntime.com"
PUBLIC_URL=""
STREAM_PORT="6080"
while [ "$#" -gt 0 ]; do
  case "$1" in
    --token) TOKEN="$2"; shift 2 ;;
    --mode) MODE="$2"; shift 2 ;;
    --control-url) CONTROL_URL="$2"; shift 2 ;;
    --public-url) PUBLIC_URL="$2"; shift 2 ;;
    --stream-port) STREAM_PORT="$2"; shift 2 ;;
    *) shift ;;
  esac
done
if [ -z "$TOKEN" ]; then echo "missing enrollment token" >&2; exit 1; fi
if ! command -v docker >/dev/null 2>&1; then
  curl -fsSL https://get.docker.com | sh
  systemctl enable --now docker
fi
docker pull ${image}
docker rm -f keres-runner >/dev/null 2>&1 || true
docker run -d --name keres-runner --restart unless-stopped \\
  --shm-size=2g \\
  -p "127.0.0.1:\${STREAM_PORT}:6080" \\
  -e KERES_CONTROL_URL="$CONTROL_URL" -e KERES_ENROLL_TOKEN="$TOKEN" -e KERES_MODE="$MODE" \\
  -e KERES_CLOUD_TRANSPORT=selkies -e KERES_PUBLIC_URL="$PUBLIC_URL" \\
  -v keres-data:/data ${image}
if [ -z "$PUBLIC_URL" ]; then
  echo "Keres runner started. Cloud tasks are ready; add --public-url https://<your-domain> to enable the cloud browser."
else
  echo "Keres runner started with cloud browser endpoint $PUBLIC_URL."
fi
`;
}
export async function handleCloudRequest(
  ctx: CloudRequestContext,
  req: Request,
  env: Env,
  path: string,
  url: URL,
): Promise<Response | null> {
  if (!path.startsWith("/v1/cloud")) return null;
  const service = ctx.service;
  if (!service) {
    return fail(
      "CLOUD_NOT_CONFIGURED",
      "Cloud execution is not configured on this deployment.",
      503,
    );
  }

  try {
    if (req.method === "POST" && path === "/v1/cloud/enable") {
      return await handleEnable(ctx, service, req, env);
    }
    if (req.method === "GET" && path === "/v1/cloud/tasks") {
      const accountId = await cloudAccount(ctx, req, env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.read",
      );
      return json({
        tasks: await taskCatalog(
          env,
          accountId,
          scope.workspaceId,
          url.searchParams.get("profileGroupId") ?? "",
        ),
      });
    }
    if (req.method === "GET" && path === "/v1/cloud/profiles/catalog") {
      const accountId = await cloudAccount(ctx, req, env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.read",
      );
      return json({ profiles: await profileCatalog(env, accountId, scope.workspaceId) });
    }
    if (req.method === "POST" && path === "/v1/cloud/profiles/catalog/sync") {
      const accountId = await sessionAccount(ctx, req, env);
      const body = await readJson(req);
      const scope = await workspaceScope(
        ctx,
        accountId,
        typeof body.workspaceId === "string" ? body.workspaceId : "",
        "cloud.manage",
      );
      const profiles = Array.isArray(body.profiles) ? body.profiles : [];
      const normalized = profiles
        .map((profile) => {
          const row = profile as Record<string, unknown>;
          return {
            profileId: optionalText(row.profileId, 128),
            profileName: optionalText(row.profileName, 120),
            engine: optionalText(row.engine, 40),
          };
        })
        .filter((profile) => profile.profileId)
        .slice(0, 500);
      return json({
        synced: await syncProfileCatalog(env, accountId, scope.workspaceId, normalized),
      });
    }
    if (req.method === "POST" && path === "/v1/cloud/tasks/sync") {
      const accountId = await sessionAccount(ctx, req, env);
      const body = await readJson(req);
      const scope = await workspaceScope(
        ctx,
        accountId,
        typeof body.workspaceId === "string" ? body.workspaceId : "",
        "cloud.manage",
      );
      const tasks = Array.isArray(body.tasks) ? body.tasks : [];
      const normalized = tasks
        .map((task) => {
          const row = task as Record<string, unknown>;
          return {
            taskId: optionalText(row.taskId, 128),
            taskName: optionalText(row.taskName, 120),
            profileGroupId: optionalText(row.profileGroupId, 128),
          };
        })
        .filter((task) => task.taskId && task.profileGroupId)
        .slice(0, 500);
      return json({ synced: await syncTaskCatalog(env, accountId, scope.workspaceId, normalized) });
    }
    // ADR-071: remove one cloud copy's server footprint. The caller deletes
    // the local copy afterwards; the desktop original is never involved.
    const taskDelete = /^\/v1\/cloud\/tasks\/([^/]+)\/delete\/?$/.exec(path);
    if (taskDelete && req.method === "POST") {
      const accountId = await sessionAccount(ctx, req, env);
      const taskId = decode(taskDelete[1]);
      await service.deleteTask(accountId, taskId);
      await deleteTaskCatalogEntry(env, accountId, "", taskId);
      return json({ ok: true });
    }
    if (path === "/v1/cloud/settings" && req.method === "GET") {
      const accountId = await sessionAccount(ctx, req, env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.read",
      );
      return json(await service.cloudSettings(accountId, scope.workspaceId));
    }
    if (path === "/v1/cloud/settings" && req.method === "PATCH") {
      const accountId = await sessionAccount(ctx, req, env);
      const body = await readJson(req);
      const scope = await workspaceScope(
        ctx,
        accountId,
        typeof body.workspaceId === "string"
          ? body.workspaceId
          : (url.searchParams.get("workspaceId") ?? ""),
        "cloud.manage",
      );
      return json(await service.updateCloudSettings(accountId, scope.workspaceId, body));
    }
    if (req.method === "GET" && path === "/v1/cloud/status") {
      return await handleStatus(ctx, service, req, env, url);
    }
    if (path === "/v1/cloud/files" && req.method === "GET") {
      const accountId = await cloudAccount(ctx, req, env);
      const storage = requireCloudStorage(env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.read",
      );
      return json(
        await listCloudFiles(
          storage,
          accountId,
          scope.workspaceId,
          url.searchParams.get("path") ?? "",
          await cloudFilesQuotaFor(ctx, env, accountId),
        ),
      );
    }
    if (path === "/v1/cloud/files/upload" && req.method === "POST") {
      // The runner uploads task artifacts with its machine token; the desktop
      // uploads with a normal session token. Both resolve to the same account.
      const accountId = await runnerOrCloudAccount(ctx, service, req, env);
      const storage = requireCloudStorage(env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.manage",
      );
      const bytes = await req.arrayBuffer();
      return json(
        await putCloudFile(
          storage,
          accountId,
          scope.workspaceId,
          url.searchParams.get("path") ?? "",
          bytes,
          req.headers.get("content-type"),
          await cloudFilesQuotaFor(ctx, env, accountId),
        ),
      );
    }
    if (path === "/v1/cloud/files/download" && req.method === "GET") {
      const accountId = await cloudAccount(ctx, req, env);
      const storage = requireCloudStorage(env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.read",
      );
      return await handleCloudFileDownload(
        storage,
        accountId,
        scope.workspaceId,
        url.searchParams.get("path") ?? "",
      );
    }
    if (path === "/v1/cloud/files" && req.method === "DELETE") {
      const accountId = await cloudAccount(ctx, req, env);
      const storage = requireCloudStorage(env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.manage",
      );
      const deleted = await deleteCloudPath(
        storage,
        accountId,
        scope.workspaceId,
        url.searchParams.get("path") ?? "",
      );
      return json({ ok: true, deleted });
    }
    if (path === "/v1/cloud/files/folder" && req.method === "POST") {
      const accountId = await cloudAccount(ctx, req, env);
      const storage = requireCloudStorage(env);
      const body = await readJson(req);
      const scope = await workspaceScope(
        ctx,
        accountId,
        typeof body.workspaceId === "string" ? body.workspaceId : "",
        "cloud.manage",
      );
      return json(
        await createCloudFolder(
          storage,
          accountId,
          scope.workspaceId,
          String(body.path ?? ""),
        ),
      );
    }
    if (path === "/v1/cloud/files/copy" && req.method === "POST") {
      const accountId = await cloudAccount(ctx, req, env);
      const storage = requireCloudStorage(env);
      const body = await readJson(req);
      const scope = await workspaceScope(
        ctx,
        accountId,
        typeof body.workspaceId === "string" ? body.workspaceId : "",
        "cloud.manage",
      );
      return json({
        ok: true,
        path: await copyCloudPath(
          storage,
          accountId,
          scope.workspaceId,
          String(body.from ?? ""),
          String(body.to ?? ""),
        ),
      });
    }
    if (path === "/v1/cloud/files/move" && req.method === "POST") {
      const accountId = await cloudAccount(ctx, req, env);
      const storage = requireCloudStorage(env);
      const body = await readJson(req);
      const scope = await workspaceScope(
        ctx,
        accountId,
        typeof body.workspaceId === "string" ? body.workspaceId : "",
        "cloud.manage",
      );
      return json({
        ok: true,
        path: await moveCloudPath(
          storage,
          accountId,
          scope.workspaceId,
          String(body.from ?? ""),
          String(body.to ?? ""),
        ),
      });
    }
    if (path === "/v1/cloud/jobs/clear" && req.method === "POST") {
      const accountId = await cloudAccount(ctx, req, env);
      const body = await readJson(req);
      const scope = await workspaceScope(
        ctx,
        accountId,
        typeof body.workspaceId === "string"
          ? body.workspaceId
          : (url.searchParams.get("workspaceId") ?? ""),
        "cloud.manage",
      );
      const jobs = (await service.listJobs(accountId, 1000)).filter(
        (job) =>
          (!scope.workspaceId || job.workspaceId === scope.workspaceId) &&
          !["queued", "claimed", "running", "waking"].includes(job.state),
      );
      await cleanupJobArtifacts(env, accountId, scope.workspaceId, jobs);
      return json({ cleared: await service.clearJobs(accountId, scope.workspaceId) });
    }
    if (req.method === "POST" && path === "/v1/cloud/disable") {
      return await handleDisable(ctx, service, req, env);
    }
    if (req.method === "POST" && path === "/v1/cloud/remove") {
      return await handleRemove(ctx, service, req, env);
    }
    if (req.method === "POST" && path === "/v1/cloud/schedules/sync") {
      return await handleScheduleSync(ctx, service, req, env);
    }
    if (req.method === "POST" && path === "/v1/cloud/run-now") {
      return await handleRunNow(ctx, service, req, env);
    }
    if (req.method === "GET" && path === "/v1/cloud/install") {
      return new Response(installScript(env), {
        headers: { "content-type": "text/x-shellscript; charset=utf-8", "cache-control": "no-store" },
      });
    }

    if (req.method === "POST" && path === "/v1/cloud/enroll") {
      const accountId = await cloudAccount(ctx, req, env);
      const entitlement = await ctx.entitlement(env, accountId);
      if (!entitlement?.cloudEnabled) {
        return fail(
          "UPGRADE_REQUIRED",
          "Cloud is available on Plus and Pro. Upgrade to use your own server with Keres.",
          403,
        );
      }
      const body = await readJson(req);
      const scope = await workspaceScope(
        ctx,
        accountId,
        typeof body.workspaceId === "string" ? body.workspaceId : "",
        "cloud.manage",
      );
      const enrolled = await service.enrollByo(
        accountId,
        requiredId(body.profileGroupId),
        scope.orgId,
        scope.workspaceId,
        body.alwaysOn === true,
      );
      return json({
        machineId: enrolled.machine.machineId,
        token: enrolled.token,
        controlUrl: publicOrigin(req, env),
        runCommand:
          `curl -fsSL ${publicOrigin(req, env)}/v1/cloud/install | sudo bash -s -- ` +
          `--token ${enrolled.token} --control-url ${publicOrigin(req, env)}` +
          (body.alwaysOn === true ? ` --mode always_on` : ""),
      });
    }
    if (req.method === "POST" && path === "/v1/cloud/profiles/sync") {
      return await handleProfileSync(ctx, service, req, env, url);
    }
    const scheduleAction = /^\/v1\/cloud\/schedules\/([^/]+)\/(pause|resume)\/?$/.exec(path);
    if (scheduleAction && req.method === "POST") {
      const accountId = await cloudAccount(ctx, req, env);
      return json(
        publicSchedule(
          await service.setScheduleState(
            accountId,
            decode(scheduleAction[1]),
            scheduleAction[2] as "pause" | "resume",
          ),
        ),
      );
    }
    const scheduleDelete = /^\/v1\/cloud\/schedules\/([^/]+)\/?$/.exec(path);
    if (scheduleDelete && req.method === "DELETE") {
      const accountId = await cloudAccount(ctx, req, env);
      await service.deleteSchedule(accountId, decode(scheduleDelete[1]));
      return json({ ok: true });
    }

    if (req.method === "POST" && path === "/v1/cloud/remote-login") {
      return await handleRemoteLogin(ctx, service, req, env, url);
    }
    if (req.method === "GET" && path === "/v1/cloud/locations") {
      return json({ locations: await service.locations() });
    }
    if (req.method === "GET" && path === "/v1/cloud/usage") {
      return await handleUsage(ctx, service, req, env, url);
    }
    if (req.method === "GET" && path === "/v1/cloud/network-usage") {
      const accountId = await sessionAccount(ctx, req, env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.read",
      );
      const limit = Math.max(1, Math.min(100, Number(url.searchParams.get("limit")) || 50));
      return json(await service.networkUsage(accountId, scope.workspaceId, limit));
    }
    if (req.method === "GET" && path === "/v1/cloud/network-runs") {
      const accountId = await sessionAccount(ctx, req, env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.read",
      );
      return json(await service.networkRuns(accountId, scope.workspaceId));
    }

    const jobDelete = /^\/v1\/cloud\/jobs\/([^/]+)\/?$/.exec(path);
    if (jobDelete && req.method === "DELETE") {
      const accountId = await sessionAccount(ctx, req, env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.manage",
      );
      const jobId = decode(jobDelete[1]);
      const job = await service.getJob(accountId, jobId);
      if (!job || (scope.workspaceId && job.workspaceId !== scope.workspaceId)) {
        return fail("CLOUD_JOB_NOT_FOUND", "Job not found.", 404);
      }
      if (["queued", "claimed", "running", "waking"].includes(job.state)) {
        return fail("CLOUD_JOB_ACTIVE", "Cancel this run before deleting it.", 409);
      }
      await cleanupJobArtifacts(env, accountId, scope.workspaceId, [job]);
      await service.deleteJob(accountId, jobId, scope.workspaceId);
      return json({ ok: true });
    }

    const cancel = /^\/v1\/cloud\/jobs\/([^/]+)\/cancel\/?$/.exec(path);
    if (cancel && req.method === "POST") {
      const accountId = await sessionAccount(ctx, req, env);
      return json(publicJob(await service.cancelJob(accountId, decode(cancel[1]))));
    }

    const control = /^\/v1\/cloud\/sessions\/([^/]+)\/control\/?$/.exec(path);
    if (control) {
      return await handleControlProxy(service, req, env, url, decode(control[1]));
    }

    const sessionHeartbeat = /^\/v1\/cloud\/remote-login\/([^/]+)\/heartbeat\/?$/.exec(path);
    if (sessionHeartbeat && req.method === "POST") {
      const accountId = await sessionAccount(ctx, req, env);
      const body = await readJson(req);
      const background = ctx.waitUntil
        ? (task: Promise<void>) => ctx.waitUntil?.(task)
        : undefined;
      const session = await service.heartbeatSession(
        decode(sessionHeartbeat[1]),
        String(body.token ?? ""),
        background,
      );
      if (session.accountId !== accountId) {
        return fail("CLOUD_SESSION_EXPIRED", "Session not found.", 404);
      }
      return json(await publicSessionResponse(service, env, session, ctx.now));
    }

    const retrySave = /^\/v1\/cloud\/remote-login\/([^/]+)\/retry-save\/?$/.exec(path);
    if (retrySave && req.method === "POST") {
      const accountId = await sessionAccount(ctx, req, env);
      const body = await readJson(req);
      const retried = await service.retrySessionSave(
        accountId,
        decode(retrySave[1]),
        String(body.token ?? ""),
      );
      return json(await publicSessionResponse(service, env, retried, ctx.now));
    }

    const close = /^\/v1\/cloud\/remote-login\/([^/]+)\/close\/?$/.exec(path);
    if (close && req.method === "POST") {
      const accountId = await sessionAccount(ctx, req, env);
      const background = ctx.waitUntil
        ? (task: Promise<void>) => ctx.waitUntil?.(task)
        : undefined;
      const body = (await req.json().catch(() => ({}))) as { skipSave?: boolean };
      const closed = await service.closeRemoteLogin(
        accountId,
        decode(close[1]),
        background,
        body.skipSave === true,
      );
      return json(await publicSessionResponse(service, env, closed, ctx.now));
    }

    const vnc = /^\/v1\/cloud\/sessions\/([^/]+)\/vnc(\/.*)?$/.exec(path);
    if (vnc) {
      return await handleVncProxy(
        ctx,
        service,
        req,
        env,
        url,
        decode(vnc[1]),
        vnc[2] ?? "",
        false,
      );
    }
    const selkiesStream = /^\/v1\/cloud\/sessions\/([^/]+)\/stream(\/.*)?$/.exec(path);
    if (selkiesStream) {
      // Selkies is configured with --subfolder equal to this full external
      // route, and its client derives asset/WebSocket URLs from the page URL.
      return await handleVncProxy(
        ctx,
        service,
        req,
        env,
        url,
        decode(selkiesStream[1]),
        "",
        true,
      );
    }

    const uploadStart = /^\/v1\/cloud\/profiles\/([^/]+)\/upload\/start\/?$/.exec(path);
    if (uploadStart && req.method === "POST") {
      return await handleBundleUploadStart(ctx, service, req, env, decode(uploadStart[1]));
    }
    const uploadPart = /^\/v1\/cloud\/profiles\/([^/]+)\/upload\/part\/?$/.exec(path);
    if (uploadPart && req.method === "PUT") {
      return await handleBundleUploadPart(ctx, service, req, env, decode(uploadPart[1]), url);
    }
    const uploadComplete = /^\/v1\/cloud\/profiles\/([^/]+)\/upload\/complete\/?$/.exec(path);
    if (uploadComplete && req.method === "POST") {
      return await handleBundleUploadComplete(ctx, service, req, env, decode(uploadComplete[1]));
    }
    const latest = /^\/v1\/cloud\/profiles\/([^/]+)\/latest\/?$/.exec(path);
    if (latest && req.method === "GET") {
      const accountId = await sessionAccount(ctx, req, env);
      const scope = await workspaceScope(
        ctx,
        accountId,
        url.searchParams.get("workspaceId") ?? "",
        "cloud.read",
      );
      const bundle = await service.latestBundle(
        accountId,
        decode(latest[1]),
        scope.workspaceId,
      );
      if (!bundle) return fail("CLOUD_JOB_NOT_FOUND", "No cloud profile state exists yet.", 404);
      return json({
        bundleId: bundle.bundleId,
        profileGroupId: bundle.profileGroupId,
        source: bundle.source ?? "desktop",
        bundleScope: bundle.bundleScope ?? "workspace",
        revision: bundle.revision,
        sha256: bundle.sha256,
        bytes: bundle.bytes,
        createdAtMs: bundle.createdAtMs,
        downloadPath: `/v1/cloud/profiles/${encodeURIComponent(bundle.bundleId)}/download`,
      });
    }
    const download = /^\/v1\/cloud\/profiles\/([^/]+)\/download\/?$/.exec(path);
    if (download && req.method === "GET") {
      return await handleBundleDownload(ctx, service, req, env, decode(download[1]));
    }

    const upload = /^\/v1\/cloud\/profiles\/([^/]+)\/upload\/?$/.exec(path);
    if (upload && req.method === "POST") {
      return await handleBundleUpload(ctx, service, req, env, decode(upload[1]));
    }

    const removeBundle = /^\/v1\/cloud\/profiles\/([^/]+)\/?$/.exec(path);
    if (removeBundle && req.method === "DELETE") {
      const accountId = await cloudAccount(ctx, req, env);
      const bundleId = decode(removeBundle[1]);
      const storage = env.CLOUD_BUNDLES;
      if (storage) await storage.delete(bundleKey(accountId, bundleId));
      await service.deleteBundle(accountId, bundleId);
      return json({ ok: true });
    }

    // --- runner routes -----------------------------------------------------
    if (req.method === "POST" && path === "/v1/cloud/runner/ready") {
      const machine = await machineFromRequest(service, req);
      const body = await readJson(req);
      return json(
        publicMachine(
          await service.runnerReady(machine, {
            runnerVersion:
              typeof body.runnerVersion === "string" ? body.runnerVersion : undefined,
            imageVersion:
              typeof body.imageVersion === "string" ? body.imageVersion : undefined,
            taskSchemaVersion:
              typeof body.taskSchemaVersion === "number"
                ? body.taskSchemaVersion
                : undefined,
            publicBaseUrl:
              typeof body.publicBaseUrl === "string" ? body.publicBaseUrl : undefined,
          }),
        ),
      );
    }
    if (req.method === "POST" && path === "/v1/cloud/runner/interactive/claim") {
      const machine = await machineFromRequest(service, req);
      const claimed = await service.claimInteractiveSession(machine);
      if (!claimed) return json({ session: null });
      const launch = claimed.launch;
      return json({
        session: {
          sessionId: claimed.session.sessionId,
          profileId: launch.profileId,
          loginUrl: launch.loginUrl,
          mobile: launch.mobile,
          viewportWidth: launch.viewportWidth,
          viewportHeight: launch.viewportHeight,
          viewportDpr: launch.viewportDpr,
          x11Mode: launch.x11Mode,
          transport: launch.transport,
          streamOrigin: launch.streamOrigin,
          bundleId: launch.bundleId,
          bundleDownloadPath: claimed.bundleDownloadPath,
          bundleKey: claimed.bundleKey,
          bundleSource: launch.bundleSource ?? "",
          workspaceId: launch.workspaceId,
          imageVersion: launch.imageVersion,
        },
      });
    }
    const runnerSessionStatus =
      /^\/v1\/cloud\/runner\/sessions\/([^/]+)\/status\/?$/.exec(path);
    if (runnerSessionStatus && req.method === "GET") {
      const machine = await machineFromRequest(service, req);
      const session = await service.runnerSessionStatus(machine, decode(runnerSessionStatus[1]));
      const latestBundle = session.launchConfig
        ? await service.latestBundle(
            session.accountId,
            session.launchConfig.profileId,
            session.workspaceId,
          )
        : null;
      return json({
        sessionId: session.sessionId,
        state: session.state,
        phase: session.phase ?? "",
        stateStatus: session.stateStatus ?? "none",
        stateError: session.stateError ?? "",
        saveProgress: session.saveProgress ?? "",
        saveRetryRequestedAtMs: session.saveRetryRequestedAtMs ?? 0,
        latestBundleId: latestBundle?.bundleId ?? "",
        errorCode: session.errorCode ?? "",
        errorMessage: session.errorMessage ?? "",
        runnerClaimedAtMs: session.runnerClaimedAtMs ?? 0,
      });
    }
    const controlAuth = /^\/v1\/cloud\/runner\/sessions\/([^/]+)\/authorize\/?$/.exec(path);
    if (controlAuth && req.method === "POST") {
      const machine = await machineFromRequest(service, req);
      const body = await readJson(req);
      const token = String(body.token ?? "");
      try {
        const session = await service.authenticateSessionToken(decode(controlAuth[1]), token);
        if (session.machineId !== machine.machineId) {
          return fail("CLOUD_UNAUTHORIZED", "Session does not belong to this machine.", 403);
        }
        return json({ ok: true });
      } catch {
        return fail("CLOUD_UNAUTHORIZED", "Session is not active.", 401);
      }
    }

    const stateSync = /^\/v1\/cloud\/runner\/sessions\/([^/]+)\/state\/?$/.exec(path);
    if (stateSync && req.method === "POST") {
      const machine = await machineFromRequest(service, req);
      const body = await readJson(req);
      const bundleId = typeof body.bundleId === "string" ? body.bundleId.slice(0, 128) : "";
      const status = optionalText(body.status, 20);
      const stateError = optionalText(body.errorMessage ?? body.error, 300);
      const progress = optionalText(body.progress, 80);
      await service.markSessionState(
        machine,
        decode(stateSync[1]),
        bundleId,
        status,
        stateError,
        progress,
      );
      return json({ ok: true });
    }

    const sessionPhase = /^\/v1\/cloud\/runner\/sessions\/([^/]+)\/phase\/?$/.exec(path);
    if (sessionPhase && req.method === "POST") {
      const machine = await machineFromRequest(service, req);
      const body = await readJson(req);
      await service.markSessionPhase(
        machine,
        decode(sessionPhase[1]),
        optionalText(body.phase, 40),
        optionalText(body.errorCode, 80),
        optionalText(body.errorMessage, 300),
      );
      return json({ ok: true });
    }

    if (req.method === "POST" && path === "/v1/cloud/notifications") {
      const machine = await machineFromRequest(service, req);
      const body = await readJson(req);
      const title = String(body.title ?? "").trim().slice(0, 200);
      const message = String(body.body ?? "").trim().slice(0, 2_000);
      if (!title || !message) {
        return fail("CLOUD_INVALID_REQUEST", "Alert title and body are required.", 400);
      }
      const taskId = String(body.taskId ?? "").slice(0, 128);
      const stepSeq = Math.max(0, Number(body.stepSeq) || 0);
      const severity = body.severity === "critical" || body.severity === "warning" ? body.severity : "info";
      const alert = await createAlert(env, {
        accountId: machine.accountId,
        workspaceId: machine.workspaceId,
        kind: "workflow_alert",
        severity,
        taskId,
        title,
        body: message,
        deepLink: "/mobile/alerts",
        dedupeKey: `cloud-alert:${machine.machineId}:${taskId}:${stepSeq}:${title.slice(0, 80)}`,
      });
      if (!alert) return fail("ALERT_NOT_RECORDED", "The alert could not be recorded.", 502);
      await notifyAccount(env, machine.accountId, {
        data: {
          type: "alert",
          id: alert.id,
          title: alert.title,
          body: alert.body,
          severity: alert.severity,
          url: "/mobile/alerts",
        },
        options: { ttl: 86_400, urgency: severity === "critical" ? "high" : "normal", topic: `keres-alert-${taskId || alert.id}` },
      });
      return json({ ok: true, alertId: alert.id });
    }

    if (req.method === "GET" && path === "/v1/cloud/runner/bundle") {
      const machine = await machineFromRequest(service, req);
      return json({ bundle: await service.runnerBundle(machine) });
    }

    if (req.method === "POST" && path === "/v1/cloud/jobs/claim") {
      const machine = await machineFromRequest(service, req);
      const claimed = await service.claimJob(machine);
      if (!claimed) return json({ job: null });
      return json({
        job: {
          ...publicJob(claimed.job),
          jobToken: claimed.jobToken,
          bundleKey: claimed.bundleKey,
          downloadPath: claimed.job.bundleId
            ? `/v1/cloud/profiles/${encodeURIComponent(claimed.job.bundleId)}/download`
            : null,
          profileBundleId: claimed.profileBundleId || null,
          profileBundleKey: claimed.profileBundleKey,
          profileDownloadPath: claimed.profileBundleId
            ? `/v1/cloud/profiles/${encodeURIComponent(claimed.profileBundleId)}/download`
            : null,
          triggerVars: claimed.job.triggerVars ?? {},
          triggerEventId: claimed.job.triggerEventId ?? "",
        },
      });
    }
    const heartbeat = /^\/v1\/cloud\/jobs\/([^/]+)\/heartbeat\/?$/.exec(path);
    if (heartbeat && req.method === "POST") {
      const machine = await machineFromRequest(service, req);
      const body = await readJson(req);
      const jobId = decode(heartbeat[1]);
      await service.verifyJobToken(machine, jobId, jobTokenFrom(req));
      await service.heartbeat(machine, jobId, {
        phase: String(body.phase ?? "running").slice(0, 80),
        atMs: Number(body.atMs) || ctx.now(),
      });
      return json({ ok: true });
    }
    const result = /^\/v1\/cloud\/jobs\/([^/]+)\/result\/?$/.exec(path);
    if (result && req.method === "POST") {
      const machine = await machineFromRequest(service, req);
      const body = await readJson(req);
      const jobId = decode(result[1]);
      await service.verifyJobToken(machine, jobId, jobTokenFrom(req));
      const status = String(body.status ?? "");
      if (!isTerminalStatus(status)) {
        throw new CloudError("CLOUD_INVALID_REQUEST", "Invalid job status.", 400);
      }
      const input: JobResultInput = {
        status,
        startedAtMs: Number(body.startedAtMs) || 0,
        finishedAtMs: Number(body.finishedAtMs) || 0,
        summary: String(body.summary ?? "").slice(0, 500),
        errorCode: body.errorCode ? String(body.errorCode).slice(0, 80) : null,
        failureContext:
          body.failureContext && typeof body.failureContext === "object"
            ? (body.failureContext as Record<string, unknown>)
            : null,
      };
      return json(publicJob(await service.reportResult(machine, jobId, input)));
    }
    const sleep = /^\/v1\/cloud\/machines\/([^/]+)\/sleep\/?$/.exec(path);
    if (sleep && req.method === "POST") {
      const machine = await machineFromRequest(service, req);
      await service.machineSleep(machine);
      return json({ ok: true });
    }

    return fail("NOT_FOUND", "Unknown cloud endpoint.", 404);
  } catch (error) {
    if (error instanceof CloudError) {
      return fail(error.code, error.message, error.status);
    }
    console.error(
      "cloud_operation_failed",
      error instanceof Error ? error.message.slice(0, 400) : String(error).slice(0, 400),
    );
    return fail("CLOUD_PROVIDER_ERROR", "Cloud operation failed.", 502);
  }
}

function sessionClosedFailure(session: CloudSession): Response | null {
  if (session.state === "closed") {
    return fail("CLOUD_SESSION_CLOSED", "This cloud browser session has ended.", 410);
  }
  if (session.state === "expired") {
    return fail("CLOUD_SESSION_EXPIRED", "This cloud browser session expired.", 410);
  }
  return null;
}

function streamErrorStatus(code: string): number {
  if (code === "CLOUD_SESSION_CLOSED" || code === "CLOUD_SESSION_EXPIRED") return 410;
  if (code === "CLOUD_BROWSER_UNSUPPORTED" || code === "CLOUD_BROWSER_ENDPOINT_REQUIRED") {
    return 409;
  }
  return 503;
}

function resolveUpstreamBase(
  machine: CloudMachine,
  env: Env,
): { https: string; http: string } | null {
  if (machine.provider === "byo") {
    const raw = machine.publicBaseUrl ?? "";
    if (!raw) return null;
    let origin: string;
    try {
      origin = normalizePublicBaseUrl(raw);
    } catch {
      return null;
    }
    return { https: origin, http: origin };
  }
  if (machine.provider !== "fly") return null;
  const app = machine.workspaceAppName || env.FLY_APP_NAME;
  if (!app) return null;
  return { https: `https://${app}.fly.dev`, http: `http://${app}.fly.dev` };
}

function upstreamHeaders(req: Request, machine: CloudMachine): Headers {
  const headers = new Headers(req.headers);
  headers.delete("host");
  if (machine.provider === "fly" && !machine.workspaceAppName) {
    // A workspace app has one active machine and its own *.fly.dev host; the
    // cross-app instance header makes the Fly router hang. Shared-app machines
    // still need it to select the right instance.
    headers.set("fly-force-instance-id", machine.providerMachineId);
  } else {
    headers.delete("fly-force-instance-id");
  }
  if (machine.provider === "byo") {
    // Never forward control-plane credentials or proxy metadata to a
    // self-hosted runner. The session token is already in the query string.
    const removals: string[] = [];
    headers.forEach((_value, key) => {
      const name = key.toLowerCase();
      if (
        name === "cookie" ||
        name === "authorization" ||
        name.startsWith("cf-") ||
        name.startsWith("x-forwarded-") ||
        name.startsWith("x-keres-") ||
        name.startsWith("fly-")
      ) {
        removals.push(key);
      }
    });
    for (const key of removals) headers.delete(key);
  }
  return headers;
}

async function handleControlProxy(
  service: CloudService,
  req: Request,
  env: Env,
  url: URL,
  sessionId: string,
): Promise<Response> {
  const token = url.searchParams.get("token") ?? "";
  const session = await service.authenticateSessionToken(sessionId, token);
  const closed = sessionClosedFailure(session);
  if (closed) return closed;
  const machine = await service.getMachine(session.accountId, session.machineId);
  const availability = service.streamAvailability(session, machine, env.FLY_APP_NAME);
  if (!availability.available || !machine) {
    return fail(
      availability.code || "CLOUD_BROWSER_UNAVAILABLE",
      availability.message || "Native input is not available.",
      streamErrorStatus(availability.code),
    );
  }
  const base = resolveUpstreamBase(machine, env);
  if (!base) {
    return fail(
      "CLOUD_NOT_CONFIGURED",
      "Cloud browser streaming is not configured on this deployment.",
      503,
    );
  }
  const query =
    `?sessionId=${encodeURIComponent(sessionId)}&token=${encodeURIComponent(token)}`;
  const upstreamHttps = `${base.https}/control${query}`;
  const upstreamHttp = `${base.http}/control${query}`;
  const headers = upstreamHeaders(req, machine);
  let upstream: Response;
  try {
    upstream = await fetch(upstreamHttps, {
      method: "GET",
      headers,
      redirect: "manual",
    });
  } catch (error) {
    console.error("cloud_control_upstream_failed", machine.provider, String(error));
    throw error;
  }
  if (
    upstream.status !== 101 &&
    upstream.status >= 500 &&
    upstreamHttp !== upstreamHttps
  ) {
    // New workspace apps may still be provisioning their managed certificate.
    // The HTTP edge is up as soon as the shared ingress IP exists.
    try {
      upstream = await fetch(upstreamHttp, {
        method: "GET",
        headers,
        redirect: "manual",
      });
    } catch {
      // Keep the original response; the caller still gets a structured error.
    }
  }
  if (req.headers.get("upgrade")?.toLowerCase() === "websocket") {
    if (upstream.status !== 101 || !upstream.webSocket) {
      return fail("CLOUD_CONTROL_UNAVAILABLE", "Native input is not reachable.", 502);
    }
    await service.markSessionConnected(sessionId, token);
    return new Response(null, { status: 101, webSocket: upstream.webSocket });
  }
  return upstream;
}

const STREAM_RETRY_DELAYS_MS = [250, 500, 1000, 1500];

export function isStreamOriginAllowed(
  browserOrigin: string | null,
  requestOrigin: string,
): boolean {
  return !browserOrigin || browserOrigin === requestOrigin;
}

export function streamTokenFromProtocols(header: string | null): string {
  if (!header) return "";
  for (const raw of header.split(",")) {
    const protocol = raw.trim();
    if (!protocol.startsWith("selkies.token.")) continue;
    const encoded = protocol.slice("selkies.token.".length);
    try {
      const padded = encoded.replace(/-/g, "+").replace(/_/g, "/");
      const binary = atob(padded + "=".repeat((4 - (padded.length % 4)) % 4));
      const bytes = Uint8Array.from(binary, (value) => value.charCodeAt(0));
      return new TextDecoder().decode(bytes);
    } catch {
      return "";
    }
  }
  return "";
}

export function isTransientStreamStatus(status: number): boolean {
  return (
    status === 502 ||
    status === 503 ||
    status === 504 ||
    (status >= 520 && status <= 524)
  );
}

export async function fetchStreamUpstream(
  upstreamHttps: string,
  upstreamHttp: string,
  init: RequestInit,
  websocket: boolean,
  fetcher: typeof fetch = fetch,
  sleep: (ms: number) => Promise<void> = (ms) =>
    new Promise((resolve) => setTimeout(resolve, ms)),
): Promise<Response> {
  const method = (init.method ?? "GET").toUpperCase();
  const retryable = websocket || method === "GET" || method === "HEAD";
  let lastResponse: Response | null = null;
  let lastError: unknown = null;
  for (let attempt = 0; attempt <= STREAM_RETRY_DELAYS_MS.length; attempt += 1) {
    let response: Response | null = null;
    try {
      response = await fetcher(upstreamHttps, init);
    } catch (error) {
      lastError = error;
    }
    if (response && retryable && !websocket && response.status !== 101 && response.status >= 500) {
      try {
        const fallback = await fetcher(upstreamHttp, init);
        if (fallback.ok) response = fallback;
      } catch {
        // Keep the primary response and let the retry loop decide.
      }
    }
    if (response) {
      lastResponse = response;
      lastError = null;
    }
    const transient = response
      ? websocket
        ? response.status !== 101 && isTransientStreamStatus(response.status)
        : isTransientStreamStatus(response.status)
      : true;
    if (!retryable || !transient || attempt >= STREAM_RETRY_DELAYS_MS.length) break;
    await sleep(STREAM_RETRY_DELAYS_MS[attempt]);
  }
  if (!lastResponse) {
    throw lastError instanceof Error
      ? lastError
      : new Error("fly_stream_upstream_unavailable");
  }
  return lastResponse;
}

async function handleVncProxy(
  _ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  url: URL,
  sessionId: string,
  rest: string,
  keepPrefix = false,
): Promise<Response> {
  const websocket = req.headers.get("upgrade")?.toLowerCase() === "websocket";
  const browserOrigin = req.headers.get("origin");
  if (!isStreamOriginAllowed(browserOrigin, url.origin)) {
    if (websocket) console.warn("cloud_stream_ws_origin_rejected", sessionId);
    return fail("AUTH_FORBIDDEN", "Cross-origin browser streaming is not allowed.", 403);
  }
  const cookie = (req.headers.get("cookie") ?? "")
    .split(";")
    .map((part) => part.trim())
    .find((part) => part.startsWith("keres_cloud_session="));
  const queryToken = url.searchParams.get("token") ?? "";
  const cookieToken = cookie?.slice("keres_cloud_session=".length) ?? "";
  let token = queryToken || cookieToken;
  let tokenSource = queryToken ? "query" : cookieToken ? "cookie" : "none";
  if (!token && websocket) {
    const protocolToken = streamTokenFromProtocols(
      req.headers.get("sec-websocket-protocol"),
    );
    if (protocolToken) {
      token = protocolToken;
      tokenSource = "protocol";
    }
  }
  if (websocket) {
    console.log(
      "cloud_stream_ws_request",
      sessionId,
      tokenSource,
      browserOrigin ? "origin-present" : "origin-absent",
    );
  }
  const session = await service.authenticateSessionToken(sessionId, token);
  const closed = sessionClosedFailure(session);
  if (closed) return closed;
  const machine = await service.getMachine(session.accountId, session.machineId);
  const availability = service.streamAvailability(session, machine, env.FLY_APP_NAME);
  if (!availability.available || !machine) {
    return fail(
      availability.code || "CLOUD_BROWSER_UNAVAILABLE",
      availability.message || "Remote browser is not available.",
      streamErrorStatus(availability.code),
    );
  }
  const base = resolveUpstreamBase(machine, env);
  if (!base) {
    return fail(
      "CLOUD_NOT_CONFIGURED",
      "Cloud browser streaming is not configured on this deployment.",
      503,
    );
  }
  const upstreamPath = keepPrefix
    ? url.pathname
    : rest && rest !== "/"
      ? rest
      : "/vnc.html";
  const suffix = `${upstreamPath}${url.search}`;
  const upstreamHttps = `${base.https}${suffix}`;
  const upstreamHttp = `${base.http}${suffix}`;
  const headers = upstreamHeaders(req, machine);
  const init: RequestInit = {
    method: req.method,
    headers,
    body: req.method === "GET" || req.method === "HEAD" ? undefined : req.body,
    redirect: "manual",
  };
  let upstream: Response;
  try {
    upstream = await fetchStreamUpstream(upstreamHttps, upstreamHttp, init, websocket);
  } catch (error) {
    console.error("cloud_stream_upstream_failed", machine.provider, String(error));
    throw error;
  }
  if (websocket) {
    console.log(
      "cloud_stream_ws_upstream",
      sessionId,
      upstream.status,
      Boolean(upstream.webSocket),
    );
    if (upstream.status !== 101 || !upstream.webSocket) {
      console.error(
        "cloud_stream_ws_upstream_not_websocket",
        machine.provider,
        upstream.status,
      );
      return upstream;
    }
    await service.markSessionConnected(sessionId, token);
    return new Response(null, { status: 101, webSocket: upstream.webSocket });
  }
  const responseHeaders = new Headers(upstream.headers);
  responseHeaders.delete("content-security-policy");
  responseHeaders.delete("x-frame-options");
  const cookiePath = keepPrefix
    ? `/v1/cloud/sessions/${sessionId}/stream/`
    : `/v1/cloud/sessions/${sessionId}/vnc/`;
  responseHeaders.append(
    "set-cookie",
    `keres_cloud_session=${encodeURIComponent(token)}; Path=${cookiePath}; HttpOnly; Secure; SameSite=None`,
  );
  return new Response(upstream.body, {
    status: upstream.status,
    headers: responseHeaders,
  });
}
async function handleEnable(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
): Promise<Response> {
  const accountId = await sessionAccount(ctx, req, env);
  let entitlement = await ctx.entitlement(env, accountId);
  if (!entitlement?.cloudEnabled) {
    return fail(
      "UPGRADE_REQUIRED",
      "Keres Cloud is available on Plus and Pro. Upgrade to enable scheduled cloud runs.",
      403,
    );
  }
  const body = await readJson(req);
  const profileGroupId = requiredId(body.profileGroupId);
  const scope = await workspaceScope(
    ctx,
    accountId,
    typeof body.workspaceId === "string" ? body.workspaceId : "",
    "cloud.manage",
  );
  const region = String(body.region ?? "fra").slice(0, 32);
  const requestedPack = isCloudPack(body.cloudPack) ? body.cloudPack : null;
  if (requestedPack) {
    entitlement = (await updateCloudPack(env, accountId, requestedPack)) ?? entitlement;
  }
  const pack = requestedPack ?? entitlement.cloudPack ?? "balanced";
  const size = CLOUD_PACKS[pack].machineSize;
  const keyMode = body.keyMode === "escrow" ? "escrow" : "device";
  const alwaysOn = body.execution === "always_on";
  if (alwaysOn) {
    const slots = Math.max(0, Number(entitlement.alwaysOnSlots) || 0);
    const existingHere = (await service.status(accountId, scope.workspaceId)).machines.some(
      (machine) => machine.alwaysOn === true,
    );
    if (!existingHere) {
      const used = await service.alwaysOnCount(accountId);
      if (slots <= 0 || used >= slots) {
        return fail(
          "UPGRADE_REQUIRED",
          slots <= 0
            ? "Always-On workspaces need the monthly add-on. Add an Always-On workspace to keep watches running 24/7."
            : `Your plan includes ${slots} Always-On workspace${slots === 1 ? "" : "s"}. Add another for $19/mo, or use your own server.`,
          403,
        );
      }
    }
  }
  const machine = await service.enable(accountId, {
    mode: "managed",
    orgId: scope.orgId,
    workspaceId: scope.workspaceId,
    // Managed Cloud is ephemeral-only in production (ADR-080). Tests and
    // legacy callers may still request persistent explicitly.
    execution:
      alwaysOn
        ? "persistent"
        : env.CLOUD_EPHEMERAL_ONLY === "1" || body.execution === "ephemeral"
          ? "ephemeral"
          : "persistent",
    alwaysOn,
    profileGroupId,
    region,
    size,
    volumeGb: entitlement.volumeGb,
    keyMode,
    connectionMode: body.connectionMode === "fixed" ? "fixed" : "automatic",
  });
  return json(publicMachine(machine, entitlement.volumeGb ?? volumeGbFromEnv(env)));
}

async function handleStatus(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  url: URL,
): Promise<Response> {
  const accountId = await sessionAccount(ctx, req, env);
  const scope = await workspaceScope(
    ctx,
    accountId,
    url.searchParams.get("workspaceId") ?? "",
    "cloud.read",
  );
  const status = await service.status(accountId, scope.workspaceId);
  const entitlement = await ctx.entitlement(env, accountId);
  const pack = entitlement?.cloudPack ?? "balanced";
  const includedComputeMinutes = CLOUD_PACKS[pack].computeMinutes;
  const monthlyComputeQuantity = entitlement?.addonComputeQuantity ?? 0;
  const monthlyStorageQuantity = entitlement?.addonStorageQuantity ?? 0;
  const cloudFilesQuotaBytes =
    status.caps.cloudFilesQuotaBytes ?? entitlement?.cloudFilesQuotaBytes ?? 0;
  let cloudFilesUsageBytes = 0;
  if (env.CLOUD_BUNDLES) {
    try {
      cloudFilesUsageBytes = await cloudFilesUsage(env.CLOUD_BUNDLES, accountId);
    } catch {
      cloudFilesUsageBytes = 0;
    }
  }
  const profiles = await profileCatalog(env, accountId, scope.workspaceId).catch(() => []);
  const settings = await service.cloudSettings(accountId, scope.workspaceId);
  return json({
    enabled: status.machines.length > 0,
    settings,
    machines: status.machines.map((machine) => publicMachine(machine, machine.volumeGb)),
    profiles: profiles.map(({ profileId, profileName, engine }) => ({
      profileId,
      profileName,
      engine,
    })),
    jobs: status.jobs.map(publicJob),
    schedules: status.schedules.map(publicSchedule),
    usageMinutes: status.usageMinutes,
    usage: {
      ...status.usage,
      remainingMinutes: Math.max(0, status.caps.monthlyMinutes - status.usageMinutes),
    },
    periodStartMs: status.periodStartMs,
    caps: status.caps,
    runnerSchemaVersion: service.runnerSchemaVersion(),
    runnerCompatible: service.runnerCompatible(),
    addons: {
      pack,
      includedComputeMinutes,
      monthlyComputeQuantity,
      addonComputeMinutes: monthlyComputeQuantity * COMPUTE_ADDON_MINUTES,
      oneTimeComputeMinutes: entitlement?.addonComputeOnceMinutes ?? 0,
      oneTimeExpiresAtMs: entitlement?.addonOnceExpiresAtMs ?? 0,
      monthlyStorageQuantity,
      monthlyStorage: monthlyStorageQuantity > 0,
      storageAddonGb: monthlyStorageQuantity * STORAGE_ADDON_GB,
      oneTimeStorageUntilMs: entitlement?.addonStorageOnceUntilMs ?? 0,
      periodStartMs: status.periodStartMs,
      periodEndMs: entitlement?.cloudPeriodEndMs ?? 0,
      cloudFilesUsageBytes,
      cloudFilesQuotaBytes,
    },
  });
}

async function handleDisable(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
): Promise<Response> {
  const accountId = await sessionAccount(ctx, req, env);
  const body = await readJson(req);
  const scope = await workspaceScope(
    ctx,
    accountId,
    typeof body.workspaceId === "string" ? body.workspaceId : "",
    "cloud.manage",
  );
  const machineId = requiredId(body.machineId);
  const machine = await service.getMachine(accountId, machineId);
  if (!machine || (scope.workspaceId && machine.workspaceId !== scope.workspaceId)) {
    return fail("CLOUD_MACHINE_NOT_FOUND", "Machine not found.", 404);
  }
  await service.disable(accountId, machineId);
  return json({ ok: true });
}

async function handleRemove(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
): Promise<Response> {
  const accountId = await sessionAccount(ctx, req, env);
  const body = await readJson(req);
  const scope = await workspaceScope(
    ctx,
    accountId,
    typeof body.workspaceId === "string" ? body.workspaceId : "",
    "cloud.manage",
  );
  const machineId = requiredId(body.machineId);
  const machine = await service.getMachine(accountId, machineId);
  if (!machine || (scope.workspaceId && machine.workspaceId !== scope.workspaceId)) {
    return fail("CLOUD_MACHINE_NOT_FOUND", "Machine not found.", 404);
  }
  await service.remove(accountId, machineId);
  return json({ ok: true });
}

async function handleScheduleSync(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
): Promise<Response> {
  const accountId = await runnerOrCloudAccount(ctx, service, req, env);
  const body = await readJson(req);
  const scope = await workspaceScope(
    ctx,
    accountId,
    typeof body.workspaceId === "string" ? body.workspaceId : "",
    "cloud.manage",
  );
  const definition = parseScheduleDefinition(body.definition ?? body.schedule);
  const input: SyncScheduleInput = {
    orgId: scope.orgId,
    workspaceId: scope.workspaceId,
    taskId: requiredId(body.taskId),
    taskName: optionalText(body.taskName, 120),
    scheduleLabel: optionalText(body.scheduleLabel, 160),
    profileGroupId: requiredId(body.profileGroupId),
    recurrence: String(body.recurrence ?? "daily").slice(0, 40),
    periodMs: nonNegativeInt(body.periodMs),
    runAtMs: nonNegativeInt(body.runAtMs),
    endAtMs:
      body.endAtMs === null || body.endAtMs === undefined ? null : nonNegativeInt(body.endAtMs),
    timezone: String(definition?.timezone ?? body.timezone ?? "UTC").slice(0, 80),
    missedPolicy: body.missedPolicy === "run_on_recovery" ? "run_on_recovery" : "skip",
    definition,
    alertPolicy:
      body.alertPolicy && typeof body.alertPolicy === "object"
        ? (body.alertPolicy as Record<string, unknown>)
        : null,
  };
  return json(await service.syncSchedule(accountId, input));
}

async function handleRunNow(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
): Promise<Response> {
  const accountId = await cloudAccount(ctx, req, env);
  const body = await readJson(req);
  const scope = await workspaceScope(
    ctx,
    accountId,
    typeof body.workspaceId === "string" ? body.workspaceId : "",
    "cloud.run",
  );
  const job = await service.runNow(
    accountId,
    requiredId(body.taskId),
    requiredId(body.profileGroupId),
    optionalText(body.taskName, 120),
    scope.workspaceId,
  );
  return json(publicJob(job));
}

async function handleProfileSync(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  _url: URL,
): Promise<Response> {
  const accountId = await runnerOrCloudAccount(ctx, service, req, env);
  const body = await readJson(req);
  const scope = await workspaceScope(
    ctx,
    accountId,
    typeof body.workspaceId === "string" ? body.workspaceId : "",
    "cloud.manage",
  );
  const keyMode = body.keyMode === "escrow" ? "escrow" : "device";
  const envelope = body.keyEnvelope as SyncBundleInput["keyEnvelope"] | undefined;
  if (keyMode === "escrow" && !body.dataKeyB64) {
    return fail("CLOUD_INVALID_REQUEST", "Escrow sync requires a data key.", 400);
  }
  const bundle = await service.syncBundle(accountId, {
    orgId: scope.orgId,
    workspaceId: scope.workspaceId,
    profileGroupId: requiredId(body.profileGroupId),
    revision: nonNegativeInt(body.revision),
    sha256: String(body.sha256 ?? "").slice(0, 128),
    bytes: nonNegativeInt(body.bytes),
    objectKey: "",
    keyMode,
    dataKeyB64: body.dataKeyB64 ? String(body.dataKeyB64).slice(0, 256) : undefined,
    keyEnvelope: envelope ? { ...envelope, createdAtMs: ctx.now(), revokedAtMs: null } : undefined,
    source: body.source === "cloud" ? "cloud" : "desktop",
    bundleScope: body.bundleScope === "profile" ? "profile" : "workspace",
    baseBundleId: typeof body.baseBundleId === "string" ? body.baseBundleId.slice(0, 128) : "",
  });
  return json({
    bundleId: bundle.bundleId,
    uploadPath: `/v1/cloud/profiles/${encodeURIComponent(bundle.bundleId)}/upload`,
    downloadPath: `/v1/cloud/profiles/${encodeURIComponent(bundle.bundleId)}/download`,
    uploadUrl: `${publicOrigin(req, env)}/v1/cloud/profiles/${encodeURIComponent(bundle.bundleId)}/upload`,
  });
}

async function handleBundleUpload(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  bundleId: string,
): Promise<Response> {
  const accountId = await runnerOrSessionAccount(ctx, service, req, env);
  const bundle = await service.getBundle(accountId, bundleId);
  if (!bundle) return fail("CLOUD_JOB_NOT_FOUND", "Bundle not found.", 404);
  const storage = env.CLOUD_BUNDLES;
  if (!storage) {
    return fail("CLOUD_NOT_CONFIGURED", "Bundle storage is not configured.", 503);
  }
  const length = Number(req.headers.get("content-length") ?? 0);
  if (!req.body || !Number.isFinite(length) || length <= 0 || length > MAX_SINGLE_UPLOAD_BYTES) {
    return fail(
      "CLOUD_INVALID_REQUEST",
      "Use multipart upload for bundles larger than 90 MB.",
      400,
    );
  }
  const key = bundleKey(accountId, bundleId);
  await storage.put(key, req.body, {
    httpMetadata: { contentType: "application/octet-stream" },
    customMetadata: { sha256: bundle.sha256, revision: String(bundle.revision) },
  });
  await service.completeBundleUpload(accountId, bundleId, key, length);
  const uploadSessionId = new URL(req.url).searchParams.get("sessionId") ?? "";
  if (uploadSessionId) {
    await service.ackSessionSaved(accountId, uploadSessionId, bundleId);
  }
  return json({ ok: true, bytes: length });
}

async function handleBundleUploadStart(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  bundleId: string,
): Promise<Response> {
  const accountId = await runnerOrSessionAccount(ctx, service, req, env);
  const bundle = await service.getBundle(accountId, bundleId);
  if (!bundle) return fail("CLOUD_JOB_NOT_FOUND", "Bundle not found.", 404);
  const storage = env.CLOUD_BUNDLES;
  if (!storage) return fail("CLOUD_NOT_CONFIGURED", "Bundle storage is not configured.", 503);
  const upload = await storage.createMultipartUpload(bundleKey(accountId, bundleId), {
    httpMetadata: { contentType: "application/octet-stream" },
    customMetadata: { sha256: bundle.sha256, revision: String(bundle.revision) },
  });
  return json({ uploadId: upload.uploadId });
}

async function handleBundleUploadPart(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  bundleId: string,
  url: URL,
): Promise<Response> {
  const accountId = await runnerOrSessionAccount(ctx, service, req, env);
  const bundle = await service.getBundle(accountId, bundleId);
  if (!bundle) return fail("CLOUD_JOB_NOT_FOUND", "Bundle not found.", 404);
  const storage = env.CLOUD_BUNDLES;
  if (!storage) return fail("CLOUD_NOT_CONFIGURED", "Bundle storage is not configured.", 503);
  const uploadId = url.searchParams.get("uploadId") ?? "";
  const partNumber = Number(url.searchParams.get("partNumber") ?? 0);
  const length = Number(req.headers.get("content-length") ?? 0);
  if (
    !uploadId ||
    !Number.isInteger(partNumber) ||
    partNumber < 1 ||
    partNumber > 10_000 ||
    !req.body ||
    length <= 0 ||
    length > MAX_PART_BYTES
  ) {
    return fail("CLOUD_INVALID_REQUEST", "Invalid upload part.", 400);
  }
  const upload = storage.resumeMultipartUpload(bundleKey(accountId, bundleId), uploadId);
  const part = await upload.uploadPart(partNumber, req.body);
  return json({ partNumber: part.partNumber, etag: part.etag });
}

async function handleBundleUploadComplete(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  bundleId: string,
): Promise<Response> {
  const accountId = await runnerOrSessionAccount(ctx, service, req, env);
  const bundle = await service.getBundle(accountId, bundleId);
  if (!bundle) return fail("CLOUD_JOB_NOT_FOUND", "Bundle not found.", 404);
  const storage = env.CLOUD_BUNDLES;
  if (!storage) return fail("CLOUD_NOT_CONFIGURED", "Bundle storage is not configured.", 503);
  const body = await readJson(req);
  const uploadId = String(body.uploadId ?? "");
  const parts = Array.isArray(body.parts) ? body.parts : [];
  if (!uploadId || parts.length === 0 || parts.length > 10_000) {
    return fail("CLOUD_INVALID_REQUEST", "Invalid multipart completion.", 400);
  }
  const normalized = parts.map((item) => {
    const row = item as Record<string, unknown>;
    return { partNumber: Number(row.partNumber), etag: String(row.etag ?? "") };
  });
  if (normalized.some((part) => !part.partNumber || !part.etag)) {
    return fail("CLOUD_INVALID_REQUEST", "Invalid multipart completion.", 400);
  }
  const upload = storage.resumeMultipartUpload(bundleKey(accountId, bundleId), uploadId);
  const object = await upload.complete(normalized);
  const key = bundleKey(accountId, bundleId);
  await service.completeBundleUpload(accountId, bundleId, key, object.size);
  const uploadSessionId = new URL(req.url).searchParams.get("sessionId") ?? "";
  if (uploadSessionId) {
    await service.ackSessionSaved(accountId, uploadSessionId, bundleId);
  }
  return json({ ok: true, bytes: object.size });
}

async function handleBundleDownload(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  bundleId: string,
): Promise<Response> {
  const accountId = await runnerOrSessionAccount(ctx, service, req, env);
  const bundle = await service.getBundle(accountId, bundleId);
  if (!bundle) return fail("CLOUD_JOB_NOT_FOUND", "Bundle not found.", 404);
  const storage = env.CLOUD_BUNDLES;
  if (!storage) {
    return fail("CLOUD_NOT_CONFIGURED", "Bundle storage is not configured.", 503);
  }
  const object = await storage.get(bundleKey(accountId, bundleId));
  if (!object) return fail("CLOUD_JOB_NOT_FOUND", "Bundle object not found.", 404);
  return new Response(object.body, {
    headers: {
      "content-type": "application/octet-stream",
      "content-length": String(object.size),
      "x-keres-sha256": bundle.sha256,
    },
  });
}

function mobileViewport(
  body: Record<string, unknown>,
  maxWidth = 1024,
  maxHeight = 1200,
): { width: number; height: number } | null {
  const width = Number(body.viewportWidth);
  const height = Number(body.viewportHeight);
  if (!Number.isFinite(width) || !Number.isFinite(height)) return null;
  return {
    width: Math.round(Math.min(maxWidth, Math.max(320, width))),
    height: Math.round(Math.min(maxHeight, Math.max(360, height))),
  };
}

async function handleRemoteLogin(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  _url: URL,
): Promise<Response> {
  const accountId = await cloudAccount(ctx, req, env);
  const body = await readJson(req);
  const scope = await workspaceScope(
    ctx,
    accountId,
    typeof body.workspaceId === "string" ? body.workspaceId : "",
    "cloud.run",
  );
  const machineId = requiredId(body.machineId);
  const machine = await service.getMachine(accountId, machineId);
  if (!machine || (scope.workspaceId && machine.workspaceId !== scope.workspaceId)) {
    return fail("CLOUD_MACHINE_NOT_FOUND", "Machine not found.", 404);
  }
  const profileId = String(body.profileId ?? machine.profileGroupId).slice(0, 128);
  const loginUrl = String(body.loginUrl ?? "about:blank").slice(0, 2048);
  const mobile = body.mobile === true;
  if (!/^https?:\/\//i.test(loginUrl) && loginUrl !== "about:blank") {
    return fail("CLOUD_INVALID_REQUEST", "loginUrl must be an http(s) URL.", 400);
  }
  const requestedViewport = mobileViewport(body);
  const viewport = mobile
    ? requestedViewport ?? { width: 393, height: 792 }
    : mobileViewport(body, 2560, 1600);
  const requestedDpr = Number(body.viewportDpr);
  const viewportDpr =
    mobile && Number.isFinite(requestedDpr) && requestedDpr > 0
      ? Math.round(Math.min(4, Math.max(1, requestedDpr)) * 100) / 100
      : mobile
        ? 2.75
        : 1;
  const profiles = await profileCatalog(env, accountId, machine.workspaceId);
  const engine = profiles.find((entry) => entry.profileId === profileId)?.engine ?? "";
  const transport = env.CLOUD_STREAM_TRANSPORT === "selkies" ? "selkies" : "novnc";
  const x11Mode =
    transport === "selkies" ||
    engine.includes("gecko") ||
    engine.includes("camoufox")
      ? "xvfb"
      : "tigervnc";
  const origin = publicOrigin(req, env);
  const created = await service.createRemoteLogin(
    accountId,
    machineId,
    profileId,
    loginUrl,
    mobile,
    viewport,
    x11Mode,
    transport,
    origin,
    viewportDpr,
  );
  const sessionId = encodeURIComponent(created.session.sessionId);
  const cloudToken = encodeURIComponent(created.token);
  const controlUrl =
    `${origin.replace(/^http/i, "ws")}/v1/cloud/sessions/${sessionId}/control` +
    `?token=${cloudToken}`;
  if (transport === "selkies") {
    const streamQuery = new URLSearchParams({ token: created.token });
    // Desktop uses direct pointer events; phone sessions default to trackpad.
    streamQuery.set("keresTrackpad", mobile ? "1" : "0");
    const streamUrl = `${origin}/v1/cloud/sessions/${sessionId}/stream/?${streamQuery.toString()}`;
    return json({
      sessionId: created.session.sessionId,
      profileId,
      transport,
      streamUrl,
      viewUrl: streamUrl,
      websocketUrl: "",
      wsUrl: "",
      controlUrl,
      token: created.token,
      expiresAtMs: created.session.expiresAtMs,
    });
  }
  // noVNC builds its WebSocket URL as `<scheme>://<host>[:port]/<path>`, so
  // `path` must be the full Worker-relative proxy path, not the upstream
  // `websockify` name. A bare `websockify` connects to the site root and fails.
  const vncPath = `v1/cloud/sessions/${sessionId}/vnc/websockify?token=${created.token}`;
  const viewUrl =
    `${origin}/v1/cloud/sessions/${sessionId}/vnc/vnc.html?token=${cloudToken}` +
    `&path=${encodeURIComponent(vncPath)}&resize=scale&autoconnect=true&reconnect=true`;
  const websocketUrl =
    `${origin.replace(/^http/i, "ws")}/v1/cloud/sessions/${sessionId}/vnc/websockify` +
    `?token=${cloudToken}`;
  return json({
    sessionId: created.session.sessionId,
    profileId,
    transport,
    viewUrl,
    websocketUrl,
    wsUrl: websocketUrl,
    controlUrl,
    token: created.token,
    expiresAtMs: created.session.expiresAtMs,
  });
}

async function handleUsage(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
  url: URL,
): Promise<Response> {
  const accountId = await sessionAccount(ctx, req, env);
  const scope = await workspaceScope(
    ctx,
    accountId,
    url.searchParams.get("workspaceId") ?? "",
    "cloud.read",
  );
  const usage = await service.usage(accountId, scope.workspaceId);
  const periodStartMs = await service.periodStartFor(accountId);
  return json({
    periodStartMs,
    minutesUsed: usage.minutesUsed,
    jobMinutes: usage.jobMinutes,
    interactiveMinutes: usage.interactiveMinutes,
    minutesCap: (await service.capsForAccount(accountId)).monthlyMinutes,
    entries: usage.entries,
  });
}

async function cloudAccount(ctx: CloudRequestContext, req: Request, env: Env): Promise<string> {
  const accountId = await sessionAccount(ctx, req, env);
  const entitlement = await ctx.entitlement(env, accountId);
  if (!entitlement?.cloudEnabled) {
    throw new CloudError(
      "UPGRADE_REQUIRED",
      "Keres Cloud is available on Pro. Upgrade to enable cloud runs.",
      403,
    );
  }
  return accountId;
}
async function sessionAccount(ctx: CloudRequestContext, req: Request, env: Env): Promise<string> {
  // Desktop/CLI use a bearer session; Keres Remote uses its opaque cookie.
  const accountId = await ctx.verifySession(req, env);
  if (!accountId) throw new CloudError("AUTH_FORBIDDEN", "Sign in required.", 401);
  return accountId;
}

async function runnerOrCloudAccount(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
): Promise<string> {
  const token = bearerToken(req);
  if (token) {
    try {
      const machine = await service.authenticateMachine(token);
      return machine.accountId;
    } catch (error) {
      if (!(error instanceof CloudError)) throw error;
    }
  }
  return cloudAccount(ctx, req, env);
}

async function runnerOrSessionAccount(
  ctx: CloudRequestContext,
  service: CloudService,
  req: Request,
  env: Env,
): Promise<string> {
  const token = bearerToken(req);
  if (!token) throw new CloudError("CLOUD_UNAUTHORIZED", "Token required.", 401);
  try {
    const machine = await service.authenticateMachine(token);
    return machine.accountId;
  } catch (error) {
    if (!(error instanceof CloudError)) throw error;
    const accountId = await ctx.verifySession(req, env);
    if (!accountId) throw error;
    return accountId;
  }
}

async function machineFromRequest(service: CloudService, req: Request): Promise<CloudMachine> {
  const token = bearerToken(req);
  if (!token) throw new CloudError("CLOUD_UNAUTHORIZED", "Machine token required.", 401);
  return service.authenticateMachine(token);
}

function jobTokenFrom(req: Request): string {
  return req.headers.get("x-keres-job-token") ?? "";
}

async function cloudFilesQuotaFor(
  ctx: CloudRequestContext,
  env: Env,
  accountId: string,
): Promise<number> {
  const entitlement = await ctx.entitlement(env, accountId);
  return entitlement?.cloudFilesQuotaBytes ?? cloudFilesQuota(env.CLOUD_FILES_QUOTA_BYTES);
}

function volumeGbFromEnv(env: Env): number {
  const value = Number(env.KERES_CLOUD_VOLUME_GB);
  return Number.isFinite(value) && value > 0 ? Math.floor(value) : 3;
}

function machineSpecs(machine: CloudMachine, volumeGb: number): Record<string, unknown> {
  const cpu =
    machine.size === "light"
      ? { cpus: 1, memoryMb: 1024 }
      : machine.size === "heavy"
        ? { cpus: 2, memoryMb: 4096 }
        : machine.size === "custom"
          ? { cpus: 0, memoryMb: 0 }
          : { cpus: 1, memoryMb: 2048 };
  return {
    cpu: cpu.cpus > 0 ? `${cpu.cpus} shared vCPU` : "Your hardware",
    memoryMb: cpu.memoryMb,
    storageGb: machine.provider === "byo" ? 0 : machine.volumeGb || volumeGb,
    region: machine.region,
  };
}

function publicMachine(machine: CloudMachine, volumeGb = 3): Record<string, unknown> {
  return {
    machineId: machine.machineId,
    orgId: machine.orgId,
    workspaceId: machine.workspaceId,
    provider: machine.provider,
    profileGroupId: machine.profileGroupId,
    region: machine.region,
    size: machine.size,
    volumeGb: machine.volumeGb,
    keyMode: machine.keyMode,
    connectionMode: machine.connectionMode ?? "automatic",
    fixedIp: machine.fixedIp ?? "",
    publicBaseUrl: machine.provider === "byo" ? machine.publicBaseUrl ?? "" : "",
    browserStreaming: machine.provider === "byo" ? Boolean(machine.publicBaseUrl) : true,
    state: machine.state,
    alwaysOn: machine.alwaysOn === true,
    imageVersion: machine.imageVersion,
    runnerVersion: machine.runnerVersion,
    taskSchemaVersion: machine.taskSchemaVersion,
    readyAtMs: machine.readyAtMs,
    lastWakeAtMs: machine.lastWakeAtMs,
    lastSleepAtMs: machine.lastSleepAtMs,
    createdAtMs: machine.createdAtMs,
    specs: machineSpecs(machine, volumeGb),
  };
}

function requireCloudStorage(env: Env): R2Bucket {
  if (!env.CLOUD_BUNDLES) {
    throw new CloudError(
      "CLOUD_NOT_CONFIGURED",
      "Cloud file storage is not configured on this deployment.",
      503,
    );
  }
  return env.CLOUD_BUNDLES;
}

async function handleCloudFileDownload(
  storage: R2Bucket,
  accountId: string,
  workspaceId: string,
  path: string,
): Promise<Response> {
  const { object, path: cleanPath } = await getCloudFile(
    storage,
    accountId,
    workspaceId,
    path,
  );
  const name = cleanPath.slice(cleanPath.lastIndexOf("/") + 1);
  const encoded = encodeURIComponent(name);
  const storedType = object.httpMetadata?.contentType ?? "";
  const contentType =
    !storedType || storedType === "application/octet-stream"
      ? contentTypeFor(cleanPath)
      : storedType;
  const inline = /^(image\/|application\/pdf|text\/)/i.test(contentType);
  return new Response(object.body, {
    headers: {
      "content-type": contentType,
      "content-length": String(object.size),
      "content-disposition": `${inline ? "inline" : "attachment"}; filename="download"; filename*=UTF-8''${encoded}`,
      "x-content-type-options": "nosniff",
      "cache-control": "private, no-store",
    },
  });
}

async function cleanupJobArtifacts(
  env: Env,
  accountId: string,
  machineWorkspaceId: string,
  jobs: CloudJob[],
): Promise<void> {
  const storage = env.CLOUD_BUNDLES;
  if (!storage) return;
  const paths = new Set<string>();
  for (const job of jobs) {
    const context = job.failureContext as Record<string, unknown> | null | undefined;
    if (!context) continue;
    const workspaceId = job.workspaceId || machineWorkspaceId;
    if (typeof context.screenshotPath === "string" && context.screenshotPath) {
      paths.add(`${workspaceId}\u0000${context.screenshotPath}`);
    }
    if (typeof context.executionId === "string" && context.executionId) {
      paths.add(`${workspaceId}\u0000failures/${context.executionId}.png`);
      paths.add(`${workspaceId}\u0000failures/${context.executionId}.json`);
    }
  }
  for (const entry of paths) {
    const [workspaceId, path] = entry.split("\u0000");
    if (!workspaceId || !path) continue;
    try {
      await deleteCloudPath(storage, accountId, workspaceId, path);
    } catch {
      // A missing/already-deleted artifact must not block run history cleanup.
    }
  }
}

function publicSchedule(schedule: {
  scheduleId: string;
  taskId: string;
  taskName: string;
  scheduleLabel: string;
  profileGroupId: string;
  recurrence: string;
  periodMs: number;
  runAtMs: number;
  wakeAtMs: number;
  endAtMs: number | null;
  timezone: string;
  missedPolicy: string;
  state: string;
  lastFiredAtMs: number;
  lastError: string;
  missedCount: number;
  alertPolicy?: Record<string, unknown> | null;
}): Record<string, unknown> {
  return {
    scheduleId: schedule.scheduleId,
    taskId: schedule.taskId,
    taskName: schedule.taskName,
    scheduleLabel: schedule.scheduleLabel,
    profileGroupId: schedule.profileGroupId,
    recurrence: schedule.recurrence,
    periodMs: schedule.periodMs,
    runAtMs: schedule.runAtMs,
    wakeAtMs: schedule.wakeAtMs,
    endAtMs: schedule.endAtMs,
    timezone: schedule.timezone,
    missedPolicy: schedule.missedPolicy,
    state: schedule.state,
    lastFiredAtMs: schedule.lastFiredAtMs,
    lastError: schedule.lastError,
    missedCount: schedule.missedCount,
    alertPolicy: schedule.alertPolicy ?? null,
  };
}

function publicJob(job: CloudJob): Record<string, unknown> {
  return {
    jobId: job.jobId,
    orgId: job.orgId,
    workspaceId: job.workspaceId,
    machineId: job.machineId,
    taskId: job.taskId,
    taskName: job.taskName,
    scheduleLabel: job.scheduleLabel,
    occurrenceId: job.occurrenceId,
    kind: job.kind,
    state: job.state,
    bundleId: job.bundleId,
    deadlineMs: job.deadlineMs,
    notBeforeMs: job.notBeforeMs,
    createdAtMs: job.createdAtMs,
    startedAtMs: job.startedAtMs,
    finishedAtMs: job.finishedAtMs,
    errorCode: job.errorCode,
    summary: job.summary,
    progressPhase: job.progressPhase ?? "",
    progressUpdatedAtMs: job.progressUpdatedAtMs ?? 0,
    failureContext: job.failureContext ?? null,
    triggerId: job.triggerId ?? "",
  };
}

function publicSession(session: {
  sessionId: string;
  state: string;
  expiresAtMs: number;
  stateBundleId?: string;
  stateSyncedAtMs?: number;
  stateStatus?: string;
  stateError?: string;
  stateSavedAtMs?: number;
  phase?: string;
  errorCode?: string;
  errorMessage?: string;
  streamAvailable?: boolean;
  streamErrorCode?: string;
  streamErrorMessage?: string;
  saveProgress?: string;
  saveRetryAvailable?: boolean;
}) {
  return {
    sessionId: session.sessionId,
    state: session.state,
    phase: session.phase ?? "",
    errorCode: session.errorCode ?? "",
    errorMessage: session.errorMessage ?? "",
    expiresAtMs: session.expiresAtMs,
    stateBundleId: session.stateBundleId ?? "",
    stateSyncedAtMs: session.stateSyncedAtMs ?? 0,
    stateStatus: session.stateStatus ?? "none",
    stateError: session.stateError ?? "",
    stateSavedAtMs: session.stateSavedAtMs ?? 0,
    saveProgress: session.saveProgress ?? "",
    saveRetryAvailable: session.saveRetryAvailable === true,
    streamAvailable: session.streamAvailable !== false,
    streamErrorCode: session.streamErrorCode ?? "",
    streamErrorMessage: session.streamErrorMessage ?? "",
  };
}

async function publicSessionResponse(
  service: CloudService,
  env: Env,
  session: CloudSession,
  now: () => number,
): Promise<Record<string, unknown>> {
  let machine = null;
  if (session.accountId && session.machineId) {
    machine = await service.getMachine(session.accountId, session.machineId);
  }
  const availability = service.streamAvailability(session, machine, env.FLY_APP_NAME);
  const retryAge =
    now() - (session.saveProgressAtMs || session.closedAtMs || session.createdAtMs);
  const saveRetryAvailable =
    session.stateStatus === "failed" &&
    Boolean(machine) &&
    retryAge <= CLOUD_SAVE_RETRY_GRACE_MS;
  return publicSession({
    ...session,
    streamAvailable: availability.available,
    streamErrorCode: availability.code,
    streamErrorMessage: availability.message,
    saveProgress: session.saveProgress,
    saveRetryAvailable,
  });
}

function bundleKey(accountId: string, bundleId: string): string {
  return `cloud/${accountId}/${bundleId}.bin`;
}

function requiredId(value: unknown): string {
  if (typeof value !== "string" || !/^[A-Za-z0-9:._-]{1,128}$/.test(value)) {
    throw new CloudError("CLOUD_INVALID_REQUEST", "Invalid identifier.", 400);
  }
  return value;
}

function optionalText(value: unknown, max: number): string {
  return typeof value === "string" ? value.trim().slice(0, max) : "";
}

function numberOrNull(value: unknown): number | null {
  if (value === null || value === undefined || value === "") return null;
  const number = Number(value);
  return Number.isFinite(number) ? Math.floor(number) : null;
}

function parseScheduleDefinition(value: unknown): SyncScheduleInput["definition"] {
  if (!isPlausibleScheduleDefinition(value)) return null;
  const definition = value as unknown as Record<string, unknown>;
  const days = Array.isArray(definition.daysOfWeek)
    ? definition.daysOfWeek
        .map((day) => Number(day))
        .filter((day) => Number.isInteger(day) && day >= 0 && day <= 6)
    : [];
  return {
    kind: definition.kind as CloudScheduleDefinition["kind"],
    timezone: optionalText(definition.timezone, 80) || "UTC",
    utcOffsetMinutes: numberOrNull(definition.utcOffsetMinutes) ?? undefined,
    runAtMs: numberOrNull(definition.runAtMs),
    hour: numberOrNull(definition.hour),
    minute: numberOrNull(definition.minute),
    daysOfWeek: days,
    dayOfMonth: numberOrNull(definition.dayOfMonth),
    monthPolicy: definition.monthPolicy === "run_last_day" ? "run_last_day" : "skip",
    intervalMs: numberOrNull(definition.intervalMs),
    anchorMs: numberOrNull(definition.anchorMs),
    cronExpr: optionalText(definition.cronExpr, 120) || null,
    startAtMs: numberOrNull(definition.startAtMs),
    endAtMs: numberOrNull(definition.endAtMs),
  };
}

function nonNegativeInt(value: unknown): number {
  const number = Number(value);
  if (!Number.isFinite(number) || number < 0) {
    throw new CloudError("CLOUD_INVALID_REQUEST", "Invalid number.", 400);
  }
  return Math.floor(number);
}

async function readJson(req: Request): Promise<Record<string, unknown>> {
  try {
    const body = await req.json();
    if (!body || typeof body !== "object") {
      throw new CloudError("CLOUD_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    return body as Record<string, unknown>;
  } catch (error) {
    if (error instanceof CloudError) throw error;
    throw new CloudError("CLOUD_INVALID_REQUEST", "Request body must be JSON.", 400);
  }
}

function isTerminalStatus(value: string): value is CloudJob["state"] {
  return ["completed", "failed", "needs_login", "needs_unlock", "cancelled", "missed"].includes(
    value,
  );
}

function decode(value: string): string {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}
