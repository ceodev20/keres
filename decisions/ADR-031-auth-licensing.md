# ADR-031: Keres Authentication & Licensing (Stage 26)

**Status:** Accepted
**Date:** September 2026
**Stage:** 26
**Supersedes:** none
**Related:** `stages/STAGES.md` Stage 26/27, `docs/server/AUTHENTICATION_ARCHITECTURE.md`,
`docs/cloud/CLOUD_PAYMENT_GATEWAY_PLAN.md` (legacy Stage-19 payment notes),
ADR-022 (permissions/HITL), ADR-024 (task system), ADR-030 (Composio boundary),
`opencode_input.txt` (monetization boundary)

## Context

Stages 19–25 built the agent platform, durable tasks, scheduling, and the
Composio external-service boundary. Everything runs local-first with no
account: the only provisioned identity is Stage 18's `Actor::LocalUser`, and
`enterprise/model.rs` + `enterprise/authz.rs` carry explicit forward
contracts saying real identities plug in later without changing call sites.

Stage 26 must protect premium functionality (the monetization boundary in
`opencode_input.txt`: capped free profiles, unlimited core automation, paid
sync + CLI/API) while keeping the core local-first experience intact. The
real backend (Cloudflare Workers + Supabase Auth + PostgreSQL) is Stage 27
and must not be built here — Stage 26 has to work fully offline and hand
Stage 27 a plug-in contract, not rework.

## Decisions

### D1 — Local-first with optional account; core never requires sign-in

Local browser + profiles (within the free cap) + automation + agents + tasks

- scheduler work with no account and no network. Sign-in unlocks premium
  entitlements only. Airplane-mode operation is an acceptance criterion, not a
  fallback. (`AUTHENTICATION_ARCHITECTURE.md` §§6,35: Local vs Connected Mode.)

### D2 — Generic `AuthProvider` trait; mock now, Supabase in Stage 27

`src-tauri/src/auth/provider.rs` defines the trait
(`sign_in_link / poll_session / refresh / revoke / fetch_entitlements`).
Stage 26 ships `MockAuthProvider` (deterministic, hermetic tests, no network)
plus a `SupabaseAuthProvider` stub that returns `BACKEND_NOT_CONFIGURED`
until Stage 27 wires real endpoints. No Supabase/JWT crates, no
`wrangler.toml`, no migrations in this stage. Sign-in follows the Stage 25
precedent: system-browser link + poll, no local OAuth callback server.

### D3 — Keyring-only secrets; sealed entitlement cache with 30-day grace

Refresh tokens live only in the OS keyring (`keres::account_refresh`,
same `CredentialStore` as proxy/provider keys) — never in files, logs, IPC,
or audit. The entitlement cache on disk is tamper-evident (payload + seal
derived from a keyring-held key), valid 30 days offline, flagged `stale`
after 7 days without revalidation. Free features fail open offline; premium
features evaluate against the cached value (fail-closed to the cache, never
to a blind allow). Logout revokes the Keres session and clears keyring
entries; profile website sessions are never touched
(`AUTHENTICATION_ARCHITECTURE.md` §§22,32).

### D4 — Small gate matrix from `opencode_input.txt`; plans Free/Pro only

`FREE_PROFILE_CAP = 5`, `MAX_DEVICES = 5`, `plan_version: 1`. No `Team`
billing tier yet (Stage 18 org primitives already cover local team shapes;
a billing Team tier before Stage 27 webhooks would be speculative).
`requires_entitlement(feature)` is the single gate seam:
`profiles.unlimited` enforced at `profile_create`; `sync` / `cli` / `cloud`
return honest `ENTITLEMENT_REQUIRED` (Free) or pass-through (Pro) with
"arriving in a later stage" availability copy — never fake success
(AGENTS.md §48). No RBAC matrix change (ADR-024 D7 / ADR-030 D5 pattern);
signed-in users map to `Actor::User(account_id)`, signed-out stay
`Actor::LocalUser`.

### D5 — Enterprise-guarded surface, IDs-only audit

All `auth_*` mutations go through `enterprise.guarded` with existing
permissions (reads Member-compatible); auth audit events
(`auth.sign_in/out`, `auth.device_revoke`, `auth.entitlement_check`) carry
identifiers only. Reuses `SENSITIVE_KEYS` redaction and structured
`AUTH_*` / `ENTITLEMENT_*` error codes.

### D6 — Stage 27 handoff is the endpoint contract

`api/AUTH_API.md` documents the exact `AuthProvider` shapes Stage 27 must
implement (`/v1/auth/*`, `/v1/entitlements`, `/v1/devices/*`, JWT claims,
webhook-confirmed entitlements per `CLOUD_PAYMENT_GATEWAY_PLAN.md`). The
backend stores only service data (identity, devices, entitlements,
subscriptions) — never workspace data (STAGES.md v3.0 data-ownership rule).

## Consequences

- `cargo test` stays hermetic (mock provider, in-memory keyring, injected
  clock); no live auth calls in tests.
- New dependency surface is zero crates (`sha2` reuse for seals, `ureq`
  reserved for Stage 27 HTTPS).
- Explicitly deferred: MFA/passkeys, pairing codes, real JWT verification,
  payment webhooks, sync/CLI/cloud implementations — each has a named owner
  stage and must not creep into this one.
