# ENTERPRISE_ARCHITECTURE.md

**Project:** Keres
**Component:** Enterprise Foundation (Stage 18)
**Status:** Implemented (local primitives)
**Decisions:** `decisions/ADR-018-enterprise-foundation.md`
**Related:** `docs/server/MULTI_USER_ARCHITECTURE.md`,
`docs/server/AUTHENTICATION_ARCHITECTURE.md`, `stages/stage18.md`

---

## 1. Purpose

The enterprise layer provides the organizational, ownership, authorization,
policy, and audit primitives underneath Keres:

> **Enterprise-grade underneath, simple on top.**

Stage 18 implements these primitives **locally**, inside the Rust runtime.
Remote identity, servers, and multi-machine management arrive in the
Distributed Platform stages and consume the same contracts — nothing here
is thrown away, nothing here requires them.

---

## 2. What exists today vs later

| Capability | Stage 18 (now) | Later stages |
| ---------- | -------------- | ------------ |
| Organizations / workspaces / teams | Model + personal bootstrap; local CRUD via IPC | Real tenants (33) |
| Users | One provisioned local user | Authenticated identities (32) |
| Roles & permissions | Evaluated RBAC matrix, fail closed | Same evaluator, real actors |
| Resource ownership | Centralized registry, personal workspace | Shared workspaces (33) |
| Policies | Enforced: engine allow-list, concurrency caps, settings pins | Approval policies (22), cloud quotas |
| Audit | Local append-only JSONL log + UI history | Remote export / SIEM (future) |

Non-goals this stage (per stage18.md §53–54): SSO, SCIM, device pairing,
billing, connectors control, agent/task ownership beyond forward-compatible
types.

---

## 3. Module layout

```text
src-tauri/src/enterprise/
├── model.rs    Organization · Workspace · User · Team · Membership · Role
│               OwnershipEntry · Visibility · Actor (+ schema migrations)
├── store.rs    <data>/enterprise/{org,resources,policies}.json — atomic
│               writes, corrupt = loud error, never silent rewrite
├── policy.rs   ScopePolicy per org/workspace scope; restrictive-wins merge;
│               EffectivePolicy launch gate + settings-pin matching
├── authz.rs    Permission enum · role→permission matrix · Decision/DenyReason
│               · DefaultAuthorizer (fail-closed evaluation)
├── audit.rs    Append-only JSONL store: daily rotation, size rollover,
│               retention prune, SENSITIVE_KEYS metadata filter, bounded query
└── manager.rs  EnterpriseManager facade: queries, mutations, enforcement,
                guarded operations, adoption, status
```

Storage:

```text
<data_dir>/enterprise/
├── org.json         organizations, users, teams, memberships, workspaces
├── resources.json   centralized ownership registry
├── policies.json    organization/workspace policy documents
└── audit/
    └── events-YYYYMMDD.jsonl
```

---

## 4. Personal bootstrap

On every startup `EnterpriseManager::open` loads (or creates) the documents
and runs an idempotent bootstrap:

```text
org_personal  ("Personal", personal: true)
ws_personal   (members: [user_local], personal: true)
user_local    ("Local User", kind: local)
mem_*         (user_local → Owner of org_personal)
```

Existing profiles are adopted by a startup sweep (`adopt_profiles`) and by
registration on create. Adoption never rewrites existing entries.

A fresh install therefore needs zero configuration and shows zero new UI
except the Diagnostics audit history.

---

## 5. Authorization

Evaluation order (all steps mandatory, any failure ⇒ Deny):

```text
Actor → resource ownership entry → organization membership (active)
      → workspace access (member OR Owner/Administrator OR org-wide read share)
      → role × permission matrix → Allow
```

Permission names are capability-style (`profile.read`, `profile.launch`,
`engine.manage`, `security.manage`, `settings.manage`, `workspace.manage`,
`organization.manage`, `organization.read`, `policy.manage`,
`audit.read` …) and double as audit action names.

Role summary:

| Role | Grants |
| ---- | ------ |
| Owner / Administrator | everything |
| Manager | all resource management + `workspace.manage` + reads; NOT engine/security/settings/organization/policy management |
| Member | use resources: read, `profile.launch`, `agent.execute`, task create/cancel, `organization.read` |
| Viewer | read-only permissions only |

Policy checks apply after an Allow: `EffectivePolicy::check_launch`
(engine allow-list ∩ across scopes, concurrency cap = min across scopes)
and settings pins (a pin on a parent path blocks nested leaves).

---

## 6. Enforcement seams

1. **LaunchPolicy seam** (`enterprise::LaunchPolicy`): implemented by
   `EnterpriseLaunchGate`, installed into `ProfileManager` at startup.
   Called inside `ProfileManager::launch` after engine resolution — covers
   desktop IPC and any future caller (MCP) identically.
2. **IPC guards:** mutating enterprise-sensitive commands call
   `EnterpriseManager::guarded` (enforcement + outcome audit around the
   operation). Async commands enforce first, then audit their outcome.
   Guarded surfaces: profile create/update/delete/launch/stop,
   environment regenerate/update, proxy credential set/clear, engine
   install/rollback, MCP/Gateway configure + token rotate/reveal +
   developer-access disclosure, config updates.
3. **Settings pins:** config-mutating commands diff serialized before/after
   values; a pinned path raises `SETTINGS_PINNED`.

Read-only queries (`*_list`, `enterprise_status`, `enterprise_org_get`,
`enterprise_audit_query`) are permission-checked without writing audit
events.

---

## 7. Audit event model

```json
{
  "eventId": "evt_1756…_0",
  "timestampMs": 1787529600000,
  "organizationId": "org_personal",
  "workspaceId": "ws_personal",
  "actorId": "user_local",
  "resourceType": "profile",
  "resourceId": "profile_1756…_0",
  "action": "profile.launch",
  "result": "allowed",
  "requestId": null,
  "metadata": { "detail": "…" }
}
```

Rules: events record actual outcomes; metadata passes the cross-language
`SENSITIVE_KEYS` filter (secrets structurally cannot be written); token
reveal/rotate events never contain token material; rotation is daily UTC
with size-capped numbered segments; retention keeps the newest 30 files;
queries tolerate torn trailing lines and report skipped counts.

---

## 8. IPC surface (`api/ENTERPRISE_API.md` is the stable contract)

`enterprise_status`, `enterprise_org_get`, `enterprise_org_rename`,
`enterprise_workspace_list/create`, `enterprise_member_list`,
`enterprise_team_list/create`, `enterprise_policy_get/set`,
`enterprise_audit_query`.

Errors use category `ENTERPRISE`: `PERMISSION_DENIED`,
`POLICY_VIOLATION`, `SETTINGS_PINNED`, `ORGANIZATION_NOT_FOUND`,
`WORKSPACE_NOT_FOUND`, `USER_NOT_FOUND`, `RESOURCE_NOT_FOUND`,
`ENTERPRISE_DATA_CORRUPTED`, `AUDIT_WRITE_FAILED`.

---

## 9. Relationship with other layers

- **Agent platform (19+):** agents/tasks/schedules exist as
  forward-compatible `ResourceKind`s and permission names only. Agents must
  not bypass the same authorization chain (MULTI_USER §43).
- **MCP/Gateway:** access presets remain the AI-access boundary; enterprise
  policy may further restrict launches they trigger through the same seam.
  Approval-required outcomes integrate with HITL (Stage 22).
- **Authentication (32) / Multi-user (33):** swap `Actor::LocalUser` for
  authenticated actors and add membership management; the evaluator,
  registry, policy merge, audit store, and UI contracts stay as built.
