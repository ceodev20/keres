# ADR-032: Keres Backend Platform (Stage 27)

**Status:** Accepted
**Date:** September 2026
**Stage:** 27
**Supersedes:** none
**Related:** `stages/STAGES.md` Stage 27 (v3.0), ADR-031 (auth/licensing),
`api/AUTH_API.md`, `server/openapi.yaml`,
`docs/cloud/SERVER_ARCHITECTURE.md`, `docs/server/SERVER_ARCHITECTURE.md`,
`opencode_input.txt` (development tokens, gitignored)

## Context

Stage 26 built the desktop half of authentication against a
`MockAuthProvider`, with `SupabaseAuthProvider` as a stub returning
`BACKEND_NOT_CONFIGURED` and the endpoint contract documented in
`api/AUTH_API.md` §3. Stage 27 must provide the minimal backend required by
authentication, licensing, and product control — without moving user
workspace data to Keres servers (STAGES.md v3.0 data-ownership rule) and
without merging backend code into the desktop build (explicit build request:
backend code must not compile with the main app code).

## Decisions

### D1 — Cloudflare Workers is the backend boundary; Supabase provides primitives

```
Keres Desktop --HTTPS--> Cloudflare Worker --service role--> Supabase
                              │                                  │
                     auth / entitlements /              Auth (JWTs) + Postgres
                     devices / webhooks /               (service-data tables)
                     health / version                   RLS: users read own rows
```

Neither becomes the user's workspace. The Worker verifies Supabase JWTs,
enforces rate limits, and serves versioned (`/v1`) structured errors.
Desktop never talks to Supabase directly.

### D2 — `server/` is a fully isolated project (never compiled with the app)

- Own `package.json`, `tsconfig.json`, `vitest.config.ts`, `wrangler.toml`.
  Not in root npm workspaces, not in any Cargo workspace.
- Root `tsc` (`include: ["src"]`), `eslint.config.js` ignores, Vite watch
  ignores, and `.prettierignore` all exclude `server/`. Tauri
  `frontendDist` (`../dist`) can never contain Worker code.
- The only cross-boundary artifact is the HTTPS contract
  (`server/openapi.yaml` mirrors `api/AUTH_API.md`): no shared source imports.
- Verified: root `typecheck` passes, root eslint reports `server` as fully
  ignored, `cargo test --lib` (1459 passed) untouched by backend presence.

### D3 — Service-data schema only, RLS + DB-level device cap

`server/supabase/migrations/0001_service_schema.sql` creates only
`keres_accounts`, `keres_devices`, `keres_entitlements`,
`keres_subscriptions`, `keres_security_audit` (identifiers only). RLS
policies let authenticated users read their own rows; all writes go through
the Worker with the service role. The 5-device cap (ADR-031 D4) is enforced
by a trigger (`DEVICE_LIMIT_REACHED`), not just application code.

### D4 — Desktop plugs in via the existing `AuthProvider` trait (no rework)

`SupabaseAuthProvider` is now a real `ureq` HTTPS client (no new crates):
sign-in/poll/entitlements/revoke/refresh against the Worker, camelCase
parsing with strict validation (https-only URLs, non-empty ids, known plans
only), transport errors mapped to the existing taxonomy without leaking
URLs or bodies. Additive trait default `note_sign_in` feeds the provider's
session-scoped token cache (Bearer + rotation via `POST /v1/auth/refresh`);
the mock ignores it, so hermetic tests are unchanged. `AuthManager::production`
uses the backend only when `KERES_BACKEND_URL` opts in — otherwise the mock.
Refresh tokens stay keyring-only; Debug impls redact all token material.

### D5 — Secrets never enter the repo

Supabase/Cloudflare tokens live in `opencode_input.txt` (gitignored) and
travel via env vars / `wrangler secret put` / `.dev.vars` (gitignored, see
`server/scripts/deploy.md`). `wrangler.toml` and migrations contain no secrets.

## Consequences

- `cargo test --lib` stays hermetic (new parser tests use inline JSON, no
  network); `server/` tests (`vitest`, 11 tests) are hermetic (in-memory
  link store, injected clock).
- Deferred (named owners, no creep): approval portal UI, MFA/passkeys,
  pairing codes, payment-provider wiring beyond the webhook shape
  (`/v1/webhooks/entitlements` validates + echoes, Supabase update lands with
  the payment stage), device-list server authority on desktop (desktop still
  reads its local registry), multi-region/scaling (Stage 31).
- Actual cloud deploy (`supabase db push`, `wrangler deploy`) is a runbook
  step (`server/scripts/deploy.md`), not part of automated tests, and must
  target staging first.
