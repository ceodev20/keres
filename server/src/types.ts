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
  LEMON_SQUEEZY_API_KEY?: string;
  LEMON_SQUEEZY_STORE_ID?: string;
  LEMON_SQUEEZY_VARIANT_ID?: string;
  /** "false" for live payments; anything else (incl. unset) = test mode. */
  LEMON_SQUEEZY_TEST_MODE?: string;
  LEMON_SQUEEZY_WEBHOOK_SECRET?: string;
}
