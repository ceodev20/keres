# ADR-079 — Multi-Tenant Organization and Workspace Model

**Status:** Accepted — implemented (Stage 32A/32B foundation)
**Date:** November 2026
**Supersedes:** none
**Related:** ADR-018, ADR-060, ADR-061, ADR-082, ADR-083, ADR-084

## Context

Keres is local-first, but the cloud control plane is account-scoped: every
machine, schedule, job, bundle, and usage row belongs to an `account_id`.
Agencies need to manage isolated client environments under one agency
account, and clients need scoped access without a Keres account of their own.

Stage 18 already defines `Organization → Workspace → Resource → Action`
authorization for local enterprise primitives. The cloud must use the same
model rather than inventing a second tenancy system.

## Decision

1. **Organization = tenant (agency).** It is the hard isolation and billing
   boundary. An account may belong to many organizations.
2. **Workspace = primary isolation boundary (client).** Profiles, tasks,
   schedules, cloud machines, bundles, files, messages, and client seats
   belong to exactly one workspace.
3. **Account = authentication identity.** The existing `keres_accounts`
   table remains the login/billing anchor; it does not define tenancy.
4. **Personal compatibility:** every account is backfilled with
   `org_personal_<account>` and `ws_personal_<account>`. Legacy account-scoped
   routes resolve to this personal workspace, so single-user installs see no
   change.
5. **Authorization is fail-closed and server-side:**
   `account → active membership → workspace grant → permission`.
   Owner/administrator membership grants every workspace in the org; everyone
   else needs an explicit workspace grant, and the effective role is never
   broader than the organization role.
6. **Roles:** owner, admin, manager, operator, developer, viewer. Permissions
   are capability names (`workspace.manage`, `client_key.manage`,
   `message.send`, `cloud.run`, ...) that also serve as audit actions.
7. **Cloud rows carry `org_id` and `workspace_id`.** Migration `0021`
   backfills existing rows to the personal workspace. New resources are
   created with the resolved workspace and list/status queries filter by it.
8. **Audit:** every organization/workspace/membership mutation writes an
   append-only `keres_tenancy_audit` row with secrets stripped.

## Consequences

- One tenancy model from desktop enterprise primitives to cloud.
- Existing single-user behavior is preserved through personal bootstrap.
- A client seat can be authorized without inventing a second account system.
- Future dedicated-isolation tiers can add an org flag without changing the
  authorization chain.

## Not in this decision

- Cross-organization resource sharing (explicitly denied by default).
- SSO/SCIM.
- Per-tenant database schemas or dedicated infrastructure.
