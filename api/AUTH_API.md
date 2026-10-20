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

| Command                | Args                  | Returns               | Notes                                                                                                                                                                                                                                                |
| ---------------------- | --------------------- | --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `auth_status`          | —                     | `AuthStatus`          | Always succeeds locally; signed-out reads as Free with cap 3                                                                                                                                                                                         |
| `auth_sign_in`         | `email?`              | `SignInLink`          | Magic link emailed; frontend opens the portal URL, then polls                                                                                                                                                                                        |
| `auth_poll`            | `linkId`              | `boolean`             | `true` once active; `false` = still waiting; rejects on expiry                                                                                                                                                                                       |
| `auth_sign_out`        | —                     | `void`                | Best-effort server revoke, then local keyring + session cleared; drops to Free                                                                                                                                                                       |
| `auth_devices`         | —                     | `AuthDevice[]`        | Registry with `isThisDevice` + per-device `clientsSeen` (`desktop`/`cli`); no secrets                                                                                                                                                                |
| `auth_device_revoke`   | `deviceId`            | `void`                | Revoking this device also signs out locally; Free covers 2 devices, Pro unlimited                                                                                                                                                                    |
| `auth_entitlements`    | —                     | `EntitlementInfo`     | Explicit revalidation; offline keeps the cache honestly (stale flag)                                                                                                                                                                                 |
| `auth_require_feature` | `feature`             | `true`                | `profiles.unlimited` \| `sync` \| `cli` \| `cloud`; denial is structured `ENTITLEMENT_REQUIRED`                                                                                                                                                      |
| `auth_backend`         | —                     | `BackendInfo`         | Always succeeds locally: `{mode, url, defaultUrl, envOverride}` for Settings                                                                                                                                                                         |
| `auth_set_backend`     | `url: string \| null` | `BackendInfo`         | Switches the account server at runtime (null/blank = local-only); https-only, persisted, audited as `auth.backend_change`                                                                                                                            |
| `auth_checkout`        | —                     | `{url}`               | Pro checkout URL for the signed-in account (Lemon Squeezy); the buying device + install travel as custom data so the webhook activates exactly it, Refresh picks it up                                                                               |
| `auth_claim_purchase`  | —                     | `{activated, code}`   | Heals the purchase dead end: activates this pending device when the account is Pro and zero active devices exist. Codes: `ACTIVATED` / `ALREADY_ACTIVE` / `NOT_PRO` (show upgrade) / `NEEDS_APPROVAL` (ask an active device). Refresh runs it first. |
| `notif_refresh`        | —                     | `BroadcastFeedItem[]` | Polls `GET /v1/notifications?audience=` (anonymous/free/pro from sign-in + plan; local-only → empty) and merges local seen/dismissed; failures keep the last feed silently                                                                           |
| `notif_mark_seen`      | `id`                  | `void`                | Local read marker                                                                                                                                                                                                                                    |
| `notif_mark_all_seen`  | `ids`                 | `void`                | Local read markers for the whole feed                                                                                                                                                                                                                |
| `notif_dismiss`        | `id`                  | `void`                | Closes a high-priority modal (implies seen); shown once per broadcast                                                                                                                                                                                |

Identity bootstrap cannot depend on enterprise authorization (sign-in is
what _establishes_ identity), so these commands call the `AuthManager`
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

- `begin_sign_in` → `POST /v1/auth/sign-in` (`deviceId` + `email` + device descriptors; magic link emailed, portal URL returned)
- `poll_link` → `GET /v1/auth/poll?link_id=` (pending → session + JWTs from the verified callback, plus `deviceStatus`/`approvalRequired`; pending devices get a Free-shaped lease)
- `fetch_entitlements` → `GET /v1/entitlements` (`account_id` + `device_id`; plan, caps, flags — device-bound, 403/401 for pending/revoked)
- token rotation → `POST /v1/auth/refresh` (`refreshToken` + `accountId` + `deviceId`; session-scoped cache, keyring untouched — bound to the machine)
- `revoke` → `POST /v1/auth/revoke` (session + device)
- `fetch_devices` → `GET /v1/devices` (`account_id` + `this_device_id`; rows with standing + `alerts`)
- `approve_device` → `POST /v1/devices/approve` (`accountId`, `callerDeviceId`, `targetDeviceId`, `approved`; caller must be active — verified live)
- `checkout_url` → `POST /v1/billing/checkout` (Lemon Squeezy hosted URL; webhook flips the plan)

Device trust (ADR-040): first device per account auto-activates on email
proof; later devices pend until an active device approves them. Caller
identity is verified per request (`sub == accountId`); heartbeats record
country only (never IP); alerts (`geo-spread`, `approval-burst`) advise,
never auto-ban.

Operator console (ADR-041): `GET /admin` serves the console page;
`GET /v1/admin/accounts`, `GET /v1/admin/accounts/:id`,
`POST /v1/admin/accounts/:id/suspend|unsuspend` (reason mandatory) and
operator device revoke (`DELETE /v1/devices` + `X-Admin-Key` + `account_id`)
all require the `ADMIN_API_KEY` operator key. Broadcasts (Stage 31):
`POST /v1/admin/notifications` (title, body, priority, audience checkbox
set, link, visibility days) reaches every app behind the bell icon —
high priority also pops a must-close modal; `DELETE
/v1/admin/notifications/:id` retracts; the public feed
`GET /v1/notifications?audience=` filters to the caller's slice.
Suspended accounts get
`ACCOUNT_SUSPENDED` at every value gate; the desktop downgrades to Free
and flags `suspended` in `auth_status`.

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
  stale: boolean; // past revalidation age, inside 30-day grace
  deviceCount: number;
  profileCap?: number | null; // Free = 3, Pro = null (unlimited)
  syncAvailable: boolean;
  cliAvailable: boolean;
}
```
