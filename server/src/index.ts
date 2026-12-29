// Keres Backend Platform Worker (Stage 27).
// Boundary: Keres Desktop --HTTPS--> this Worker --service role--> Supabase.
// Service data only (identity, devices, entitlements, subscriptions).
// Never workspace data (profiles, tasks, memory, cookies, files).

import { entitlementForPlan } from "./entitlements.js";
import {
  createKvBroadcastStore,
  createMemoryBroadcastStore,
  parseSlice,
  sanitizeBroadcast,
  visibleTo,
  type BroadcastStore,
} from "./notifications.js";
import {
  accountAnomalies,
  adminAuthorized,
  deleteAdminAccount,
  deleteAdminInstall,
  fetchAuditTail,
  fetchSuspension,
  getAdminAccount,
  listAdminAccounts,
  setAccountPlan,
  setSuspended,
} from "./admin.js";
import {
  billingSuccessPage,
  callbackPage,
  landingPage,
  signedInPage,
  signInPage,
} from "./portal.js";
import { deviceAlerts, MemoryDeviceRegistry, type DeviceRegistry } from "./devices.js";
import {
  MemoryTelemetryStore,
  SupabaseTelemetryStore,
  validInstallId,
  type TelemetryStore,
} from "./telemetry.js";
import {
  bearerToken,
  fail,
  FREE_DEVICE_CAP,
  FREE_PROFILE_CAP,
  json,
  LINK_TTL_MS,
  newLinkId,
  validDeviceId,
  validLinkId,
} from "./security.js";
import {
  createMemoryLinkStore,
  createKvLinkStore,
  type LinkStore,
  type PendingLink,
} from "./store.js";
import { configured, ensureAccount, fetchEntitlement, SupabaseDeviceRegistry } from "./supabase.js";
import {
  sendMagicLink,
  validateSessionTokens,
  validEmail,
  verifyCallbackToken,
  verifyCaller,
} from "./supabase-auth.js";
import type { Env, PollResponse, SignInLinkResponse } from "./types.js";
import { handleCloudRequest } from "./cloud/handlers.js";
import { handleIntegrationsRequest } from "./integrations/proxy.js";
import { handleTriggerRequest } from "./triggers/handlers.js";
import { MemoryTriggerStore, SupabaseTriggerStore, type TriggerStore } from "./triggers/store.js";
import { EnrolledNodeProvider, FlyProvider, type CloudProvider } from "./cloud/provider.js";
import { CLOUD_TASK_SCHEMA_VERSION, CloudService } from "./cloud/service.js";
import { DEFAULT_CAPS } from "./cloud/model.js";
import { SupabaseCloudStore } from "./cloud/store.js";
import { createPwaGateway, pwaAccountId } from "./pwa/handlers.js";
import { notifyBroadcast } from "./pwa/push.js";
import { onRunStarted, onRunTerminal } from "./pwa/alerts.js";
import { createTenancyGateway } from "./tenancy/handlers.js";
import { MemoryTenancyStore, SupabaseTenancyStore, type TenancyStore } from "./tenancy/store.js";
import { TenancyError, TenancyService } from "./tenancy/service.js";
import { availabilityState } from "./tenancy/model.js";
import { createClientAccessGateway } from "./client/handlers.js";
import { ClientAccessService } from "./client/service.js";
import {
  MemoryClientAccessStore,
  SupabaseClientAccessStore,
  type ClientAccessStore,
} from "./client/store.js";
import {
  MemoryAnnouncementStore,
  SupabaseAnnouncementStore,
  type AnnouncementStore,
} from "./announcements.js";
import { createAnnouncementGateway } from "./announcements-handlers.js";
import {
  CreditService,
  MemoryCreditStore,
  SupabaseCreditStore,
  DEFAULT_MARKUP,
  PASS_THROUGH_MARKUP,
  computeHoldCredits,
  type CreditStore,
} from "./billing/credits.js";
import { createCreditGateway } from "./billing/credits-handlers.js";
import { createLlmGateway } from "./integrations/llm-handlers.js";
import { BillingService } from "./billing/service.js";
import { createBillingGateway } from "./billing/handlers.js";
import { PLAN_CLOUD_FILES_BYTES } from "./cloud/packs.js";
import {
  addOrgCredits,
  AdminConfigError,
  applySmtpToSupabaseAuth,
  audit,
  deleteAiProvider,
  discoverAiModels,
  deleteVault,
  getAdminLedgerEntry,
  getAdminLedgerOverview,
  getAdminOrgLedger,
  getRuntimeSetting,
  grantOrgPlan,
  listAdminAudit,
  listAdminOrgs,
  listAiProviders,
  listVault,
  loadManagedProviders,
  materializeVaultEnv,
  providerIdFromLabel,
  putVault,
  revokeOrgPlan,
  reorderAiProviders,
  saveAiProvider,
  setAiRoute,
  smtpStatus,
  testAiProvider,
  testAiProviderTools,
  testVault,
  vaultCatalog,
} from "./admin-console.js";
import { handleLeadCreate, leadStoreFor, MemoryLeadStore, type LeadStore } from "./leads.js";
import { sendTestLeadAlert } from "./email.js";
import { handleAuthSendEmailHook } from "./auth_email.js";

// --- minimal fixed-window rate limiting (per isolate) -----------------------

const windows = new Map<string, { count: number; resetMs: number }>();

function productionCloudService(env: Env): CloudService | null {
  if (!configured(env)) return null;
  const byoOnly = !(env.FLY_API_TOKEN && env.FLY_APP_NAME && env.KERES_CLOUD_IMAGE);
  if (byoOnly && !env.KERES_BYO_IMAGE) return null;
  const caps = {
    ...DEFAULT_CAPS,
    monthlyMinutes: Number(env.CLOUD_MONTHLY_MINUTES) || DEFAULT_CAPS.monthlyMinutes,
    maxJobMinutes: Number(env.CLOUD_MAX_JOB_MINUTES) || DEFAULT_CAPS.maxJobMinutes,
  };
  const provider: CloudProvider = byoOnly
    ? new EnrolledNodeProvider()
    : new FlyProvider({
        apiToken: env.FLY_API_TOKEN!,
        appName: env.FLY_APP_NAME!,
        image: env.KERES_CLOUD_IMAGE!,
        controlUrl: env.KERES_CLOUD_CONTROL_URL ?? "https://api.keresruntime.com",
        volumeSizeGb: Number(env.KERES_CLOUD_VOLUME_GB) || 3,
        orgSlug: env.FLY_ORG_SLUG,
      });
  return new CloudService(
    new SupabaseCloudStore(env),
    provider,
    env.KERES_CLOUD_IMAGE ?? env.KERES_BYO_IMAGE ?? "",
    caps,
    Date.now,
    env.CLOUD_ESCROW_KEY,
    async (accountId) => {
      const entitlement = await fetchEntitlement(env, accountId);
      return {
        computeMinutes: entitlement?.computeMinutesLimit ?? caps.monthlyMinutes,
        volumeGb: entitlement?.volumeGb ?? 7,
        cloudFilesBytes: Math.max(entitlement?.cloudFilesQuotaBytes ?? 0, PLAN_CLOUD_FILES_BYTES),
        periodStartMs:
          entitlement?.cloudPeriodStartMs ||
          Date.UTC(new Date().getUTCFullYear(), new Date().getUTCMonth(), 1),
      };
    },
    {
      onRunStarted: (input) => onRunStarted(env, input),
      onRunTerminal: (input) => onRunTerminal(env, input),
    },
    undefined,
    undefined,
    Number(env.KERES_CLOUD_RUNNER_SCHEMA) || CLOUD_TASK_SCHEMA_VERSION,
  );
}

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

export function createApp(deps?: {
  links?: LinkStore;
  now?: () => number;
  devices?: DeviceRegistry;
  telemetry?: TelemetryStore;
  broadcasts?: BroadcastStore;
  cloud?: CloudService;
  /** Tenancy store override for hermetic tests. */
  tenancy?: TenancyStore;
  /** Client access store override for hermetic tests. */
  clientAccess?: ClientAccessStore;
  /** Announcement store override for hermetic tests. */
  announcements?: AnnouncementStore;
  /** Credit store override for hermetic tests. */
  credits?: CreditStore;
  /** LLM fetch override for hermetic tests. */
  llmFetch?: typeof fetch;
  /** Test seams for cloud and tenancy routes. Production verifies Supabase. */
  cloudSession?: (req: Request, env: Env) => Promise<string | null>;
  tenancySession?: (req: Request, env: Env) => Promise<string | null>;
  integrationsFetch?: typeof fetch;
  triggerStore?: TriggerStore;
  triggersFetch?: typeof fetch;
  leadStore?: LeadStore;
  cloudEntitlement?: (
    env: Env,
    accountId: string,
  ) => Promise<import("./types.js").BackendEntitlement | null>;
}) {
  const links: LinkStore = deps?.links ?? createMemoryLinkStore();
  const now = deps?.now ?? Date.now;
  // Device trust registry. Production uses Supabase (per-request instance,
  // stateless REST); local dev and hermetic tests share one in-memory
  // registry per app instance. Unconfigured deployments skip caller
  // verification — that mode is dev/test only, never production.
  const memoryDevices = new MemoryDeviceRegistry();
  const registryFor = (env: Env): DeviceRegistry =>
    deps?.devices ?? (configured(env) ? new SupabaseDeviceRegistry(env) : memoryDevices);
  // Anonymous install telemetry (ADR-042): same selection rule.
  const memoryTelemetry = new MemoryTelemetryStore();
  const telemetryFor = (env: Env): TelemetryStore =>
    deps?.telemetry ?? (configured(env) ? new SupabaseTelemetryStore(env) : memoryTelemetry);
  // Operator broadcasts (Stage 31): KV-backed in deployed environments so
  // every isolate serves the same announcements; memory otherwise.
  const memoryBroadcasts = createMemoryBroadcastStore();
  const broadcastsFor = (env: Env): BroadcastStore =>
    deps?.broadcasts ?? (env.LINKS ? createKvBroadcastStore(env.LINKS) : memoryBroadcasts);

  const pwaDeps = {
    now,
    links,
    broadcasts: broadcastsFor,
    verifyCaller,
    entitlement: deps?.cloudEntitlement ?? fetchEntitlement,
    planSku: async (env: Env, accountId: string) => {
      const orgId = await new BillingService(env, creditServiceFor(env), now).orgForAccount(
        accountId,
      );
      const summary = await new BillingService(env, creditServiceFor(env), now).summary(orgId);
      return summary.plan.sku;
    },
  };
  const pwa = createPwaGateway(pwaDeps);
  // Tenancy (Stage 32A): organizations and workspaces are service metadata.
  // Deployed environments use Supabase; tests and local dev stay in memory.
  const memoryTenancy = new MemoryTenancyStore();
  const tenancyFor = (env: Env): TenancyStore =>
    deps?.tenancy ?? (configured(env) ? new SupabaseTenancyStore(env) : memoryTenancy);
  const sessionAccount =
    deps?.tenancySession ??
    deps?.cloudSession ??
    (async (request: Request, workerEnv: Env): Promise<string | null> => {
      const token = bearerToken(request);
      if (token) return verifyCaller(workerEnv, token);
      return pwaAccountId(request, workerEnv, pwaDeps);
    });
  const tenancy = createTenancyGateway({
    storeFor: tenancyFor,
    verifySession: sessionAccount,
    now,
    planFor: async (env, orgId) => {
      if (!configured(env)) return { workspaceLimit: 1000 };
      const summary = await new BillingService(env, creditServiceFor(env), now).summary(orgId);
      return { workspaceLimit: summary.plan.workspaceLimit };
    },
  });
  const memoryClientAccess = new MemoryClientAccessStore();
  const clientAccessFor = (env: Env): ClientAccessStore =>
    deps?.clientAccess ??
    (configured(env) ? new SupabaseClientAccessStore(env) : memoryClientAccess);
  const clientServiceFor = (env: Env): ClientAccessService =>
    new ClientAccessService(clientAccessFor(env), new TenancyService(tenancyFor(env), now), now);
  const clientAccess = createClientAccessGateway({
    serviceFor: clientServiceFor,
    cloudFor: (env: Env) => cloudFor(env),
    verifySession: sessionAccount,
    planSkuFor: async (env, orgId) => {
      if (!configured(env)) return "plan_agency";
      const summary = await new BillingService(env, creditServiceFor(env), now).summary(orgId);
      return summary.plan.sku;
    },
    now,
  });
  const memoryAnnouncements = new MemoryAnnouncementStore();
  const announcementsFor = (env: Env): AnnouncementStore =>
    deps?.announcements ??
    (configured(env) ? new SupabaseAnnouncementStore(env) : memoryAnnouncements);
  const announcements = createAnnouncementGateway({
    storeFor: announcementsFor,
    tenancyFor,
    clientServiceFor,
    verifySession: sessionAccount,
    now,
  });
  const memoryCredits = new MemoryCreditStore();
  const creditStoreFor = (env: Env): CreditStore =>
    deps?.credits ?? (configured(env) ? new SupabaseCreditStore(env) : memoryCredits);
  const creditServiceFor = (env: Env): CreditService =>
    new CreditService(creditStoreFor(env), now, Number(env.CLOUD_CREDIT_MARKUP) || DEFAULT_MARKUP);
  const installCreditHooks = (service: CloudService, env: Env): void => {
    if (env.CLOUD_CREDITS_ENFORCED !== "1") return;
    const credits = creditServiceFor(env);
    service.setCreditHooks({
      reserve: async (orgId, workspaceId, runId, creditWeight) => {
        let workspaceBudgetCredits = 0;
        try {
          const workspace = await new TenancyService(tenancyFor(env), now).workspaceById(
            workspaceId,
          );
          workspaceBudgetCredits = Math.max(
            0,
            Math.floor(Number(workspace.workspace.settings.creditBudget) || 0),
          );
        } catch {
          // No workspace metadata: fall back to the org wallet only.
        }
        const maxJobMinutes = Number(env.CLOUD_MAX_JOB_MINUTES) || DEFAULT_CAPS.maxJobMinutes;
        const holdCredits = computeHoldCredits(maxJobMinutes, creditWeight);
        await credits.reserve({
          orgId,
          workspaceId,
          runId,
          credits: holdCredits,
          workspaceBudgetCredits,
        });
      },
      settle: async (orgId, _workspaceId, runId, seconds, creditWeight, meta) => {
        await credits.settleRun(
          orgId,
          runId,
          [{ kind: "compute", quantity: seconds, weight: creditWeight }],
          meta,
        );
      },
      release: async (orgId, _workspaceId, runId) => {
        await credits.releaseRun(orgId, runId);
      },
      chargeNetwork: async (orgId, workspaceId, runId, providerCostUsd, breakdown) => {
        const result = await credits.chargeRawCost({
          orgId,
          workspaceId,
          runId,
          idempotencyKey: `network:${orgId}:${runId}`,
          providerCostUsd,
          breakdown,
          markup: PASS_THROUGH_MARKUP,
        });
        return result.chargedCredits;
      },
    });
  };
  const billingServiceFor = (env: Env): BillingService =>
    new BillingService(env, creditServiceFor(env), now);
  const billingGateway = createBillingGateway({
    serviceFor: billingServiceFor,
    verifySession: sessionAccount,
    now,
  });
  const creditGateway = createCreditGateway({
    serviceFor: creditServiceFor,
    tenancyFor,
    verifySession: sessionAccount,
    now,
  });
  const llmGateway = createLlmGateway({
    tenancyFor,
    creditServiceFor,
    verifySession: sessionAccount,
    entitlement: deps?.cloudEntitlement ?? fetchEntitlement,
    fetchImpl: deps?.llmFetch,
    managedProviders: loadManagedProviders,
    now,
  });
  // Cloud execution respects workspace availability (ADR-083). The gate is
  // installed on the service instance, so scheduler and run-now both use it.
  const memoryTriggers = new MemoryTriggerStore();
  const triggerStoreFor = (env: Env): TriggerStore =>
    deps?.triggerStore ?? (configured(env) ? new SupabaseTriggerStore(env) : memoryTriggers);
  const memoryLeads = new MemoryLeadStore();
  const leadsFor = (env: Env): LeadStore => deps?.leadStore ?? leadStoreFor(env, memoryLeads);
  const cloudFor = (env: Env): CloudService | null => {
    const service = deps?.cloud ?? productionCloudService(env);
    if (!service) return null;
    service.setExecutionGate(async (orgId, workspaceId) => {
      if (!workspaceId) return { blocked: false, reason: "" };
      const workspace = await new TenancyService(tenancyFor(env), now).workspaceById(workspaceId);
      if (orgId && workspace.org.orgId !== orgId) {
        return { blocked: true, reason: "Workspace not found." };
      }
      const state = availabilityState(workspace.workspace, now());
      return {
        blocked: state.executionBlocked,
        reason: state.executionBlocked ? "Workspace execution is paused by the agency." : "",
      };
    });
    installCreditHooks(service, env);
    return service;
  };

  /** 2-letter country from Cloudflare (no IP is ever read or stored). */
  /** Canonical public origin for links shown to users (email, cloud VNC). */
  const publicOrigin = (req: Request, env: Env): string => {
    const configured = env.PUBLIC_ORIGIN?.trim().replace(/\/$/, "");
    if (configured && /^https:\/\//i.test(configured)) return configured;
    return new URL(req.url).origin;
  };

  const requestCountry = (req: Request): string => {
    const raw = req.headers.get("cf-ipcountry") ?? "";
    return /^[A-Za-z]{2}$/.test(raw) ? raw.toUpperCase() : "";
  };

  /**
   * The strict value gate (ADR-040): Pro value flows only to active
   * devices. Unknown devices are registered as pending on first contact so
   * the owner sees the attempt; pending and revoked devices get structured
   * denials, never Pro data. Suspended accounts (ADR-041) are denied first,
   * before any device logic. Returns the device when access is granted.
   */
  async function gateDevice(
    env: Env,
    accountId: string,
    deviceId: string,
    req: Request,
  ): Promise<{ ok: true; status: "active" } | { ok: false; response: Response }> {
    if (configured(env)) {
      const suspension = await fetchSuspension(env, accountId);
      if (suspension?.suspended) {
        // The operator's own words go to the user (capped at write time);
        // the default names the way back.
        const notice =
          suspension.message.trim() ||
          "This account has been suspended. Contact support if this is a mistake — your local data stays on your machines.";
        return {
          ok: false,
          response: fail("ACCOUNT_SUSPENDED", notice, 403),
        };
      }
    }
    const registry = registryFor(env);
    const device = await registry.get(accountId, deviceId);
    if (!device) {
      // First contact (ADR-040 D8): email proof is the trust root, so an
      // unknown device registers active immediately — the owner sees it in
      // Devices, and caps + revocation bound sharing.
      await registry.register(
        accountId,
        { deviceId, name: "", platform: "", client: "", appVersion: "", installId: "" },
        now(),
      );
    } else if (device.status === "revoked") {
      return {
        ok: false,
        response: fail(
          "DEVICE_REVOKED",
          "This device was revoked by the account owner. Sign in again from scratch if this was a mistake.",
          401,
        ),
      };
    } else if (device.status === "pending") {
      // Legacy rows from the approval era (ADR-040 D8): heal on first
      // contact — email proof already established this machine.
      await registry.activatePurchaser(accountId, deviceId, now());
    }
    await registry.heartbeat(accountId, deviceId, requestCountry(req), now());
    return { ok: true, status: "active" };
  }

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
    // Device descriptors for trust registration at completion (ADR-040).
    // Plain labels only, length-capped; never secrets, never identifiers
    // beyond the device id itself.
    const text = (value: unknown, max: number): string =>
      typeof value === "string" ? value.trim().slice(0, max) : "";
    const name = text((body as { name?: unknown })?.name, 160);
    const platform = text((body as { platform?: unknown })?.platform, 160);
    const appVersion = text((body as { appVersion?: unknown })?.appVersion, 32);
    const installId = text((body as { installId?: unknown })?.installId, 128);
    const client = ["desktop", "cli"].includes(
      text((body as { client?: unknown })?.client, 16).toLowerCase(),
    )
      ? text((body as { client?: unknown })?.client, 16).toLowerCase()
      : "";
    // Email is how the user proves who they are (magic link, no passwords).
    if (!validEmail(email)) {
      return fail("AUTH_INVALID_REQUEST", "A valid email address is required.", 400);
    }
    const normalizedEmail = (email as string).trim().toLowerCase();
    const linkId = newLinkId();
    const expiresAtMs = now() + LINK_TTL_MS;
    const origin = publicOrigin(req, env);
    // link_id travels in the PATH (not the query): Supabase redirect
    // allow-list matching fails on dynamic query strings and silently falls
    // back to SITE_URL (previously localhost). Path form + `/*` allow-list
    // entries match reliably. The callback still accepts ?link_id= too.
    const sent = await sendMagicLink(env, normalizedEmail, `${origin}/v1/auth/callback/${linkId}`);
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
      name,
      platform,
      client,
      appVersion,
      installId,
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
    const fullEntitlement =
      (await fetchEntitlement(env, link.accountId)) ?? entitlementForPlan("free");
    // Trust standing travels with the session (ADR-040): a pending device
    // gets a Free-shaped lease — the buyer sees a working app with no Pro
    // value until the owner approves. A revoked device is told plainly.
    const registry = registryFor(env);
    const standing =
      (await registry.get(link.accountId, link.deviceId)) ??
      (await registry.register(
        link.accountId,
        {
          deviceId: link.deviceId,
          name: "",
          platform: "",
          client: "",
          appVersion: "",
          installId: "",
        },
        now(),
      ));
    // The poll runs on the app itself (unlike completion, which runs in a
    // browser): this is the true sign-in moment — presence now, one more
    // sign-in counted. The console's "last sign-in" comes from here.
    await registry.noteSignIn(link.accountId, link.deviceId, requestCountry(req), now());
    const active = standing.status === "active";
    // Operator suspension (ADR-041) downgrades the lease exactly like a
    // pending device: Free-shaped value, explicit flag, local data intact.
    const suspension = configured(env) ? await fetchSuspension(env, link.accountId) : null;
    const suspended = suspension?.suspended === true;
    const res: PollResponse = {
      status: "complete",
      accountId: link.accountId,
      displayLabel: link.displayLabel ?? "Keres User",
      deviceId: link.deviceId,
      accessToken: link.accessToken ?? undefined,
      accessExpiresAtMs: link.accessExpiresAtMs || undefined,
      refreshToken: link.refreshToken,
      entitlement: active && !suspended ? fullEntitlement : entitlementForPlan("free"),
      deviceStatus: standing.status,
      approvalRequired: !active,
      suspended,
      suspendedMessage: suspended ? suspension?.message?.trim() || undefined : undefined,
    };
    return json(res);
  }

  /**
   * Magic-link landing: Supabase redirects here with the verified session in
   * the URL FRAGMENT (#access_token=—), which browsers never send to servers.
   * This serves the page that reads the fragment and posts it to
   * /v1/auth/complete (see below). Server-side verification happens there.
   */
  function handleCallbackPage(req: Request): Response {
    const url = new URL(req.url);
    // link_id arrives in the path (/v1/auth/callback/<id>); ?link_id= stays
    // supported for older links.
    const segments = url.pathname.split("/").filter(Boolean);
    const pathId = segments.length > 3 ? segments[segments.length - 1] : "";
    const linkId = url.searchParams.get("link_id") ?? (pathId || "");
    if (!validLinkId(linkId)) {
      return new Response(signedInPage(false, "This sign-in link is invalid or expired."), {
        status: 400,
        headers: { "content-type": "text/html; charset=utf-8" },
      });
    }
    return new Response(callbackPage(linkId, "/v1/auth/complete"), {
      headers: { "content-type": "text/html; charset=utf-8" },
    });
  }

  /**
   * Completes a sign-in from the callback/landing page. Two proof shapes:
   * fragment session tokens (the live Supabase flow) or query
   * token(_hash) + type (kept for compatibility). The proof is verified with
   * Supabase FIRST; then the link is resolved directly by link_id, or — for
   * provider-fallback clicks that carry no link context — by the verified
   * email address. Every live pending link for that email completes, so each
   * requesting device picks up its own session on poll.
   */
  async function handleComplete(req: Request, env: Env): Promise<Response> {
    if (!rateLimit("auth:complete", 20, 60_000)) {
      return json({ ok: false, message: "Too many attempts. Try again shortly." }, 429);
    }
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return json({ ok: false, message: "Request body must be JSON." }, 400);
    }
    const field = (name: string): string => {
      const value = (body as Record<string, unknown>)?.[name];
      return typeof value === "string" ? value : "";
    };
    const linkId = field("link_id");
    const verified = field("access_token")
      ? await validateSessionTokens(env, {
          accessToken: field("access_token"),
          refreshToken: field("refresh_token"),
        })
      : field("token_hash") || field("token")
        ? await verifyCallbackToken(
            env,
            { tokenHash: field("token_hash"), token: field("token") },
            field("type") || "magiclink",
          )
        : null;
    if (!verified) {
      return json({ ok: false, message: "This sign-in link is invalid or expired." }, 400);
    }
    if (!verified.ok) {
      return json({ ok: false, message: verified.message }, 400);
    }
    const { session } = verified;
    let targets: PendingLink[] = [];
    if (validLinkId(linkId)) {
      const link = await links.load(linkId);
      if (link) {
        if (now() <= link.expiresAtMs) targets = [link];
        else await links.remove(linkId);
      }
    }
    if (targets.length === 0) {
      const email = session.displayLabel.trim().toLowerCase();
      const candidates = email ? await links.findByEmail(email) : [];
      for (const candidate of candidates) {
        if (now() <= candidate.expiresAtMs) targets.push(candidate);
        else await links.remove(candidate.linkId);
      }
      if (targets.length === 0) {
        return json(
          {
            ok: false,
            message: "No pending sign-in found for this address. Start again from the app.",
          },
          404,
        );
      }
    }
    const stored = await ensureAccount(env, session.accountId, session.displayLabel);
    if (!stored) {
      return json({ ok: false, message: "Could not set up your account. Try again." }, 502);
    }
    // Trust registration (ADR-040): every completing device enters the
    // registry here, after email proof. First device auto-active (the
    // owner), later devices pending until an active device approves them.
    const registry = registryFor(env);
    const telemetry = telemetryFor(env);
    for (const target of targets) {
      // PWA sessions are a separate device graph. They must not consume the
      // desktop/CLI device cap or appear as an installable Keres app.
      if (target.client === "pwa") continue;
      await registry.register(
        session.accountId,
        {
          deviceId: target.deviceId,
          name: target.name ?? "",
          platform: target.platform ?? "",
          client: target.client ?? "",
          appVersion: target.appVersion ?? "",
          installId: target.installId ?? "",
        },
        now(),
      );
      // Claim (ADR-042): this anonymous install now belongs to an account.
      // First claim wins; the journey stays visible on both rows.
      if (target.installId) {
        await telemetry.claim(target.installId, session.accountId, now());
      }
    }
    for (const target of targets) {
      await links.save({
        ...target,
        accountId: session.accountId,
        displayLabel: session.displayLabel,
        accessToken: session.accessToken,
        refreshToken: session.refreshToken,
        accessExpiresAtMs: session.accessExpiresAtMs,
      });
    }
    return json({ ok: true });
  }

  async function handleEntitlements(req: Request, env: Env): Promise<Response> {
    const token = bearerToken(req);
    if (!token) {
      return fail("AUTH_REQUIRED", "Sign in to view entitlements.", 401);
    }
    const params = new URL(req.url).searchParams;
    const accountId = params.get("account_id") ?? "";
    const deviceId = params.get("device_id") ?? "";
    if (!accountId) {
      return fail("AUTH_INVALID_REQUEST", "account_id is required.", 400);
    }
    if (!configured(env)) {
      // Unconfigured deployments fail closed with an explicit code (never
      // fake success) so the desktop keeps its cached entitlement honestly.
      // In particular an unconfigured box must never return an
      // authoritative-looking Free snapshot that would wipe a cached Pro.
      return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
    }
    // Strict: the token must belong to the account being read. Previously
    // any valid token could read any account's entitlement.
    const caller = await verifyCaller(env, token ?? "");
    if (caller !== accountId) {
      return fail("AUTH_FORBIDDEN", "This session does not belong to that account.", 403);
    }
    // Legacy compatibility: builds predating device binding omit device_id.
    // They get the lease without a standing check (and without a
    // heartbeat); bound machines pass the full gate. Never strand an old
    // build on a 400 here.
    if (validDeviceId(deviceId) && deviceId) {
      const gate = await gateDevice(env, accountId, deviceId, req);
      if (!gate.ok) return gate.response;
    }
    const entitlement = await fetchEntitlement(env, accountId);
    if (entitlement) return json(entitlement);
    return fail("AUTH_SESSION_INVALID", "Unknown account.", 404);
  }

  async function handleDevices(req: Request, env: Env): Promise<Response> {
    const token = bearerToken(req);
    // Either a user session OR the operator key must be present; the admin
    // path below re-checks the key itself (never falls through to user).
    if (!token && !adminAuthorized(req, env)) {
      return fail("AUTH_REQUIRED", "Sign in to manage devices.", 401);
    }
    if (!configured(env)) {
      return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
    }
    if (req.method === "POST") return handleDeviceUpsert(req, env, token ?? "");
    const url = new URL(req.url);
    if (req.method === "DELETE") {
      const deviceId = url.searchParams.get("device_id") ?? "";
      if (!validDeviceId(deviceId)) {
        return fail("AUTH_INVALID_REQUEST", "device_id is required.", 400);
      }
      // Operator path (ADR-041): the admin key replaces the user session,
      // and the account comes from an explicit parameter (never trusted
      // from the device being revoked).
      if (adminAuthorized(req, env)) {
        if (!configured(env)) {
          return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
        }
        const accountId = url.searchParams.get("account_id") ?? "";
        if (!/^[A-Za-z0-9:_-]{1,128}$/.test(accountId)) {
          return fail("AUTH_INVALID_REQUEST", "account_id is required.", 400);
        }
        const revoked = await registryFor(env).revoke(accountId, deviceId, now());
        if (!revoked) {
          return fail("AUTH_INVALID_REQUEST", "Unknown device.", 404);
        }
        return new Response(null, { status: 204 });
      }
      // Strict: the caller acts only on their own account — the account is
      // taken from the verified token, never from a client parameter.
      const caller = await verifyCaller(env, token ?? "");
      if (!caller) {
        return fail("AUTH_FORBIDDEN", "This session is no longer valid. Sign in again.", 403);
      }
      const revoked = await registryFor(env).revoke(caller, deviceId, now());
      if (!revoked) {
        return fail("AUTH_INVALID_REQUEST", "Unknown device.", 404);
      }
      return new Response(null, { status: 204 });
    }
    const accountId = url.searchParams.get("account_id") ?? "";
    const thisDeviceId = url.searchParams.get("this_device_id") ?? "";
    if (!accountId) {
      return fail("AUTH_INVALID_REQUEST", "account_id is required.", 400);
    }
    const caller = await verifyCaller(env, token ?? "");
    if (caller !== accountId) {
      return fail("AUTH_FORBIDDEN", "This session does not belong to that account.", 403);
    }
    const rows = await registryFor(env).list(accountId);
    const devices = rows.map((row) => ({
      deviceId: row.deviceId,
      name: row.name,
      platform: row.platform,
      revoked: row.revoked,
      lastSeenMs: row.lastSeenMs,
      isThisDevice: row.deviceId === thisDeviceId,
      status: row.status,
      client: row.client,
      lastCountry: row.lastCountry,
      appVersion: row.appVersion,
      signInCount: row.signInCount,
      registeredAtMs: row.registeredAtMs,
    }));
    return json({ devices, alerts: deviceAlerts(rows, now()) });
  }

  /**
   * Device write path (backfill + heartbeat). The desktop reports its own
   * machine after sign-in and on every revalidation, so the server registry
   * — and therefore the operator console — reflects reality even for
   * accounts created before trust enforcement existed. New machines enter
   * active (ADR-040 D8 email proof); re-reports refresh descriptors and
   * heartbeat but never escalate standing, and audit exactly once.
   */
  async function handleDeviceUpsert(req: Request, env: Env, token: string): Promise<Response> {
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const fields = (body as Record<string, unknown>) ?? {};
    const deviceId = typeof fields.deviceId === "string" ? fields.deviceId : "";
    if (!validDeviceId(deviceId)) {
      return fail("AUTH_INVALID_REQUEST", "deviceId is required.", 400);
    }
    const text = (value: unknown, max: number): string =>
      typeof value === "string" ? value.trim().slice(0, max) : "";
    const caller = await verifyCaller(env, token ?? "");
    if (!caller) {
      return fail("AUTH_FORBIDDEN", "This session is no longer valid. Sign in again.", 403);
    }
    const registry = registryFor(env);
    const upsertInstallId = text(fields.installId, 128);
    const row = await registry.register(
      caller,
      {
        deviceId,
        name: text(fields.name, 160),
        platform: text(fields.platform, 160),
        client: ["desktop", "cli"].includes(text(fields.client, 16).toLowerCase())
          ? text(fields.client, 16).toLowerCase()
          : "",
        appVersion: text(fields.appVersion, 32),
        installId: upsertInstallId,
      },
      now(),
    );
    if (upsertInstallId) {
      await telemetryFor(env).claim(upsertInstallId, caller, now());
    }
    await registry.heartbeat(caller, deviceId, requestCountry(req), now());
    return json({ deviceId: row.deviceId, deviceStatus: row.status });
  }

  /**
   * Owner control (ADR-040 D8): deny still revokes a device; approve on an
   * already-active device is a no-op (the approval queue is retired — email
   * proof activates). The caller's identity is verified live, and one
   * account can never touch another's devices.
   */
  async function handleApprove(req: Request, env: Env): Promise<Response> {
    if (!rateLimit("devices:approve", 30, 60_000)) {
      return fail("AUTH_RATE_LIMITED", "Too many requests. Try again shortly.", 429);
    }
    const token = bearerToken(req);
    if (!token) {
      return fail("AUTH_REQUIRED", "Sign in to approve devices.", 401);
    }
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const fields = (body as Record<string, unknown>) ?? {};
    const accountId = typeof fields.accountId === "string" ? fields.accountId : "";
    const targetDeviceId = typeof fields.targetDeviceId === "string" ? fields.targetDeviceId : "";
    const callerDeviceId = typeof fields.callerDeviceId === "string" ? fields.callerDeviceId : "";
    const approved = fields.approved === true;
    if (!accountId || !validDeviceId(targetDeviceId) || !validDeviceId(callerDeviceId)) {
      return fail(
        "AUTH_INVALID_REQUEST",
        "accountId, targetDeviceId and callerDeviceId are required.",
        400,
      );
    }
    if (!configured(env)) {
      return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
    }
    const caller = await verifyCaller(env, token ?? "");
    if (caller !== accountId) {
      return fail("AUTH_FORBIDDEN", "This session does not belong to that account.", 403);
    }
    const outcome = await registryFor(env).approve(
      accountId,
      targetDeviceId,
      callerDeviceId,
      approved,
      now(),
    );
    if (!outcome.ok && outcome.reason === "unknown-device") {
      return fail("AUTH_INVALID_REQUEST", "Unknown device.", 404);
    }
    if (!outcome.ok) {
      return fail(
        "AUTH_FORBIDDEN",
        "Only an approved device on this account can approve others.",
        403,
      );
    }
    return json({ deviceId: outcome.device.deviceId, status: outcome.device.status });
  }

  /**
   * Anonymous install heartbeat (ADR-042). Always 200: this is a report
   * channel, and a report must never strand an old build or leak whether
   * an id is known. Unconfigured backends fail closed (503) rather than
   * accepting reports into the void. Strict per-install rate limiting
   * keeps one chatty machine from becoming a write firehose.
   *
   * Paid restore (ADR-041 D2f): a suspension is the operator's "go Pro"
   * nudge, so paying must lift it — stranding a paying user behind a
   * stale flag would make the upgrade button a trap. When a banned
   * install beats and its claimed account is now Pro, the ban clears
   * here, server-side and verified (the client can never clear itself).
   * Account-origin bans are untouched: only this install row restores,
   * and only for Pro.
   */
  async function handleTelemetry(req: Request, env: Env): Promise<Response> {
    if (!rateLimit("telemetry", 120, 60_000)) {
      return fail("AUTH_RATE_LIMITED", "Too many requests. Try again shortly.", 429);
    }
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const fields = (body as Record<string, unknown>) ?? {};
    const installId = typeof fields.installId === "string" ? fields.installId : "";
    if (!validInstallId(installId)) {
      return fail("AUTH_INVALID_REQUEST", "installId is required.", 400);
    }
    if (!configured(env)) {
      return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
    }
    const text = (value: unknown, max: number): string =>
      typeof value === "string" ? value.trim().slice(0, max) : "";
    const telemetry = telemetryFor(env);
    let standing = await telemetry.beat(
      {
        installId,
        appVersion: text(fields.appVersion, 32),
        platform: text(fields.platform, 160),
        client: ["desktop", "cli"].includes(text(fields.client, 16).toLowerCase())
          ? text(fields.client, 16).toLowerCase()
          : "",
      },
      requestCountry(req),
      now(),
    );
    if (standing.suspended) {
      // Paid restore: the install already reported itself banned; check
      // whether its claimed account has since gone Pro. Best-effort and
      // silent on lookup failure — the ban simply stands until next beat.
      try {
        const row = await telemetry.get(installId);
        const accountId = row?.accountId ?? "";
        if (accountId) {
          const entitlement = await fetchEntitlement(env, accountId);
          if (entitlement?.plan === "pro") {
            const cleared = await telemetry.setSuspended(
              installId,
              false,
              "upgraded",
              "Restored — Keres Pro is active on the linked account.",
              now(),
            );
            if (cleared) standing = { suspended: false, message: "" };
          }
        }
      } catch {
        // Lookup failed: keep the standing the beat reported.
      }
    }
    return json({ suspended: standing.suspended, message: standing.message });
  }

  /**
   * Operator console (ADR-041). All routes share one gate: the operator key
   * must be configured AND presented. No key configured = admin disabled
   * (503, never open). Wrong key = 403. Narrow by design: lookup, inspect,
   * suspend/unsuspend — no bulk actions, no plan editing, no data export.
   */
  function adminGate(req: Request, env: Env): Response | null {
    if (!rateLimit("admin", 30, 60_000)) {
      return fail("AUTH_RATE_LIMITED", "Too many requests. Try again shortly.", 429);
    }
    if (!env.ADMIN_API_KEY) {
      return fail("ADMIN_NOT_CONFIGURED", "The operator console is disabled on this backend.", 503);
    }
    if (!adminAuthorized(req, env)) {
      return fail("AUTH_FORBIDDEN", "Forbidden.", 403);
    }
    if (!configured(env)) {
      return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
    }
    return null;
  }

  /**
   * Operator broadcasts (Stage 31). The public feed every app instance
   * polls behind its bell icon: newest first, expired entries already
   * gone. No auth — broadcasts are public announcements by design.
   */
  async function handleBroadcasts(req: Request, env: Env): Promise<Response> {
    if (!rateLimit("broadcasts", 60, 60_000)) {
      return fail("AUTH_RATE_LIMITED", "Too many requests. Try again shortly.", 429);
    }
    // The app self-declares its slice: anonymous when signed out, its plan
    // when signed in. Untargeted broadcasts (empty set) reach everyone.
    // Account-targeted items NEVER appear here — they surface only in the
    // owning account's personal feed below.
    const slice = parseSlice(new URL(req.url).searchParams.get("audience"));
    const items = (await broadcastsFor(env).list(now())).filter(
      (item) => (item.accountIds ?? []).length === 0 && visibleTo(item, slice),
    );
    return json({ notifications: items });
  }

  /** The signed-in account's personal feed: its targeted warnings. */
  async function handleMyBroadcasts(req: Request, env: Env): Promise<Response> {
    const token = bearerToken(req);
    if (!token) return fail("AUTH_REQUIRED", "Sign in to view personal announcements.", 401);
    const caller = await verifyCaller(env, token ?? "");
    if (!caller) {
      return fail("AUTH_FORBIDDEN", "This session is no longer valid. Sign in again.", 403);
    }
    // Explicit targeting wins over slice filtering: the operator chose
    // this account deliberately (e.g. an anomaly warning).
    const items = (await broadcastsFor(env).list(now())).filter((item) =>
      (item.accountIds ?? []).includes(caller),
    );
    return json({ notifications: items });
  }

  /** Operator view: everything, including targeted and slice-scoped items. */
  async function handleAdminBroadcasts(req: Request, env: Env): Promise<Response> {
    const denied = adminKeyGate(req, env);
    if (denied) return denied;
    return json({ notifications: await broadcastsFor(env).list(now()) });
  }

  /**
   * Operator key gate without the Supabase requirement: broadcasts are
   * KV-backed and must work on any environment with the key configured.
   */
  function adminKeyGate(req: Request, env: Env): Response | null {
    if (!rateLimit("admin", 30, 60_000)) {
      return fail("AUTH_RATE_LIMITED", "Too many requests. Try again shortly.", 429);
    }
    if (!env.ADMIN_API_KEY) {
      return fail("ADMIN_NOT_CONFIGURED", "The operator console is disabled on this backend.", 503);
    }
    if (!adminAuthorized(req, env)) {
      return fail("AUTH_FORBIDDEN", "Forbidden.", 403);
    }
    return null;
  }

  async function handleBroadcastCreate(req: Request, env: Env): Promise<Response> {
    const denied = adminKeyGate(req, env);
    if (denied) return denied;
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const parsed = sanitizeBroadcast((body ?? {}) as Record<string, unknown>);
    if (!parsed.ok) return fail("AUTH_INVALID_REQUEST", parsed.message, 400);
    const item = await broadcastsFor(env).create({ ...parsed.value, nowMs: now() });
    try {
      await notifyBroadcast(env, {
        title: item.title,
        body: item.body,
        priority: item.priority,
        link: item.link,
        accountIds: item.accountIds,
      });
    } catch {
      // Push is best-effort; the authenticated feed still carries the notice.
    }
    return json({ notification: item }, 201);
  }

  async function handleBroadcastDelete(req: Request, env: Env, id: string): Promise<Response> {
    const denied = adminKeyGate(req, env);
    if (denied) return denied;
    const removed = await broadcastsFor(env).remove(id);
    if (!removed) return fail("AUTH_SESSION_INVALID", "Unknown notification.", 404);
    return json({ removed: true });
  }

  async function handleAdminAccounts(req: Request, env: Env): Promise<Response> {
    const denied = adminGate(req, env);
    if (denied) return denied;
    const params = new URL(req.url).searchParams;
    const search = params.get("search") ?? "";
    const limit = Number.parseInt(params.get("limit") ?? "50", 10);
    const accounts = await listAdminAccounts(env, search, limit);
    return json({ accounts });
  }

  async function handleAdminAccount(req: Request, env: Env, accountId: string): Promise<Response> {
    const denied = adminGate(req, env);
    if (denied) return denied;
    const [account, audit] = await Promise.all([
      getAdminAccount(env, accountId),
      fetchAuditTail(env, accountId, 50),
    ]);
    if (!account) {
      return fail("AUTH_SESSION_INVALID", "Unknown account.", 404);
    }
    const devices = await registryFor(env).list(accountId);
    return json({
      account,
      devices: devices.map((row) => ({
        deviceId: row.deviceId,
        name: row.name,
        platform: row.platform,
        client: row.client,
        status: row.status,
        lastSeenMs: row.lastSeenMs,
        lastCountry: row.lastCountry,
        appVersion: row.appVersion,
        signInCount: row.signInCount,
        registeredAtMs: row.registeredAtMs,
      })),
      alerts: deviceAlerts(devices, now()),
      anomalies: accountAnomalies(
        devices.map((row) => ({
          status: row.status,
          revoked: row.revoked,
          registeredAtMs: row.registeredAtMs,
          lastSeenMs: row.lastSeenMs,
          lastCountry: row.lastCountry,
        })),
        account.plan,
        now(),
      ),
      audit,
    });
  }

  async function handleAdminSuspend(
    req: Request,
    env: Env,
    accountId: string,
    suspended: boolean,
  ): Promise<Response> {
    const denied = adminGate(req, env);
    if (denied) return denied;
    let reason = "";
    let message = "";
    try {
      const body = (await req.json()) as { reason?: unknown; message?: unknown };
      if (typeof body.reason === "string") reason = body.reason;
      if (typeof body.message === "string") message = body.message;
    } catch {
      // Reason is optional; an empty body still suspends.
    }
    if (suspended && !reason.trim()) {
      return fail("AUTH_INVALID_REQUEST", "A reason is required to suspend an account.", 400);
    }
    // Unknown accounts 404 instead of silently "suspending" nothing (a
    // typo'd id must never look like an enforcement action).
    const known = await getAdminAccount(env, accountId);
    if (!known) {
      return fail("AUTH_SESSION_INVALID", "Unknown account.", 404);
    }
    const ok = await setSuspended(env, accountId, suspended, reason, message, now());
    if (!ok) {
      return fail("AUTH_SESSION_INVALID", "Unknown account.", 404);
    }
    return json({ accountId, suspended });
  }

  /**
   * Operator timed-Pro grant (Stage 31): lift to Pro for `days` (0 =
   * indefinite manual grant) or drop back to Free. Validated tightly;
   * unknown accounts 404 like suspend does.
   */
  async function handleAdminPlan(req: Request, env: Env, accountId: string): Promise<Response> {
    const denied = adminGate(req, env);
    if (denied) return denied;
    const known = await getAdminAccount(env, accountId);
    if (!known) {
      return fail("AUTH_SESSION_INVALID", "Unknown account.", 404);
    }
    let body: unknown;
    try {
      body = await req.json();
    } catch {
      return fail("AUTH_INVALID_REQUEST", "Request body must be JSON.", 400);
    }
    const fields = (body ?? {}) as Record<string, unknown>;
    const plan =
      fields.plan === "plus"
        ? "plus"
        : fields.plan === "pro"
          ? "pro"
          : fields.plan === "free"
            ? "free"
            : null;
    if (!plan) {
      return fail("AUTH_INVALID_REQUEST", 'plan must be "free", "plus", or "pro".', 400);
    }
    const days = typeof fields.days === "number" ? Math.floor(fields.days) : 0;
    if (!Number.isFinite(days) || days < 0 || days > 3650) {
      return fail("AUTH_INVALID_REQUEST", "days must be 0—3650 (0 = no expiry).", 400);
    }
    const applied = await setAccountPlan(env, accountId, plan, days, now());
    if (!applied) {
      return fail("INTERNAL_ERROR", "Could not update the plan.", 500);
    }
    const orgId = await billingServiceFor(env).orgForAccount(accountId);
    if (plan !== "free") {
      await grantOrgPlan(
        env,
        creditServiceFor(env),
        orgId,
        plan === "pro" ? "plan_pro" : "plan_plus",
        days,
        now(),
      );
    } else {
      await revokeOrgPlan(env, creditServiceFor(env), orgId, now());
    }
    return json({ accountId, orgId, plan, days });
  }

  /** Operator account delete: devices, entitlements, subscriptions, audit go too. */
  async function handleAdminDeleteAccount(
    req: Request,
    env: Env,
    accountId: string,
  ): Promise<Response> {
    const denied = adminGate(req, env);
    if (denied) return denied;
    const gone = await deleteAdminAccount(env, accountId);
    if (!gone.account) {
      return fail("AUTH_SESSION_INVALID", "Unknown account.", 404);
    }
    return json({ deleted: true, accountId });
  }

  /** Operator install delete: one anonymous row incl. suspension + history. */
  async function handleAdminDeleteInstall(
    req: Request,
    env: Env,
    installId: string,
  ): Promise<Response> {
    const denied = adminGate(req, env);
    if (denied) return denied;
    if (!validInstallId(installId)) {
      return fail("AUTH_INVALID_REQUEST", "installId is required.", 400);
    }
    const removed = await deleteAdminInstall(env, installId);
    if (!removed) {
      return fail("AUTH_SESSION_INVALID", "Unknown install.", 404);
    }
    return json({ deleted: true, installId });
  }

  /**
   * Anonymous installs in the operator console (ADR-042): the free base
   * made visible. Same narrow shape as accounts — lookup, inspect,
   * suspend/unsuspend with reason + user message. Installs have no
   * sessions to revoke; suspension is enforced by the desktop's saved
   * standing on its next heartbeat.
   */
  async function handleAdminInstalls(req: Request, env: Env): Promise<Response> {
    const denied = adminGate(req, env);
    if (denied) return denied;
    const params = new URL(req.url).searchParams;
    const installs = await telemetryFor(env).list(
      params.get("search") ?? "",
      Number.parseInt(params.get("limit") ?? "50", 10),
    );
    return json({ installs });
  }

  async function handleAdminInstall(req: Request, env: Env, installId: string): Promise<Response> {
    const denied = adminGate(req, env);
    if (denied) return denied;
    if (!validInstallId(installId)) {
      return fail("AUTH_INVALID_REQUEST", "installId is required.", 400);
    }
    const install = await telemetryFor(env).get(installId);
    if (!install) {
      return fail("AUTH_SESSION_INVALID", "Unknown install.", 404);
    }
    return json({ install });
  }

  async function handleAdminInstallSuspend(
    req: Request,
    env: Env,
    installId: string,
    suspended: boolean,
  ): Promise<Response> {
    const denied = adminGate(req, env);
    if (denied) return denied;
    if (!validInstallId(installId)) {
      return fail("AUTH_INVALID_REQUEST", "installId is required.", 400);
    }
    let reason = "";
    let message = "";
    try {
      const body = (await req.json()) as { reason?: unknown; message?: unknown };
      if (typeof body.reason === "string") reason = body.reason;
      if (typeof body.message === "string") message = body.message;
    } catch {
      // Reason is optional; an empty body still suspends.
    }
    if (suspended && !reason.trim()) {
      return fail("AUTH_INVALID_REQUEST", "A reason is required to suspend an install.", 400);
    }
    const ok = await telemetryFor(env).setSuspended(installId, suspended, reason, message, now());
    if (!ok) {
      return fail("AUTH_SESSION_INVALID", "Unknown install.", 404);
    }
    return json({ installId, suspended });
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
    const deviceId = (body as { deviceId?: unknown })?.deviceId;
    const accountId = (body as { accountId?: unknown })?.accountId;
    if (typeof refreshToken !== "string" || !refreshToken) {
      return fail("AUTH_INVALID_REQUEST", "refreshToken is required.", 400);
    }
    if (!configured(env)) {
      return fail("BACKEND_NOT_CONFIGURED", "Backend is not configured.", 503);
    }
    // Legacy compatibility: builds predating device binding send only the
    // token. They rotate unbound (the token itself is still Supabase-
    // verified below); binding applies once the machine updates and starts
    // sending its ids. Never strand an old build on a 400 here.
    const bound = typeof accountId === "string" && accountId && validDeviceId(deviceId);
    if (bound) {
      // Device binding (ADR-040): a refresh token is only useful on the
      // machine it was issued to. Unknown machines are registered as pending
      // (so the owner sees the attempt) and denied; the token never leaves
      // the approved device graph.
      const gate = await gateDevice(env, accountId as string, deviceId as string, req);
      if (!gate.ok) return gate.response;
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
      user?: { id?: string };
    };
    if (!session.access_token) {
      return fail("AUTH_SESSION_INVALID", "Session is no longer valid; sign in again.", 401);
    }
    // The rotated session must belong to the account the device claims.
    // A token lifted from one account cannot refresh against another's
    // device, even an approved one. Legacy (unbound) rotations skip this:
    // Supabase itself verified the token, and there is no claimed account.
    if (bound && session.user?.id && session.user.id !== accountId) {
      return fail("AUTH_SESSION_INVALID", "Session is no longer valid; sign in again.", 401);
    }
    if (bound) {
      await registryFor(env).heartbeat(
        accountId as string,
        deviceId as string,
        requestCountry(req),
        now(),
      );
    }
    return json({
      accessToken: session.access_token,
      accessExpiresAtMs: Date.now() + (session.expires_in ?? 3600) * 1000,
      refreshToken: session.refresh_token ?? refreshToken,
      deviceStatus: "active" as const,
    });
  }

  async function handleRevoke(req: Request, env: Env): Promise<Response> {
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
    // Behavior signal: stamp presence so the console shows when the machine
    // was last active — signing out stays visible instead of going stale.
    // (Standing untouched: sign-out is not revocation; the machine may
    // return, and its row stays for the owner to manage.)
    await registryFor(env).heartbeat(accountId, deviceId as string, requestCountry(req), now());
    return new Response(null, { status: 204 });
  }

  return async function fetchHandler(
    req: Request,
    env: Env,
    executionCtx?: { waitUntil(task: Promise<unknown>): void },
  ): Promise<Response> {
    const url = new URL(req.url);
    const path = url.pathname;
    try {
      if (req.method === "GET" && path === "/health") {
        return json({ status: "ok", version: "v1" });
      }
      if (req.method === "GET" && path === "/version") {
        // Informational only — no client gates on this. Pro has no device
        // cap ("unlimited"); Free covers FREE_DEVICE_CAP machines.
        return json({
          api: "v1",
          planVersion: 1,
          freeProfileCap: FREE_PROFILE_CAP,
          freeDeviceCap: FREE_DEVICE_CAP,
          proDeviceCap: "unlimited",
        });
      }
      if (req.method === "POST" && path === "/v1/leads") {
        if (!rateLimit("leads", 12, 60_000)) {
          return fail("LEAD_RATE_LIMITED", "Too many requests. Try again shortly.", 429);
        }
        return handleLeadCreate(req, env, leadsFor(env), now);
      }
      if (req.method === "POST" && path === "/v1/auth/send-email") {
        return handleAuthSendEmailHook(req, env);
      }
      if (req.method === "POST" && path === "/v1/auth/sign-in") return handleSignIn(req, env);
      if (req.method === "GET" && path === "/v1/auth/poll") return handlePoll(req, env);
      if (req.method === "GET" && path === "/v1/auth/callback") {
        return handleCallbackPage(req);
      }
      if (req.method === "GET" && path.startsWith("/v1/auth/callback/")) {
        return handleCallbackPage(req);
      }
      if (req.method === "POST" && path === "/v1/auth/complete") {
        return handleComplete(req, env);
      }
      if (req.method === "GET" && path === "/") {
        return new Response(landingPage(), {
          headers: { "content-type": "text/html; charset=utf-8" },
        });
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
      // Operator console (ADR-041). The page itself holds no authority —
      // every call it makes re-presents the operator key.
      if (req.method === "GET" && path === "/admin") {
        const target = `${(env.KERES_PUBLIC_SITE ?? "https://app.keresruntime.com").replace(/\/$/, "")}/admin`;
        return Response.redirect(target, 302);
      }
      if (req.method === "GET" && path === "/v1/entitlements") {
        return handleEntitlements(req, env);
      }
      if (path === "/v1/devices") return handleDevices(req, env);
      if (req.method === "POST" && path === "/v1/devices/approve") {
        return handleApprove(req, env);
      }
      if (path.startsWith("/v1/admin/billing/")) {
        const denied = adminGate(req, env);
        if (denied) return denied;
        try {
          if (req.method === "GET" && path === "/v1/admin/billing/status") {
            return json(billingServiceFor(env).billingStatus());
          }
          if (req.method === "POST" && path === "/v1/admin/billing/checkout-test") {
            const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
            const sku = typeof body.sku === "string" ? body.sku : "plan_pro";
            if (
              sku !== "plan_plus" &&
              sku !== "plan_pro" &&
              sku !== "pack_10k" &&
              sku !== "addon_always_on"
            ) {
              return fail("BILLING_INVALID_SKU", "Unknown plan or pack.", 400);
            }
            return json(await billingServiceFor(env).testCheckout(sku));
          }
        } catch (error) {
          if (error instanceof Error) {
            return fail("BILLING_SELF_TEST_FAILED", error.message, 503);
          }
          return fail("BILLING_SELF_TEST_FAILED", "Billing self-test failed.", 500);
        }
      }

      if (path === "/v1/admin/orgs" && req.method === "GET") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        const params = new URL(req.url).searchParams;
        return json({
          organizations: await listAdminOrgs(
            env,
            params.get("search") ?? "",
            Number.parseInt(params.get("limit") ?? "100", 10),
          ),
        });
      }

      if (path === "/v1/admin/ledger/overview" && req.method === "GET") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        return json(await getAdminLedgerOverview(env));
      }

      {
        const ledgerOrg = /^\/v1\/admin\/orgs\/([^/]+)\/ledger\/?$/.exec(path);
        if (ledgerOrg && req.method === "GET") {
          const denied = adminGate(req, env);
          if (denied) return denied;
          const orgId = decodeURIComponent(ledgerOrg[1]);
          if (!/^[A-Za-z0-9:_-]{1,128}$/.test(orgId)) {
            return fail("AUTH_INVALID_REQUEST", "Organization reference is invalid.", 400);
          }
          return json(await getAdminOrgLedger(env, orgId, 300));
        }
      }

      {
        const ledgerEntry = /^\/v1\/admin\/ledger\/entries\/([^/]+)\/?$/.exec(path);
        if (ledgerEntry && req.method === "GET") {
          const denied = adminGate(req, env);
          if (denied) return denied;
          const entry = await getAdminLedgerEntry(env, decodeURIComponent(ledgerEntry[1]));
          if (!entry) return fail("NOT_FOUND", "Ledger entry not found.", 404);
          return json({ entry });
        }
      }

      {
        const orgMatch = /^\/v1\/admin\/orgs\/([^/]+)\/(plan|credits)\/?$/.exec(path);
        if (orgMatch && req.method === "POST") {
          const denied = adminGate(req, env);
          if (denied) return denied;
          const orgId = decodeURIComponent(orgMatch[1]);
          if (!/^[A-Za-z0-9:_-]{1,128}$/.test(orgId)) {
            return fail("AUTH_INVALID_REQUEST", "Organization reference is invalid.", 400);
          }
          const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
          try {
            if (orgMatch[2] === "plan") {
              if (body.sku === "plan_free") {
                await revokeOrgPlan(env, creditServiceFor(env), orgId, now());
                return json({ orgId, plan: "free" });
              }
              const sku = body.sku === "plan_plus" ? "plan_plus" : "plan_pro";
              const days = Math.max(0, Math.min(3650, Math.floor(Number(body.days) || 0)));
              return json(await grantOrgPlan(env, creditServiceFor(env), orgId, sku, days, now()));
            }
            const amount = Math.floor(Number(body.credits) || 0);
            const reason = typeof body.reason === "string" ? body.reason : "Manual operator grant";
            const balance = await addOrgCredits(
              env,
              creditServiceFor(env),
              orgId,
              amount,
              reason,
              now(),
            );
            return json({ orgId, balanceCredits: balance });
          } catch (error) {
            if (error instanceof AdminConfigError) {
              return fail(error.code, error.message, error.status);
            }
            return fail("ADMIN_ORG_UPDATE_FAILED", "Could not update the organization.", 500);
          }
        }
      }

      {
        const workspaceMatch = /^\/v1\/admin\/orgs\/([^/]+)\/workspaces\/?$/.exec(path);
        if (workspaceMatch && req.method === "POST") {
          const denied = adminGate(req, env);
          if (denied) return denied;
          const orgId = decodeURIComponent(workspaceMatch[1]);
          if (!/^[A-Za-z0-9:_-]{1,128}$/.test(orgId)) {
            return fail("AUTH_INVALID_REQUEST", "Organization reference is invalid.", 400);
          }
          const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
          try {
            const summary = await billingServiceFor(env).summary(orgId);
            const workspace = await new TenancyService(tenancyFor(env), now).createWorkspaceAsAdmin(
              orgId,
              typeof body.name === "string" ? body.name : "Workspace",
              summary.plan.workspaceLimit,
            );
            return json({ workspace }, 201);
          } catch (error) {
            if (error instanceof TenancyError) {
              return fail(error.code, error.message, error.status);
            }
            return fail("ADMIN_WORKSPACE_CREATE_FAILED", "Could not create the workspace.", 500);
          }
        }
      }

      if (path === "/v1/admin/ai/routing") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        try {
          if (req.method === "GET") {
            return json({
              route: (await getRuntimeSetting(env, "ai_route")) ?? { mode: "auto" },
            });
          }
          if (req.method === "PUT" || req.method === "POST") {
            const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
            const route = await setAiRoute(env, {
              mode: body.mode,
              providerId: body.providerId,
            });
            return json({ route });
          }
        } catch (error) {
          if (error instanceof AdminConfigError) {
            return fail(error.code, error.message, error.status);
          }
          return fail("ADMIN_AI_FAILED", "Could not update AI routing.", 500);
        }
      }

      if (path === "/v1/admin/ai/providers/order") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        if (req.method !== "PUT" && req.method !== "POST") {
          return fail("NOT_FOUND", "Unknown endpoint.", 404);
        }
        try {
          const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
          const ids = Array.isArray(body.ids)
            ? body.ids.filter((id): id is string => typeof id === "string")
            : [];
          await reorderAiProviders(env, ids);
          return json({ ok: true, ids });
        } catch (error) {
          if (error instanceof AdminConfigError) {
            return fail(error.code, error.message, error.status);
          }
          return fail("ADMIN_AI_FAILED", "Could not reorder providers.", 500);
        }
      }

      if (path === "/v1/admin/ai/providers") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        if (req.method === "GET") {
          return json({ providers: await listAiProviders(env) });
        }
        if (req.method === "POST") {
          try {
            const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
            const label = typeof body.label === "string" ? body.label : "";
            if (!label.trim()) {
              return fail("AI_INVALID_PROVIDER", "Provider label is required.", 400);
            }
            const providerId = providerIdFromLabel(label);
            const saved = await saveAiProvider(env, providerId, {
              label,
              kind: typeof body.kind === "string" ? body.kind : "openai_compatible",
              baseUrl: typeof body.baseUrl === "string" ? body.baseUrl : undefined,
              apiKey: typeof body.apiKey === "string" ? body.apiKey : undefined,
              enabled: body.enabled !== false,
              priority: Number(body.priority) || 100,
              supportsZdr: body.supportsZdr === true,
              timeoutMs: Number(body.timeoutMs) || 60_000,
            });
            const models = await discoverAiModels(env, providerId, deps?.llmFetch ?? fetch).catch(
              () => null,
            );
            return json({ provider: saved, models: models?.models ?? [] });
          } catch (error) {
            if (error instanceof AdminConfigError) {
              return fail(error.code, error.message, error.status);
            }
            return fail("ADMIN_AI_FAILED", "Could not add the provider.", 500);
          }
        }
      }

      {
        const providerMatch =
          /^\/v1\/admin\/ai\/providers\/([^/]+)(\/test|\/tools-test|\/models)?\/?$/.exec(path);
        if (providerMatch) {
          const denied = adminGate(req, env);
          if (denied) return denied;
          const providerId = decodeURIComponent(providerMatch[1]);
          try {
            if (providerMatch[2] === "/test" && req.method === "POST") {
              return json(await testAiProvider(env, providerId, deps?.llmFetch ?? fetch));
            }
            if (providerMatch[2] === "/tools-test" && req.method === "POST") {
              const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
              return json(
                await testAiProviderTools(
                  env,
                  providerId,
                  { baseUrl: typeof body.baseUrl === "string" ? body.baseUrl : undefined },
                  deps?.llmFetch ?? fetch,
                ),
              );
            }
            if (providerMatch[2] === "/models" && req.method === "POST") {
              return json(await discoverAiModels(env, providerId, deps?.llmFetch ?? fetch));
            }
            if (req.method === "PUT") {
              const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
              return json(
                await saveAiProvider(env, providerId, {
                  label: typeof body.label === "string" ? body.label : undefined,
                  kind: typeof body.kind === "string" ? body.kind : undefined,
                  baseUrl: typeof body.baseUrl === "string" ? body.baseUrl : undefined,
                  model: typeof body.model === "string" ? body.model : undefined,
                  apiKeyRef: typeof body.apiKeyRef === "string" ? body.apiKeyRef : undefined,
                  apiKey: typeof body.apiKey === "string" ? body.apiKey : undefined,
                  enabled: body.enabled !== false,
                  priority: Number(body.priority) || 100,
                  supportsZdr: body.supportsZdr === true,
                  timeoutMs: Number(body.timeoutMs) || 60_000,
                }),
              );
            }
            if (req.method === "DELETE") {
              await deleteAiProvider(env, providerId);
              return json({ deleted: true, providerId });
            }
          } catch (error) {
            if (error instanceof AdminConfigError) {
              return fail(error.code, error.message, error.status);
            }
            return fail("ADMIN_AI_FAILED", "Could not update the provider.", 500);
          }
        }
      }

      if (path === "/v1/admin/email/status" && req.method === "GET") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        return json(await smtpStatus(env));
      }

      if (path === "/v1/admin/email/apply" && req.method === "POST") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        try {
          return json(await applySmtpToSupabaseAuth(env));
        } catch (error) {
          if (error instanceof AdminConfigError) {
            return fail(error.code, error.message, error.status);
          }
          return fail("SMTP_APPLY_FAILED", "Could not apply the SMTP settings.", 500);
        }
      }

      if (path === "/v1/admin/email/test" && req.method === "POST") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        const result = await sendTestLeadAlert(env);
        await audit(env, {
          action: "email.test",
          target: "lead-alert",
          detail: { ok: result.ok },
        });
        return json(
          { ok: result.ok, message: result.ok ? "Test alert sent." : result.error },
          result.ok ? 200 : 502,
        );
      }

      if (path === "/v1/admin/leads" && req.method === "GET") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        const params = new URL(req.url).searchParams;
        return json({
          leads: await leadsFor(env).list({
            search: params.get("search") ?? "",
            status: params.get("status") ?? "",
            limit: Number(params.get("limit")) || 100,
          }),
        });
      }

      {
        const leadMatch = /^\/v1\/admin\/leads\/([^/]+)\/?$/.exec(path);
        if (leadMatch && req.method === "PATCH") {
          const denied = adminGate(req, env);
          if (denied) return denied;
          const requestId = decodeURIComponent(leadMatch[1]);
          const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
          const status = body.status;
          if (status !== "new" && status !== "contacted" && status !== "closed") {
            return fail("LEAD_INVALID_STATUS", "Status must be new, contacted, or closed.", 400);
          }
          const updated = await leadsFor(env).update(requestId, { status });
          if (!updated) return fail("LEAD_NOT_FOUND", "Build request not found.", 404);
          await audit(env, {
            action: "lead.status",
            target: requestId,
            detail: { status },
          });
          return json({ ok: true, requestId, status });
        }
      }

      if (path === "/v1/admin/vault/catalog" && req.method === "GET") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        return json({ keys: await vaultCatalog(env) });
      }

      if (path === "/v1/admin/vault" && req.method === "GET") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        return json({ secrets: await listVault(env) });
      }

      {
        const vaultMatch = /^\/v1\/admin\/vault\/([A-Z][A-Z0-9_]{1,96})(\/test)?\/?$/.exec(path);
        if (vaultMatch) {
          const denied = adminGate(req, env);
          if (denied) return denied;
          const keyId = vaultMatch[1];
          try {
            if (vaultMatch[2] === "/test" && req.method === "POST") {
              return json(await testVault(env, keyId));
            }
            if (req.method === "PUT") {
              const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
              return json(
                await putVault(env, keyId, {
                  value: typeof body.value === "string" ? body.value : "",
                  environment: body.environment === "staging" ? "staging" : "production",
                  provider: typeof body.provider === "string" ? body.provider : "",
                  label: typeof body.label === "string" ? body.label : "",
                  expiresAtMs: Number(body.expiresAtMs) || 0,
                }),
              );
            }
            if (req.method === "DELETE") {
              await deleteVault(env, keyId);
              return json({ deleted: true, keyId });
            }
          } catch (error) {
            if (error instanceof AdminConfigError) {
              return fail(error.code, error.message, error.status);
            }
            return fail(
              "ADMIN_VAULT_FAILED",
              error instanceof Error ? error.message : "Could not update the secret.",
              500,
            );
          }
        }
      }

      if (path === "/v1/admin/audit" && req.method === "GET") {
        const denied = adminGate(req, env);
        if (denied) return denied;
        const params = new URL(req.url).searchParams;
        return json({
          events: await listAdminAudit(env, {
            action: params.get("action") ?? undefined,
            orgId: params.get("orgId") ?? undefined,
            accountId: params.get("accountId") ?? undefined,
            workspaceId: params.get("workspaceId") ?? undefined,
            actor: params.get("actor") ?? undefined,
            fromMs: Number.parseInt(params.get("fromMs") ?? "", 10) || undefined,
            toMs: Number.parseInt(params.get("toMs") ?? "", 10) || undefined,
            limit: Number.parseInt(params.get("limit") ?? "100", 10),
          }),
        });
      }

      if (req.method === "GET" && path === "/v1/admin/accounts") {
        return handleAdminAccounts(req, env);
      }
      if (req.method === "GET" && path === "/v1/admin/installs") {
        return handleAdminInstalls(req, env);
      }
      {
        // /v1/admin/installs/<id>[ /suspend | /unsuspend]
        const installMatch = /^\/v1\/admin\/installs\/([^/]+)(\/(suspend|unsuspend))?\/?$/.exec(
          path,
        );
        if (installMatch) {
          const installId = decodeURIComponent(installMatch[1]);
          const action = installMatch[3];
          if (req.method === "GET" && !action) return handleAdminInstall(req, env, installId);
          if (req.method === "DELETE" && !action)
            return handleAdminDeleteInstall(req, env, installId);
          if (req.method === "POST" && action === "suspend") {
            return handleAdminInstallSuspend(req, env, installId, true);
          }
          if (req.method === "POST" && action === "unsuspend") {
            return handleAdminInstallSuspend(req, env, installId, false);
          }
        }
      }
      {
        // /v1/admin/accounts/<id>[ /suspend | /unsuspend | /plan]
        const match = /^\/v1\/admin\/accounts\/([^/]+)(\/(suspend|unsuspend|plan))?\/?$/.exec(path);
        if (match) {
          const accountId = decodeURIComponent(match[1]);
          const action = match[3];
          // Supabase ids are uuids; keep the charset tight (no path tricks,
          // no PostgREST operator injection — values still travel encoded).
          if (!/^[A-Za-z0-9:_-]{1,128}$/.test(accountId)) {
            return fail("AUTH_INVALID_REQUEST", "accountId is required.", 400);
          }
          if (req.method === "GET" && !action) return handleAdminAccount(req, env, accountId);
          if (req.method === "DELETE" && !action) {
            return handleAdminDeleteAccount(req, env, accountId);
          }
          if (req.method === "POST" && action === "suspend") {
            return handleAdminSuspend(req, env, accountId, true);
          }
          if (req.method === "POST" && action === "unsuspend") {
            return handleAdminSuspend(req, env, accountId, false);
          }
          if (req.method === "POST" && action === "plan") {
            return handleAdminPlan(req, env, accountId);
          }
        }
      }
      if (req.method === "POST" && path === "/v1/auth/revoke") return handleRevoke(req, env);
      if (req.method === "POST" && path === "/v1/auth/refresh") {
        return handleRefresh(req, env);
      }
      if (req.method === "POST" && path === "/v1/telemetry/heartbeat") {
        return handleTelemetry(req, env);
      }
      if (req.method === "GET" && path === "/v1/notifications") {
        return handleBroadcasts(req, env);
      }
      if (req.method === "GET" && path === "/v1/notifications/mine") {
        return handleMyBroadcasts(req, env);
      }
      if (req.method === "GET" && path === "/v1/admin/notifications") {
        return handleAdminBroadcasts(req, env);
      }
      if (req.method === "POST" && path === "/v1/admin/notifications") {
        return handleBroadcastCreate(req, env);
      }
      {
        // /v1/admin/notifications/<id> — broadcast ids are `bc_<base36>_<12>`.
        const notifMatch = /^\/v1\/admin\/notifications\/([^/]+)\/?$/.exec(path);
        if (notifMatch && req.method === "DELETE") {
          return handleBroadcastDelete(req, env, decodeURIComponent(notifMatch[1]));
        }
      }
      if (path.startsWith("/v1/triggers") || path.startsWith("/v1/hooks/")) {
        const triggerResponse = await handleTriggerRequest(
          {
            storeFor: triggerStoreFor,
            cloudFor,
            verifySession:
              deps?.cloudSession ??
              (async (request, workerEnv) => sessionAccount(request, workerEnv)),
            resolveWorkspace: async (accountId, requested, permission) => {
              const service = new TenancyService(tenancyFor(env), now);
              const target = requested
                ? requested
                : (await service.ensurePersonal(accountId)).workspace.workspaceId;
              const access = await service.workspaceFor(
                accountId,
                target,
                permission ?? "cloud.read",
              );
              return {
                orgId: access.org.orgId,
                workspaceId: access.workspace.workspaceId,
              };
            },
            now,
          },
          req,
          env,
          path,
          url,
        );
        if (triggerResponse) return triggerResponse;
      }
      if (path.startsWith("/v1/pwa")) {
        const pwaResponse = await pwa(req, env, path, url);
        if (pwaResponse) return pwaResponse;
      }
      if (
        path.startsWith("/v1/billing/") ||
        (path.startsWith("/v1/orgs/") && path.endsWith("/billing")) ||
        path === "/v1/webhooks/billing/freemius"
      ) {
        const billingResponse = await billingGateway(req, env, path, url);
        if (billingResponse) return billingResponse;
      }
      if (path === "/v1/llm/chat") {
        const llmResponse = await llmGateway(req, env, path, url);
        if (llmResponse) return llmResponse;
      }
      if (
        /^\/v1\/admin\/orgs\/[^/]+\/credits/.test(path) ||
        /^\/v1\/orgs\/[^/]+\/(credits|workspaces\/[^/]+\/credits)/.test(path)
      ) {
        const creditResponse = await creditGateway(req, env, path, url);
        if (creditResponse) return creditResponse;
      }
      if (
        path.startsWith("/v1/admin/announcements") ||
        path.startsWith("/v1/announcements") ||
        path.startsWith("/v1/client/announcements")
      ) {
        const announcementResponse = await announcements(req, env, path, url);
        if (announcementResponse) return announcementResponse;
      }
      if (
        path.startsWith("/v1/client") ||
        /^\/v1\/orgs\/[^/]+\/workspaces\/[^/]+\/(access-keys|seats|messages)/.test(path)
      ) {
        const clientResponse = await clientAccess(req, env, path, url);
        if (clientResponse) return clientResponse;
      }
      if (path.startsWith("/v1/orgs")) {
        const tenancyResponse = await tenancy(req, env, path, url);
        if (tenancyResponse) return tenancyResponse;
      }
      {
        // Cloud control plane (Stage 31A, ADR-060). Session routes verify the
        // Keres account; runner routes verify a short-lived machine token.
        // Keres Remote presents the same account through its opaque cookie.
        const cloudResponse = await handleCloudRequest(
          {
            service: cloudFor(env),
            verifySession:
              deps?.cloudSession ??
              (async (request, workerEnv) => sessionAccount(request, workerEnv)),
            entitlement: deps?.cloudEntitlement ?? fetchEntitlement,
            resolveWorkspace: async (accountId, requested, permission) => {
              const service = new TenancyService(tenancyFor(env), now);
              const target = requested
                ? requested
                : (await service.ensurePersonal(accountId)).workspace.workspaceId;
              const access = await service.workspaceFor(
                accountId,
                target,
                permission ?? "cloud.read",
              );
              return {
                orgId: access.org.orgId,
                workspaceId: access.workspace.workspaceId,
              };
            },
            waitUntil: executionCtx ? (task) => executionCtx.waitUntil(task) : undefined,
            now,
          },
          req,
          env,
          path,
          url,
        );
        if (cloudResponse) return cloudResponse;
      }
      {
        // Managed integrations (ADR-072): the platform Composio key lives
        // only here; every user-scoped call is namespaced server-side.
        const integrationsResponse = await handleIntegrationsRequest(
          {
            cloud: cloudFor(env),
            verifySession:
              deps?.cloudSession ??
              (async (request, workerEnv) => sessionAccount(request, workerEnv)),
            entitlement: deps?.cloudEntitlement ?? fetchEntitlement,
            now,
            fetchImpl: deps?.integrationsFetch,
            creditServiceFor,
            orgForAccount: async (workerEnv, accountId) =>
              new BillingService(workerEnv, creditServiceFor(workerEnv), now).orgForAccount(
                accountId,
              ),
          },
          req,
          env,
          path,
        );
        if (integrationsResponse) return integrationsResponse;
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
  async fetch(req: Request, env: Env, ctx?: ExecutionContext): Promise<Response> {
    const effective = await materializeVaultEnv(env);
    if (effective.LINKS) {
      return createApp({ links: createKvLinkStore(effective.LINKS) })(req, effective, ctx);
    }
    return app(req, effective, ctx);
  },
  /**
   * Cron trigger (every minute): wake due machines, queue overlapping jobs,
   * and run the runaway-billing watchdog. Idempotent by occurrence id.
   */
  async scheduled(_controller: ScheduledController, env: Env): Promise<void> {
    const effective = await materializeVaultEnv(env);
    const cloud = productionCloudService(effective);
    if (!cloud) return;
    const tenancyStore = configured(env) ? new SupabaseTenancyStore(env) : new MemoryTenancyStore();
    const tenancyService = new TenancyService(tenancyStore, Date.now);
    cloud.setExecutionGate(async (orgId, workspaceId) => {
      if (!workspaceId) return { blocked: false, reason: "" };
      const workspace = await tenancyService.workspaceById(workspaceId);
      if (orgId && workspace.org.orgId !== orgId) {
        return { blocked: true, reason: "Workspace not found." };
      }
      const state = availabilityState(workspace.workspace, Date.now());
      return {
        blocked: state.executionBlocked,
        reason: state.executionBlocked ? "Workspace execution is paused by the agency." : "",
      };
    });
    if (env.CLOUD_CREDITS_ENFORCED === "1") {
      const credits = new CreditService(
        configured(env) ? new SupabaseCreditStore(env) : new MemoryCreditStore(),
        Date.now,
        Number(env.CLOUD_CREDIT_MARKUP) || DEFAULT_MARKUP,
      );
      cloud.setCreditHooks({
        reserve: async (orgId, workspaceId, runId, creditWeight) => {
          let workspaceBudgetCredits = 0;
          try {
            const workspace = await tenancyService.workspaceById(workspaceId);
            workspaceBudgetCredits = Math.max(
              0,
              Math.floor(Number(workspace.workspace.settings.creditBudget) || 0),
            );
          } catch {
            // No workspace metadata: fall back to the org wallet only.
          }
          const maxJobMinutes = Number(env.CLOUD_MAX_JOB_MINUTES) || DEFAULT_CAPS.maxJobMinutes;
          const holdCredits = computeHoldCredits(maxJobMinutes, creditWeight);
          await credits.reserve({
            orgId,
            workspaceId,
            runId,
            credits: holdCredits,
            workspaceBudgetCredits,
          });
        },
        settle: async (orgId, _workspaceId, runId, seconds, creditWeight, meta) => {
          await credits.settleRun(
            orgId,
            runId,
            [{ kind: "compute", quantity: seconds, weight: creditWeight }],
            meta,
          );
        },
        release: async (orgId, _workspaceId, runId) => {
          await credits.releaseRun(orgId, runId);
        },
        chargeNetwork: async (orgId, workspaceId, runId, providerCostUsd, breakdown) => {
          const result = await credits.chargeRawCost({
            orgId,
            workspaceId,
            runId,
            idempotencyKey: `network:${orgId}:${runId}`,
            providerCostUsd,
            breakdown,
          });
          return result.chargedCredits;
        },
      });
      await credits.expireAll();
    }
    await cloud.tick();
  },
};
