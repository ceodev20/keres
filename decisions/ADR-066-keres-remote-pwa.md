# ADR-066 — Keres Remote PWA: Device Passkeys and Run-Scoped Alerts

**Status:** Accepted
**Date:** November 2026

## Context

Keres needed a mobile control surface for cloud browsers, schedules, alerts, and
Cloud Files. Sending Supabase tokens to a browser would violate the token
boundary, and a flat alert inbox mixes old schedule failures with the current
run.

## Decision

- Keres Remote is served at `app.keresruntime.com`, with `/api/*` proxied to
  the backend so the session stays on one origin.
- The PWA has **no email magic-link flow**. The signed-in Desktop generates a
  device passkey (`kp_pk_...`) in `Settings → Cloud account → Remote access`.
  The readable passkey is stored in the Desktop OS keyring so the UI can hide
  and reveal it later. The server stores only a PBKDF2-SHA256 verifier.
- One passkey binds to one PWA device on first use. A passkey already bound to
  a different device is rejected; the user generates a new passkey on Desktop.
- Unlock returns an opaque, hashed PWA session in an HttpOnly `__Host-` cookie.
  No Supabase token reaches the browser or the PWA database.
- PWA devices are separate from the desktop/CLI device registry and do not
  consume the Free device cap.
- Revoking a PWA device revokes its passkey and every session on it. Desktop can
  generate, reveal/hide, and revoke passkeys.
- PBKDF2 uses 50k iterations because device passkeys are 192-bit random values
  and Workers must stay inside CPU limits.
- Operational alerts are **run-scoped**. A schedule carries `scheduleId`,
  `runId`, and `alertPolicy`. When the next occurrence starts, previous-run
  alerts become `superseded`, leave Needs attention, and remain in Past runs.
  Successful runs resolve prior operational alerts. Security alerts are
  account-scoped and never auto-archive.
- Alert defaults: Keres Remote on for failure, missed, login/unlock, and
  recovery; successful/started runs off. Existing schedules are opt-in.
- Cloud Files in the PWA is a full manager with previews, uploads, folders,
  multi-select, bulk actions, downloads, and bounded ZIP creation.

## Consequences

- Remote access remains local-first and optional.
- Alerts cannot silently disappear; they are archived with a reason.
- A lost passkey is replaced by generating a new one on Desktop; revoking a
  device is immediate.
- Email proof remains the Desktop account trust root; the PWA never handles it.
