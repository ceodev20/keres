# MULTI_TENANCY_ARCHITECTURE.md

**Project:** Keres
**Status:** Implemented (Stages 32A�32I, backend); desktop/PWA UI pending
**Decisions:** ADR-079, ADR-080, ADR-081, ADR-082, ADR-083, ADR-084

---

## 1. Model

```text
Account (auth + billing identity)
  └── Organization (TENANT = agency)
        ├── Membership (owner/admin/manager/operator/developer/viewer)
        └── Workspace (CLIENT = isolation boundary)
              ├── Members (workspace role, never broader than org role)
              ├── Profiles / Tasks / Schedules / Recordings
              ├── Cloud machines / jobs / bundles / usage
              ├── Cloud Files
              ├── Agency messages
              └── Client seats (no Keres account)
```

- One account may belong to many organizations.
- A workspace belongs to exactly one organization.
- Personal accounts are backfilled to `org_personal_<account>` +
  `ws_personal_<account>`; legacy routes resolve there unchanged.
- Cross-organization access is denied by default.

## 2. Authorization chain

```text
Authenticated account
  → active organization membership
  → workspace grant (or owner/admin implicit)
  → effective role = stricter(org role, workspace role)
  → permission check
  → action
```

Fail closed. The Worker is the only evaluator. Client-supplied org/workspace
ids are re-resolved on every request. Cloud routes resolve a workspace before
touching machines, schedules, jobs, bundles, or usage.

## 3. As-built modules

```text
server/supabase/migrations/0018_tenancy.sql
server/supabase/migrations/0020_client_access.sql
server/supabase/migrations/0021_cloud_workspace_scope.sql

server/src/tenancy/model.ts      roles, permissions, availability math
server/src/tenancy/store.ts      memory + Supabase persistence
server/src/tenancy/service.ts    authorization, lifecycle, audit
server/src/tenancy/handlers.ts   /v1/orgs surface

server/src/client/model.ts       invites, seats, sessions, messages
server/src/client/store.ts       memory + Supabase persistence
server/src/client/service.ts     exchange, passkey, sessions, messages
server/src/client/handlers.ts    /v1/client + workspace owner routes
```

## 4. HTTP surface

Owner/agency:

```text
GET/POST            /v1/orgs
GET                 /v1/orgs/{org}
GET/POST            /v1/orgs/{org}/workspaces
GET/PATCH           /v1/orgs/{org}/workspaces/{ws}
PUT                 /v1/orgs/{org}/workspaces/{ws}/availability
GET/PUT/DELETE      /v1/orgs/{org}/members[/{account}]
GET/PUT/DELETE      /v1/orgs/{org}/workspaces/{ws}/members[/{account}]
GET                 /v1/orgs/{org}/audit
POST/GET/DELETE     /v1/orgs/{org}/workspaces/{ws}/access-keys[/{id}]
GET/DELETE          /v1/orgs/{org}/workspaces/{ws}/seats[/{id}]
POST/GET/DELETE     /v1/orgs/{org}/workspaces/{ws}/messages[/{id}]
GET                 /v1/orgs/{org}/workspaces/{ws}/messages/{id}/receipts
```

Client (no account):

```text
POST /v1/client/auth/key          one-time invite → setup token
POST /v1/client/seat/passkey      mandatory passkey → scoped session
POST /v1/client/auth/passkey      device-bound sign-in
POST /v1/client/logout
GET  /v1/client/me
GET  /v1/client/messages
POST /v1/client/messages/{id}/read
POST /v1/client/messages/{id}/acknowledge
```

Cloud routes accept an optional `workspaceId` (body or query). Missing means
the caller's personal workspace. The resolver enforces `cloud.read`,
`cloud.run`, or `cloud.manage` before the service sees the request.

## 5. Client seat lifecycle

```text
key created (14d, shown once)
  → client enters code
  → atomic consume + seat in setup (15m setup token)
  → client sets passkey (8–128 chars)
  → active seat + opaque HttpOnly session
  → messages/runs/files for that workspace only
  → agency revoke → key/seat/sessions dead
```

- Codes are PBKDF2-verified; secrets are never logged or returned twice.
- Seat is bound to the first device; another device is refused until an agency
  reset/reissue.
- Failed passkeys lock the seat after 5 attempts for 15 minutes.
- Client seats cannot reach account, billing, member, settings, or
  sibling-workspace routes.

## 6. Cloud workspace isolation

- `keres_cloud_machines/schedules/jobs/usage/bundles/sessions` carry
  `org_id` + `workspace_id`.
- Migration 0021 backfills legacy rows to the personal workspace.
- One machine per `(workspace, profileGroup)`; one job per
  `(workspace, occurrence)`.
- `status`, `usage`, `run-now`, schedules, bundles, remote login, disable, and
  remove are workspace-resolved.
- Bundle R2 keys are moving to the org/workspace prefix; legacy
  `cloud/{accountId}/...` remains readable during migration.

## 7. Availability

`workspaces.settings.availability` supports `always`, `scheduled`, and
`paused`, with independent `pauseClientAccess` / `pauseExecution` switches.
Client data routes return `423` while client access is paused; `/v1/client/me`
still reports status. Execution-pause scheduler gating and missed-run stamping
remain (ADR-083).

## 8. Security invariants

1. No route trusts a client-supplied tenant/workspace id without re-resolution.
2. A client seat resolves its workspace from the session only.
3. Cross-org and cross-workspace reads/writes fail closed.
4. Secrets (invite codes, passkeys, session hashes, tokens) are never returned
   after creation or written to logs/audit.
5. Audit metadata strips secret-looking keys.
6. A revoked key/seat kills derived sessions.
7. Paused workspaces block client data access.

## 9. Execution, credits, and messaging

- **Ephemeral runs (32C):** `execution=ephemeral` creates a template machine
  only. Each run provisions a fresh Fly Machine (`auto_destroy`, no mounts),
  attaches the job, and destroys the machine/record on report, cancel, or
  timeout. Persistent machines remain the default.
- **Credits (32E):** `keres_credit_wallets/holds/ledger`; 1 credit = 0.001
  USD retail, 3x markup; holds before runs; compute settlement on completion;
  idempotent by run id; balances never negative. Enforced with
  `CLOUD_CREDITS_ENFORCED=1`.
- **LLM routing (32F):** DeepSeek default, OpenRouter failover, `zdr` mode
  (OpenRouter only, collection denied), BYOK on every tier; usage receipts
  feed the ledger.
- **Announcements (32I):** operator-authored platform notices with
  server-resolved audiences (all/agencies/client seats/org/workspace/seat),
  receipts, and `x-operator-id` audit. Agency messages remain tenant-scoped.
- **Availability (32H):** client pause blocks data routes with `423`;
  execution pause makes scheduler wakes skip/miss and `run-now` return
  `CLOUD_WORKSPACE_PAUSED`.

## 10. Remaining work

- Desktop (Tauri) org/workspace switcher (PWA client console is live at `/client`).\r?\n- Streaming SSE support for the LLM proxy (JSON non-streaming is live).\r?\n- Pack checkout wiring and per-workspace budget caps (top-up/ledger HTTP is live).\r?\n- Per-workspace DEK escrow and interactive live view on ephemeral runs.
