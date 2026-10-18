# ADR-033: In-App Account Server Setting (Stage 27 follow-up)

**Status:** Accepted
**Date:** September 2026
**Supersedes:** none
**Related:** ADR-031 (auth/licensing), ADR-032 (backend platform),
`api/AUTH_API.md`, `server/openapi.yaml`

## Context

Stage 27 made the desktop talk to the Keres backend, but only through the
`KERES_BACKEND_URL` environment variable — a developer mechanism most users
will never set. The account server must be a user-facing setting with the
production server as the default, changeable in the app at any time (for
example when the URL changes), without reinstalling or rebuilding.

## Decisions

### D1 — The account server is a Settings value, defaulting to production

`AppConfig.account.backend_url` (blank = local-only) defaults to
`https://api.keresruntime.com` (custom domain on the production worker;
moved off workers.dev Oct 2026). Old configs gain the
default through `#[serde(default)]` + migration. Nothing phones home until
the user signs in, so a connected default does not weaken local-first.

### D2 — `KERES_BACKEND_URL` remains as a documented override

A valid env value wins over Settings (testing, enterprise, support). An
invalid one is ignored with a log line, never trusted. Settings reports
`envOverride: true` and hides the editing controls while it is in force.

### D3 — Runtime switching via a delegating provider

`SwitchableAuthProvider` wraps the active `AuthProvider` so
`auth_set_backend` takes effect immediately: swapping drops pending
sign-in links (they belong to the previous server) but keeps the account,
keyring entries, and entitlement cache — Pro status is re-checked against
the new server on the next explicit Refresh. New IPC: `auth_backend`
(reads state, always local) and `auth_set_backend` (validates https-only,
persists to AppConfig, swaps, audits `auth.backend_change`).

### D4 — Progressive disclosure in the UI

The picker lives in Settings → Keres account → Advanced (one toggle):
current server with a Default badge, an address field prefilled with the
default, Save / Reset to default / Use local only. Server errors surface as
structured messages; the URL itself is safe to display (no key material).

## Consequences

- Same binary serves local-only and connected users; support can redirect a
  user between servers without a new build.
- `AuthManager::production` now takes the configured URL; the old
  env-only constructor is gone and `AuthManager::new` was removed (all
  call sites use `with_clock`/`production`).
- Deferred: per-server remembered accounts, portal-driven approval UI —
  each keeps its named owner stage.
