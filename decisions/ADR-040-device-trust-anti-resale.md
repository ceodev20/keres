# ADR-040: Device-Bound Leases + Owner Approval (Anti-Resale)

**Status:** Accepted (amended — see D7/D8 below)
**Date:** October 2026
**Stage:** Hardening (auth/licensing track)
**Related:** ADR-031 (auth/licensing), ADR-032 (backend platform),
ADR-038 D5 (device caps), `docs/server/AUTHENTICATION_ARCHITECTURE.md` §§12–15,
`api/AUTH_API.md`, `server/openapi.yaml`

## Context

Pro is valuable and magic-link sign-in is forwardable: whoever opens the
email link signs the requesting machine in. Without device trust, one Pro
account becomes an unlimited resale good — the buyer forwards one link per
machine and every copy gets full Pro. A client-side kill-switch cannot fix
this (the reseller controls the client); the backend must stop issuing
*value* to strangers' machines.

## Decisions

### D1 — The backend denies value, never the app; the client never bricks

Every Pro-value endpoint (poll entitlement, refresh, entitlements) checks
the calling device's standing. Non-active devices get structured denials
(`DEVICE_APPROVAL_REQUIRED`, `DEVICE_REVOKED`) and Free-shaped leases —
never Pro data. Local browsing, Free features, profiles, and data export
always keep working. There is no "refuse to launch" path anywhere.

### D2 — First device is the owner; later devices wait for approval

The first device ever registered on an account is trusted by email proof
and becomes active immediately. Every later device registers as **pending**
and stays there until an **active** device on the same account approves it
(`POST /v1/devices/approve`). A pending device cannot approve itself (or
anything), and one account can never approve another's devices. Deny cuts
the device to revoked. Re-registration never escalates standing.

### D3 — Refresh tokens are bound to their machine

Rotation (`POST /v1/auth/refresh`) requires `accountId + deviceId`, checks
standing first, and verifies the rotated Supabase session belongs to the
claimed account. A refresh token lifted onto another machine is denied at
the gate even though the token itself is valid. Unknown machines are
registered as pending on first contact so the owner *sees the attempt*.

### D4 — Caller identity is verified live, per request

Device/entitlement/approval endpoints verify the Bearer token with Supabase
(`/auth/v1/user`) and require `sub == accountId`. Previously any valid
token could read or manage any account's devices. These calls are
infrequent (sign-in, hourly rotation, manual device management), so the
extra round-trip is cheap. The account on mutating calls comes from the
verified token, never from a client parameter.

### D5 — Heartbeats carry country, never IP; alerts advise, never auto-ban

Each value-gate touch updates `last_seen_ms` + 2-letter country (from the
`cf-ipcountry` header — no IP is read or stored). The device list computes
advisory signals: `geo-spread` (active devices across 3+ countries in 7
days), `approval-burst` (3+ machines awaiting approval). The desktop shows
them and suggests a review. The backend never auto-bans: a family on
holiday looks like sharing to naive heuristics, and one false ban costs
more than ten freeloaders.

### D6 — Existing devices and offline use are never broken by this

Only *new* registrations pend; every device that already holds a lease
keeps working through its grace window. Offline machines evaluate their
cached lease exactly as before. Approval/deny/revoke are explicit
online actions with structured errors — approval must never be recorded
locally without the server agreeing.

## Consequences

- New tables/columns: migration `0003_device_trust_states` (`status`,
  `approved_by_device`, `client`, `last_country`); IDs-only audit rows for
  approve/deny/revoke/pending events.
- Desktop records server-reported standing (`pending` flag,
  `approval_required` status) and merges the remote registry on explicit
  refresh; revoke propagates best-effort.
- New IPC: `auth_devices_refresh`, `auth_device_approve`; new CLI:
  `keres auth device-approve ID [--deny]`; Settings shows pending rows
  with Approve/Deny plus a waiting-for-approval banner.
- Explicitly deferred: email/push notifications for pending devices (owner
  sees them on next Settings open), hardware attestation (privacy-hostile,
  spoofable), auto-bans (false positives ban paying users).

## Amendment D7 — Paid restore (a buyer never waits for approval)

### Context

D2 has a dead end: a buyer who pays for Pro on a pending device stays
pending — the account is Pro, but no active device exists to approve this
one, so Refresh re-shows "waiting for owner approval" forever. The
payment is a stronger trust event than any approval, and it names the
machine (checkout custom data). The fix binds them.

### Decisions

**D7.1 — The checkout names the buying machine.** `POST
/v1/billing/checkout` accepts the calling `deviceId`/`installId`; the
server stores them as Lemon Squeezy custom data alongside `account_id`.

**D7.2 — The payment webhook activates the buyer.** On every Pro-granting
event, after the entitlement write, the server flips a *pending*
purchasing device to active (`device.auto_approved_purchase` audit) and
claims its install to the account (so install-ban restore links too).
This is not self-approval: the trust event is the processor's verified
webhook, not the device's word. Revoked devices stay revoked (an explicit
owner action always wins); already-active is an idempotent no-op for
webhook retries; unknown devices are ignored.

**D7.3 — Dead-end claim heals the rest.** `POST
/v1/billing/claim-purchase` (session-authenticated: the caller proves
account ownership with a live session, the same strength as the
first-device email proof) activates a pending device **only** when the
account is Pro **and** zero active devices exist — the exact unapprovable
state. Every other state gets an explicit code the app turns into the
right next step: `UPGRADE_REQUIRED` (not Pro yet → show the upgrade
funnel, never a dead notice), `NEEDS_APPROVAL` (an active device exists →
ask there; the resale model is untouched), `already-active` (no-op).
The desktop runs the claim at the top of every Refresh, so a completed
payment heals by itself within one refresh cycle — including the
post-checkout watcher that already polls.

### Consequences

- Historical note (superseded by D8 below): the notice survived only for
  additional devices while an active one existed.
- New IPC `auth_claim_purchase`; new audit event
  `device.auto_approved_purchase`; openapi documents the claim endpoint.

## Amendment D8 — Owner approval retired (email proof is the trust root)

### Context

D2's approval queue became pure friction: every legitimate second device
(owner's laptop, a reinstall with a new id) landed on "waiting for owner
approval" with no approver in reach, and buyers hit it right after paying.
The queue's anti-resale value never materialized proportionally — magic
links already gate on inbox access, device caps (Free 2 / Pro unlimited)
bound scale, and revocation answers abuse after the fact.

### Decisions

**D8.1 — Every email-proofed device is active.** Registration activates
first or tenth (`device.auto_approved` audit). The gate admits any
non-revoked device; unknown first-contact machines register active and are
visible in Devices. Legacy `pending` rows heal to active on first contact.

**D8.2 — Kept:** revocation (explicit owner action, always wins, cuts
refresh), device caps, suspension, per-request caller verification
(`sub == accountId`), heartbeat/country signals, geo-spread alerts,
`approve`/`deny` endpoints (deny still revokes; approve is a no-op),
`DEVICE_REVOKED` denials, the IDs-only audit trail. Removed: the pending
state in practice, the approval-notice UI, approve/deny buttons, the
approval-burst alert, the client approval banner.

**D8.3 — D7 (paid restore) stands unchanged:** purchase-bound activation
and the dead-end claim keep working (idempotent no-ops when nothing
pends), and the install-claim still links machines for ban restore.

### Consequences

- No user can ever see "waiting for owner approval" again; the Settings
  Devices list is revoke-only management.
- Sharing is bounded by caps (2 Free) and answered by revocation, not
  prevented up front — the documented trade-off, chosen explicitly over
  friction on every legitimate device.
