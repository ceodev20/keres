// Shared backend shapes. Mirrors api/AUTH_API.md §4 (camelCase) and the
// Rust AuthProvider contract (src-tauri/src/auth/provider.rs).
// Service data only — never workspace data.

export type Plan = "free" | "pro";

export interface BackendEntitlement {
  plan: Plan;
  planVersion: number;
  profileCap: number | null; // Free = 3, Pro = null (unlimited)
  syncEnabled: boolean;
  cliEnabled: boolean;
  cloudEnabled: boolean;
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
  /** Workers KV binding for pending sign-in links (global across isolates). */
  LINKS?: KVNamespace;
  KERES_API_VERSION?: string;
  /** Canonical public origin used in emailed links and cloud view URLs. */
  PUBLIC_ORIGIN?: string;
  LEMON_SQUEEZY_API_KEY?: string;
  LEMON_SQUEEZY_STORE_ID?: string;
  LEMON_SQUEEZY_VARIANT_ID?: string;
  LEMON_SQUEEZY_BASE_VARIANT_ID?: string;
  LEMON_SQUEEZY_COMPUTE_VARIANT_ID?: string;
  LEMON_SQUEEZY_STORAGE_VARIANT_ID?: string;
  LEMON_SQUEEZY_COMPUTE_ONCE_VARIANT_ID?: string;
  LEMON_SQUEEZY_STORAGE_ONCE_VARIANT_ID?: string;
  /** "false" for live payments; anything else (incl. unset) = test mode. */
  LEMON_SQUEEZY_TEST_MODE?: string;
  LEMON_SQUEEZY_WEBHOOK_SECRET?: string;
  /** R2 bucket for encrypted profile bundles (ADR-060/061). */
  CLOUD_BUNDLES?: R2Bucket;
  /** Managed cloud provider secrets (server-side only). */
  FLY_API_TOKEN?: string;
  /** Platform Composio project key (ADR-072). Server-only secret. */
  COMPOSIO_API_KEY?: string;
  FLY_APP_NAME?: string;
  KERES_CLOUD_IMAGE?: string;
  KERES_CLOUD_CONTROL_URL?: string;
  CLOUD_ESCROW_KEY?: string;
  KERES_CLOUD_VOLUME_GB?: string;
  CLOUD_MONTHLY_MINUTES?: string;
  CLOUD_MAX_JOB_MINUTES?: string;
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
}
