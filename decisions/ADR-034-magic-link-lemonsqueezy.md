# ADR-034: Magic-Link Sign-In + Lemon Squeezy Billing

**Status:** Accepted (implementation complete; launch config pending owner)
**Date:** September 2026
**Supersedes:** none
**Related:** ADR-031/032/033, `api/AUTH_API.md`, `server/openapi.yaml`,
`docs/cloud/CLOUD_PAYMENT_GATEWAY_PLAN.md`

## Context

Stage 27 shipped sign-in *plumbing* with no identity proof: the Worker issued
pending links nobody could approve, so backend sign-in dead-ended on
"pending". Users need a password-free way to prove an email, and Pro needs a
payment path that flips entitlements without manual intervention — both kept
simple enough for non-technical users.

## Decisions

### D1 — Magic links via Supabase Auth, verified by the Worker

The desktop collects one email address and opens a Worker-hosted status page
(`/signin`). The Worker sends the OTP email through Supabase Auth
(`create_user: true`, redirect back to `/v1/auth/callback?link_id=`); the
user clicks the link on any device; the callback verifies `token_hash` with
Supabase, provisions the Keres service identity (`ensureAccount`: account
row + default Free entitlement, check-first so Pro rows and timestamps are
never clobbered), and stores the session in the single-use KV link. The
desktop poll then completes with real tokens. No passwords, no OAuth-client
bureaucracy; OAuth providers can be added later in Supabase without touching
the desktop (the app only sees pending → complete).

### D2 — Lemon Squeezy owns checkout, money, and subscription truth

One Pro subscription variant (ID in `LEMON_SQUEEZY_VARIANT_ID`; products
can't be created via API, so the owner creates it in the dashboard).
`POST /v1/billing/checkout` (signed-in only) creates a test/live checkout
with `account_id` as custom data and redirects to a portal success page.
Webhooks (`order/subscription_created|updated|cancelled`, `order_refunded`)
are HMAC-verified (`X-Signature`) and flip `keres_entitlements` +
`keres_subscriptions`; active/on_trial/past_due → Pro, everything else →
Free. Non-200 asks Lemon Squeezy to retry; unknown accounts fail safe
(webhooks never create identities). Prices live in Lemon Squeezy, never in
code. Launch flips: `LEMON_SQUEEZY_TEST_MODE=false` + live variant ID.

### D3 — Desktop stays thin

`auth_sign_in(email?)` (blank rejected before any network), `auth_checkout`
returns a URL the app opens; after paying, the existing Refresh pulls the
webhook-written entitlement. AccountCard: email field with disabled-until-
valid button, "Upgrade to Pro" only when Free + connected, post-purchase
Refresh hint. All new copy is plain-language; backend errors stay structured.

## Consequences

- Sign-in works end to end once the Supabase redirect allow-list includes
  the Worker URLs (owner/dashboard step, one PATCH).
- Launch blockers (owner): Pro variant ID, `TEST_MODE=false` + live variant,
  Supabase custom SMTP for production volumes (built-in mailer suffices now).
- Deferred: OAuth providers, customer-portal subscription management
  (Lemon Squeezy hosted URLs can be linked with zero code later).
