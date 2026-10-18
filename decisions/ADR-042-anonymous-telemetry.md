# ADR-042: Anonymous Install Telemetry

**Status:** Accepted
**Date:** October 2026
**Product approval:** Owner directive — measuring the free base is an explicit product requirement (satisfies the AGENTS.md §21 approval gate for telemetry).
**Related:** ADR-040 (device trust), ADR-041 (operator console), `docs/PRIVACY.md` §3a, `server/src/telemetry.ts`

## Context

The account system cannot see Free users: local-first means no sign-in, no
signal. The operator console was blind to the entire local-only base —
install counts, upgrade adoption, active days, and therefore the funnel
itself. Building blind is the failure mode this record exists to prevent.

## Decisions

### D1 — Random install id, descriptors + day-counters, nothing else

Each install generates `install_<32 hex>` once and reports, at most daily:
app version, OS/arch, interface, day-level presence, 2-letter country
(server-derived; IPs never stored). No identity, no content, no behavior
inside the app. Signing in "claims" the row (first claim wins) so the
anonymous → account journey stays visible on both rows.

### D2 — Always on, always disclosed, no off switch (amended twice)

Reporting is always on (owner decision): a suspended free install must hear
about it promptly, and an off switch would blind the console to exactly
the machines it needs to see. The exact payload is stated in Settings next
to the disclosure and in PRIVACY.md. Local-only mode (no server set) sends
nothing. Cadence is a foreground loop — one report on startup, then roughly
every 10 minutes while the app runs (CLI: one report per invocation, gated
the same way) — so operator action lands within minutes, restart or not.
Still anonymous counters only: never precise times beyond the 10-minute
bucket, never per-action.

### D3 — Heartbeat never denies; enforcement is local and separate

`POST /v1/telemetry/heartbeat` always returns 200 with the install's
standing. A suspended install's desktop saves the flag and its suspended
mode (ADR-041 D2c) does the rest — the same code path as suspended
accounts, including the operator's message. Telemetry clears only
install-origin flags, never account ones.

### D4 — Console treats installs as first-class rows

`/v1/admin/installs` (lookup, inspect, suspend/unsuspend with reason +
message) mirrors the accounts surface; the console gets an
Accounts/Installs tab. Install audit rows reuse the security-audit table
(`admin.install_suspend`, install id in the device column).

## Consequences

- Migration `0007_anonymous_installs` (`keres_installs` + `devices.install_id` claim link).
- Desktop: `install.json` (id, opt-out, last beat day), background daily
  heartbeat on desktop / synchronous gated heartbeat on CLI, IPC
  `auth_telemetry`/`auth_telemetry_set`, Settings toggle.
- Explicitly deferred: trial-start visibility (local-only funnel blind
  spot), checkout abandonment, per-feature usage counters — each needs its
  own privacy review, none rides this channel implicitly.
