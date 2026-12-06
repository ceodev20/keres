# ADR-082 — Workspace Client Access Keys and Client Seats

**Status:** Accepted — implemented (Stage 32G)
**Date:** November 2026
**Related:** ADR-061, ADR-079, ADR-084

## Context

Agency → client handoff previously relied on emailed sign-in links and
account-scoped device passkeys. Clients who do not have a Keres account need a
simple, durable way to reach exactly one workspace, while agencies need
revocation, audit, and no opportunity for cross-client access.

Folder names, hashing, or encryption alone cannot protect a shared filesystem
from an LLM or browser agent. The access boundary must be an authorization
identity, not a path convention.

## Decision

1. **A client access key is a one-time workspace invite.**
   - One key maps to exactly one `(org_id, workspace_id)` and one role
     (`viewer` or `operator`).
   - Default expiry is 14 days (clamped 1–30); the code is shown once.
   - Storage is only a PBKDF2 salt + verifier; the plaintext code is never
     persisted or logged.
2. **First use consumes the invite atomically and creates a client seat.**
   - The seat is bound to the first device and starts in `setup` state.
   - The key cannot be reused, even from the same device.
3. **A client passkey is mandatory before any workspace data is shown.**
   - Setup returns only a short-lived setup token (15 minutes).
   - The client sets an 8–128 character passkey; only then is a session issued.
4. **Sessions are opaque, HttpOnly, workspace-scoped cookies.**
   - `keres_client_sessions` stores only a session hash.
   - Every client route resolves workspace from the seat/session, never from a
     client-supplied workspace id.
5. **Client seats are not Keres accounts.** No email or account is required.
   Agency staff and client seats are separate identity classes.
6. **Revocation is transitive:** revoking a key or seat revokes derived
   sessions. Lost devices require an agency reissue.
7. **No replies.** Agency messages are one-way with an optional acknowledge.
8. **No raw secrets in responses** after creation. List endpoints return
   metadata only.

## Consequences

- Clients can onboard with a code and a passkey instead of account creation.
- Leaked or forwarded codes are single-use and device-bound.
- The agency remains the authority for workspace access.
- The same primitives (PBKDF2, opaque sessions, lockout) are reused from
  `server/src/pwa/auth.ts`.

## Not in this decision

- Two-way chat.
- Cross-workspace client access.
- WebAuthn passkeys; the term "passkey" here is the client's own passphrase,
  as in the existing Keres Remote implementation.
