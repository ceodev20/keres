// Shared backend shapes. Mirrors api/AUTH_API.md §4 (camelCase) and the
// Rust AuthProvider contract (src-tauri/src/auth/provider.rs).
// Service data only — never workspace data.

export type Plan = "free" | "plus" | "pro";

export interface BackendEntitlement {
  plan: Plan;
  planVersion: number;
  profileCap: number | null; // Free = 3, Pro = null (unlimited)
  syncEnabled: boolean;
  cliEnabled: boolean;
  cloudEnabled: boolean;
  /** Monthly Always-On Watchers add-on is active (legacy boolean). */
  alwaysOnActive?: boolean;
  addonAlwaysOnPeriodEndMs?: number;
  /** Managed Always-On workspaces included by the plan. */
  alwaysOnIncluded?: number;
  /** Purchased/extra managed Always-On workspaces. */
  addonAlwaysOnQuantity?: number;
  /** Total managed Always-On slots = included + purchased. */
  alwaysOnSlots?: number;
  /** Selected machine pack and its derived limits (cloud accounts). */
  cloudPack?: "efficient" | "balanced" | "power";
  computeMinutesLimit?: number;
  volumeGb?: number;
  cloudFilesQuotaBytes?: number;
  addonComputeQuantity?: number;
  addonStorageActive?: boolean;
  addonStorageQuantity?: number;
  addonComputeOnceMinutes?: number;
  addonStorageOnceUntilMs?: number;
  addonOnceExpiresAtMs?: number;
  cloudPeriodStartMs?: number;
  cloudPeriodEndMs?: number;
  /** Operator grant window end (0 = none/purchase). Desktop ignores unknown fields safely. */
  proExpiresAtMs?: number;
}

export type BackendDeviceStatus = "active" | "pending" | "revoked";

export interface BackendDevice {
  deviceId: string;
  name: string;
  platform: string;
  revoked: boolean;
  lastSeenMs: number;
  isThisDevice: boolean;
  status: BackendDeviceStatus;
  client: string;
  lastCountry: string;
  appVersion: string;
  signInCount: number;
  registeredAtMs: number;
}

export interface SignInLinkResponse {
  linkId: string;
  url: string;
  expiresAtMs: number;
}

export interface PollResponse {
  status: "pending" | "complete";
  accountId?: string;
  displayLabel?: string;
  deviceId?: string;
  // Short-lived access material only. Refresh tokens are issued as
  // HttpOnly cookies / Supabase session flows, never logged.
  accessToken?: string;
  accessExpiresAtMs?: number;
  refreshToken?: string;
  entitlement?: BackendEntitlement;
  // Trust standing of the polling device. "pending" means the owner has not
  // approved this machine yet: the entitlement above is Free-shaped and
  // approvalRequired is true. "revoked" means the owner cut this machine
  // off: sign in again from scratch.
  deviceStatus?: BackendDeviceStatus;
  approvalRequired?: boolean;
  // Operator suspension (ADR-041): the whole account is cut off from Pro
  // value. Local data on the machine is untouched.
  suspended?: boolean;
  /** Operator-authored notice shown in-app on suspended machines. */
  suspendedMessage?: string;
}

export interface ErrorBody {
  code: string;
  message: string;
}

export interface Env {
  SUPABASE_URL?: string;
  SUPABASE_ANON_KEY?: string;
  SUPABASE_SERVICE_ROLE_KEY?: string;
  /** Single operator key for /v1/admin/*. Absent = admin disabled. */
  ADMIN_API_KEY?: string;
  /** Base64 32-byte AES-GCM key for the operator secret vault. */
  KERES_VAULT_KEY?: string;
  /** Deployment label shown by the operator console. */
  KERES_ENVIRONMENT?: string;
  /** Workers KV binding for pending sign-in links (global across isolates). */
  LINKS?: KVNamespace;
  KERES_API_VERSION?: string;
  /** Canonical public origin used in emailed links and cloud view URLs. */
  PUBLIC_ORIGIN?: string;
  /** Provider-neutral billing (Stage 33). Freemius IDs are product metadata. */
  FREEMIUS_PRODUCT_ID?: string;
  FREEMIUS_PLAN_PLUS_ID?: string;
  FREEMIUS_PLAN_PRO_ID?: string;
  /** Legacy Agency plan, grandfathered only. */
  FREEMIUS_PLAN_AGENCY_ID?: string;
  FREEMIUS_PACK_10K_ID?: string;
  FREEMIUS_ADDON_ALWAYS_ON_ID?: string;
  FREEMIUS_SECRET_KEY?: string;
  FREEMIUS_DEVELOPER_ID?: string;
  FREEMIUS_PUBLIC_KEY?: string;
  /** "false" switches checkout to production; anything else is sandbox. */
  FREEMIUS_SANDBOX?: string;
  /** R2 bucket for encrypted profile bundles (ADR-060/061). */
  CLOUD_BUNDLES?: R2Bucket;
  /** Managed cloud provider secrets (server-side only). */
  FLY_API_TOKEN?: string;
  /** Platform Composio project key (ADR-072). Server-only secret. */
  COMPOSIO_API_KEY?: string;
  /** AES key material for custom trigger signing secrets at rest. */
  KERES_TRIGGER_SECRET?: string;
  /** Managed LLM providers (Stage 32F). Server-only secrets. */
  DEEPSEEK_API_KEY?: string;
  DEEPSEEK_BASE_URL?: string;
  DEEPSEEK_MODEL?: string;
  OPENROUTER_API_KEY?: string;
  OPENROUTER_BASE_URL?: string;
  KERES_LLM_MODEL?: string;
  /** Overall server request budget for one LLM call (below edge timeout). */
  KERES_LLM_REQUEST_BUDGET_MS?: string;
  KERES_PUBLIC_SITE?: string;
  FLY_APP_NAME?: string;
  FLY_ORG_SLUG?: string;
  KERES_CLOUD_IMAGE?: string;
  /** Task schema the configured runner image supports (must be >= CLOUD_TASK_SCHEMA_VERSION). */
  KERES_CLOUD_RUNNER_SCHEMA?: string;
  KERES_CLOUD_CONTROL_URL?: string;
  CLOUD_ESCROW_KEY?: string;
  KERES_CLOUD_VOLUME_GB?: string;
  CLOUD_MONTHLY_MINUTES?: string;
  CLOUD_MAX_JOB_MINUTES?: string;
  /** "1" enables managed credit enforcement for org workspaces. */
  CLOUD_CREDITS_ENFORCED?: string;
  /** "1" forces managed Cloud to ephemeral per-run machines (no volumes). */
  CLOUD_EPHEMERAL_ONLY?: string;
  /** Interactive streaming transport: "selkies" (default) or "novnc". */
  CLOUD_STREAM_TRANSPORT?: string;
  /** Public pinned image for self-hosted (BYO) runners. */
  KERES_BYO_IMAGE?: string;
  /** Retail markup over raw COGS (default 3). */
  CLOUD_CREDIT_MARKUP?: string;
  /** Cloud Files quota per account; defaults to 10 GiB. */
  CLOUD_FILES_QUOTA_BYTES?: string;
  /** Canonical PWA origin used for cookie/origin checks. */
  PWA_ORIGIN?: string;
  /** HMAC key for hashing opaque PWA session tokens at rest. */
  PWA_SESSION_KEY?: string;
  /** Web Push VAPID identity. Private key is a JWK JSON string. */
  VAPID_PUBLIC_KEY?: string;
  VAPID_PRIVATE_KEY?: string;
  VAPID_SUBJECT?: string;
  /** Cloudflare Email Sending binding for operator lead alerts (restricted to hello@). */
  LEAD_EMAIL?: SendEmail;
  /** Unrestricted auth-email binding when the account plan allows arbitrary recipients. */
  AUTH_EMAIL?: SendEmail;
  /** Lead alert sender/recipient; seeded from the encrypted vault when present. */
  LEAD_FROM?: string;
  LEAD_NOTIFY_TO?: string;
  /** Global outbound sender + Reply-To header (hello@keresruntime.com). */
  EMAIL_FROM?: string;
  AUTH_EMAIL_FROM?: string;
  EMAIL_REPLY_TO?: string;
  /** Standard Webhooks secret for the Supabase Send Email Hook (v1,whsec_...). */
  SEND_EMAIL_HOOK_SECRET?: string;
  /** Optional explicit Supabase Send Email Hook URL override. */
  AUTH_HOOK_URI?: string;
  /** Optional Brevo transactional API fallback when no send_email binding exists. */
  BREVO_API_KEY?: string;
  /** Supabase Management API token used to apply vault SMTP settings to Auth. */
  SUPABASE_MANAGEMENT_TOKEN?: string;
  /** Project ref override; otherwise derived from SUPABASE_URL. */
  SUPABASE_PROJECT_REF?: string;
  SMTP_HOST?: string;
  SMTP_PORT?: string;
  SMTP_USERNAME?: string;
  SMTP_PASSWORD?: string;
  SMTP_FROM?: string;
}
