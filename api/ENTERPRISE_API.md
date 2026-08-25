# ENTERPRISE_API.md

**Project:** Keres
**Surface:** Tauri IPC — Enterprise (Stage 18)
**Status:** Implemented (local primitives)
**Architecture:** `docs/architecture/ENTERPRISE_ARCHITECTURE.md`
**Decisions:** `decisions/ADR-018-enterprise-foundation.md`

All commands validate inputs, enforce the enterprise authorization model
(fail closed), and serialize structured `KeresErrorDto` errors. Mutating
commands audit their actual outcome; read-only queries are
permission-checked without auditing.

---

## Status

### `enterprise_status() → EnterpriseStatus`

```ts
interface EnterpriseStatus {
  mode: "personal" | "organization";
  organizationId: string;
  organizationName: string;
  workspaceCount: number;
  memberCount: number;
  teamCount: number;
  managedResourceCount: number;
}
```

`mode` is `"personal"` while exactly one (bootstrap) organization exists.
Personal users see no other enterprise surface.

---

## Organization

### `enterprise_org_get() → Organization`

```ts
interface Organization {
  id: string;
  name: string;
  slug: string;
  status: "active" | "suspended";
  personal: boolean;
  createdAtMs: number;
  updatedAtMs: number;
}
```

Requires membership (`organization.read`).

### `enterprise_org_rename(name) → Organization`

Requires `organization.manage`. Audited as `organization.rename`.

---

## Workspaces & Teams

### `enterprise_workspace_list() → Workspace[]`

```ts
interface Workspace {
  id: string;
  organizationId: string;
  name: string;
  memberIds: string[];
  personal: boolean;
  createdAtMs: number;
}
```

Requires `workspace.manage`.

### `enterprise_workspace_create(name) → Workspace`

Requires `organization.manage`. The creator is added as a member. Audited
as `workspace.create`.

### `enterprise_team_list() → Team[]`

```ts
interface Team {
  id;
  organizationId;
  name;
  memberIds;
  createdAtMs;
}
```

Requires `workspace.manage`. Teams are data-only this stage; team-scoped
evaluation arrives with Stage 33.

### `enterprise_team_create(name) → Team`

Requires `workspace.manage`. Audited as `team.create`.

---

## Policies

### `enterprise_policy_get() → PolicyView`

```ts
interface PolicyView {
  effective: {
    allowedEngines: Engine[] | null; // null = unrestricted; [] = none allowed
    maxConcurrentRuntimes: number | null;
    pinnedSettings: string[];
  };
  organization: ScopePolicy;
  workspaces: [workspaceId, ScopePolicy][];
}

interface ScopePolicy {
  allowedEngines?: Engine[] | null;
  maxConcurrentRuntimes?: number | null;
  pinnedSettings?: string[];
}
```

Requires `settings.manage`. `effective` is the restrictive-wins merge of
the organization and personal-workspace scopes.

### `enterprise_policy_set({ level, scopeId?, policy }) → void`

- `level`: `"organization"` | `"workspace"`.
- `scopeId` required for workspace scope (must exist).
- The policy replaces the whole scope document after validation
  (`max_concurrent_runtimes ≥ 1`; pins are dot-paths of field names).

Requires `policy.manage`. Audited as `policy.set`. Enforced effects:
launch gate for disallowed engines (`POLICY_VIOLATION`), concurrent
runtime cap (`POLICY_VIOLATION`), settings pins
(`SETTINGS_PINNED` on config changes).

---

## Audit

### `enterprise_audit_query(query?) → AuditPage`

```ts
interface AuditQuery {
  resourceType?: string | null;
  actionPrefix?: string | null; // e.g. "profile."
  result?: "allowed" | "denied" | "failed" | null;
  limit?: number | null; // default 100, max 500
  offset?: number;
}

interface AuditPage {
  events: AuditEvent[];
  skippedMalformed: number; // torn/unreadable lines skipped on read
  hasMore: boolean;
}

interface AuditEvent {
  eventId: string;
  timestampMs: number;
  organizationId: string;
  workspaceId: string | null;
  actorId: string;
  resourceType: string | null;
  resourceId: string | null;
  action: string;
  result: "allowed" | "denied" | "failed";
  requestId: string | null;
  metadata: Record<string, unknown>;
}
```

Requires `audit.read`. Events are returned newest-first. Metadata is
filtered through the shared sensitive-key contract before writing; token
material never appears in any event.

---

## Audited operations (non-enterprise surfaces)

| Action name                                                            | Command(s)                  |
| ---------------------------------------------------------------------- | --------------------------- |
| `profile.create/update/delete/launch/stop`                             | profile lifecycle           |
| `environment.regenerate/update`                                        | identity changes            |
| `settings.update`                                                      | `config_update`             |
| `security.mcp_configure / gateway_configure`                           | AI-access configuration     |
| `security.mcp_rotate_token / mcp_reveal_token` (+gateway twins)        | token lifecycle             |
| `security.dev_access`                                                  | developer-access disclosure |
| `policy.set`, `organization.rename`, `workspace.create`, `team.create` | above                       |

Denied enforcement attempts are audited with result `denied`; operation
failures with `failed`. Engine install/rollback require `engine.manage`
but are not individually audited this stage.
