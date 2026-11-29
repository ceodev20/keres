# ADR-072: Platform-Hosted Integrations (Managed Composio)

**Status:** Accepted
**Date:** November 2026
**Related:** ADR-025/ADR-039 (integrations + trial), ADR-070 (Developer Mode), ADR-071 (cloud copies)
**Amends:** ADR-039 (integrations meter is now server-authoritative in managed mode)

## Context

Every user had to create a Composio account, generate a project API key, and
paste it before connecting Gmail or Slack. Non-technical users churn at that
step. Embedding one shared key in the desktop app is not an option: it is
extractable and, under a single Composio `user_id`, every user would be able to
list and use every other user's connections.

## Decisions

### D1 — The platform key lives only on the backend

`COMPOSIO_API_KEY` is a Cloudflare Worker secret. It is never sent to the
desktop, the CLI, the PWA, the cloud runner, or any log/response.

### D2 — Per-account namespace, enforced server-side

The proxy maps the verified Keres account to `keres-<accountId>` and **rewrites
or rejects** every client-supplied `user_id` / `user_ids`. Connected-account
reads are always filtered to that namespace; account-scoped writes
(DELETE/PATCH/revoke) verify ownership first. A user cannot see or touch
another user's connections.

### D3 — Strict operation allowlist

Only the operations Keres needs are forwarded: toolkit/tool discovery, auth
configs, connect links, account create/list/enable/delete/revoke, execute, and
attachment upload requests. Everything else is a 403. Paths are validated
(no traversal, method must match).

### D4 — Managed is the default; BYO is a Developer Mode control

- Managed: no key on device; all calls go through
  `POST /v1/integrations/call`.
- BYO: a user's own Composio project key, stored in the OS keyring, used
  directly as before. The key UI and mode switch live only in
  Settings → Advanced → Developer tools.
- `integrations.mode` is `auto | managed | byo`; `auto` means managed (a
  legacy saved key is NOT used automatically � BYO is explicit). This keeps
  every user on the zero-friction path after the platform key is configured.
- Services already configured on the platform project are discovered from
  `GET /auth_configs` and rendered as one-click "Ready to connect" cards; no
  search or keys.

### D5 — Free is metered server-side; Pro is unlimited

Executions increment `keres_integration_usage` per account and UTC month
(Free 10; Pro unlimited). Reads are free. Exhaustion returns
`INTEGRATION_QUOTA_EXHAUSTED` (402), translated by the desktop into the single
upgrade moment. The local trial meter remains a UX hint; the server is the
enforcement point.

### D6 — Cloud delivery uses job-scoped credentials

Managed accounts do not escrow a Composio key in the cloud bundle. The runner
calls the same proxy with its machine token plus `x-keres-job-id` /
`x-keres-job-token`; the server verifies the job belongs to the machine and
executes as the job's account. BYO accounts continue to escrow their own key.

## Consequences

- New server module `server/src/integrations/` + migration
  `0017_integration_usage.sql`.
- Desktop `HttpComposioClient` gains a backend transport (`set_remote`); the
  manager resolves mode and injects session/job credentials.
- `ComposioStatus` gains `mode`; new IPC `integrations_mode` /
  `integrations_set_mode`; advanced Settings card.
- The agency surface never mentions Composio or API keys.
- Security review required before rotating the platform key: rotate the
  Worker secret; no client redeploy is needed.
