# AUTH_API.md

**Status:** Implemented (Stage 26 mock provider; Stage 27 backend + desktop client — ADR-032)
**Stability:** Stable; additive changes only
**Channel:** Tauri IPC (`invoke`)
**ADR:** ADR-031, ADR-032
**Backend contract:** `server/openapi.yaml` (isolated `server/` project, never compiled with the app)

---

## 1. Scope

The Keres account surface protects premium functionality while keeping the
core local-first experience intact (STAGES.md Stage 26). Browsing, profiles
(within the free cap), automation, agents, tasks, and scheduling never
require sign-in. Sign-in unlocks entitlements only.

Two modes share one manager:

- **Local mode (default):** no account, no network. Everything local works.
- **Connected mode:** email magic-link sign-in (no passwords): the app sends
  the address, the backend emails a one-time link, the user clicks it on any
  device, the portal confirms, the app polls to completion — then device
  registration and cached entitlements with a 30-day offline grace window
  (`stale` flag after 7 days).

Secret rules: the refresh token lives ONLY in the OS keyring
(`keres::account_refresh`) and travels over IPC never; the entitlement
cache on disk is tamper-evident (payload + seal from a keyring-held key).
Nothing returned by these commands contains key material. Error surfaces
use `AUTH_*` / `ENTITLEMENT_*` codes (category `SECURITY`), never raw
provider detail. Logout revokes the Keres session and clears keyring
entries; profile website sessions are never touched.

Gating (from `opencode_input.txt`): Free = 5 profiles + unlimited core
automation; Pro = unlimited profiles + sync/CLI/cloud flags (sync/CLI/cloud
themselves arrive in Stages 28/29/31 — entitlement and availability are
separate concerns).

---

## 2. Commands

All requests/responses use camelCase; errors serialize as `KeresErrorDto`.

| Command | Args | Returns | Notes |
| ------- | ---- | ------- | ----- |
| `auth_status` | — | `AuthStatus` | Always succeeds locally; signed-out reads as Free with cap 5 |
| `auth_sign_in` | `email?` | `SignInLink` | Magic link emailed; frontend opens the portal URL, then polls |
| `auth_poll` | `linkId` | `boolean` | `true` once active; `false` = still waiting; rejects on expiry |
| `auth_sign_out` | — | `void` | Best-effort server revoke, then local keyring + session cleared; drops to Free |
| `auth_devices` | — | `AuthDevice[]` | Registry with `isThisDevice`; no secrets |
| `auth_device_revoke` | `deviceId` | `void` | Revoking this device also signs out locally; max 5 active devices |
| `auth_entitlements` | — | `EntitlementInfo` | Explicit revalidation; offline keeps the cache honestly (stale flag) |
| `auth_require_feature` | `feature` | `true` | `profiles.unlimited` \| `sync` \| `cli` \| `cloud`; denial is structured `ENTITLEMENT_REQUIRED` |
| `auth_backend` | — | `BackendInfo` | Always succeeds locally: `{mode, url, defaultUrl, envOverride}` for Settings |
| `auth_set_backend` | `url: string \| null` | `BackendInfo` | Switches the account server at runtime (null/blank = local-only); https-only, persisted, audited as `auth.backend_change` |
| `auth_checkout` | — | `{url}` | Pro checkout URL for the signed-in account (Lemon Squeezy); webhook flips the entitlement, Refresh picks it up |

Identity bootstrap cannot depend on enterprise authorization (sign-in is
what *establishes* identity), so these commands call the `AuthManager`
directly and record IDs-only audit events (`auth.sign_in[_started]`,
`auth.sign_out`, `auth.device_revoke`) best-effort instead of
`enterprise.guarded`. The profile-creation cap is enforced inside
`profile_create` before authorization so over-cap Free users get the plan
upgrade message, not a permission denial.

---

## 3. Stage 27 implementation

The `AuthProvider` trait (`src-tauri/src/auth/provider.rs`) is implemented by
the real `SupabaseAuthProvider` (HTTPS via `ureq`, no new crates), talking to
the isolated backend in `server/` (Cloudflare Worker + Supabase Auth):

- `begin_sign_in` → `POST /v1/auth/sign-in` (`deviceId` + `email`; magic link emailed, portal URL returned)
- `poll_link` → `GET /v1/auth/poll?link_id=` (pending → session + JWTs from the verified callback)
- `fetch_entitlements` → `GET /v1/entitlements` (plan, caps, flags)
- token rotation → `POST /v1/auth/refresh` (session-scoped cache, keyring untouched)
- `revoke` → `POST /v1/auth/revoke` (session + device)
- `checkout_url` → `POST /v1/billing/checkout` (Lemon Squeezy hosted URL; webhook flips the plan)

Opt-in: `AuthManager::production` uses the backend only when
`KERES_BACKEND_URL` is set; otherwise the mock. Unconfigured builds still
return `BACKEND_NOT_CONFIGURED` and keep the cached entitlement honestly.

## 4. Account-server setting (ADR-033)

The server is a user setting, not an env-var ritual: `AppConfig.account`
(`backendUrl`, default = production) feeds `AuthManager::production`, and
`auth_set_backend` switches the `SwitchableAuthProvider` live (pending links
dropped, account/keyring/cache kept). `KERES_BACKEND_URL` still overrides
both when valid. UI: Settings → Keres account → Advanced.

The backend stores only service data (identity, devices, entitlements,
subscriptions) — never workspace data (profiles, tasks, memory, cookies,
credentials, files). Webhook-confirmed entitlements follow
`docs/cloud/CLOUD_PAYMENT_GATEWAY_PLAN.md`. See ADR-032 and
`server/scripts/deploy.md` for the deploy runbook.

---

## 4. Shapes

```ts
interface AuthStatus {
  signedIn: boolean;
  displayLabel?: string | null;
  plan: "free" | "pro";
  stale: boolean;            // past revalidation age, inside 30-day grace
  deviceCount: number;
  profileCap?: number | null; // Free = 5, Pro = null (unlimited)
  syncAvailable: boolean;
  cliAvailable: boolean;
}
```
