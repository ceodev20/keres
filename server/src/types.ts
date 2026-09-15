// Shared backend shapes. Mirrors api/AUTH_API.md §4 (camelCase) and the
// Rust AuthProvider contract (src-tauri/src/auth/provider.rs).
// Service data only — never workspace data.

export type Plan = "free" | "pro";

export interface BackendEntitlement {
  plan: Plan;
  planVersion: number;
  profileCap: number | null; // Free = 5, Pro = null (unlimited)
  syncEnabled: boolean;
  cliEnabled: boolean;
  cloudEnabled: boolean;
}

export interface BackendDevice {
  deviceId: string;
  name: string;
  platform: string;
  revoked: boolean;
  lastSeenMs: number;
  isThisDevice: boolean;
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
}

export interface ErrorBody {
  code: string;
  message: string;
}

export interface Env {
  SUPABASE_URL?: string;
  SUPABASE_ANON_KEY?: string;
  SUPABASE_SERVICE_ROLE_KEY?: string;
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
