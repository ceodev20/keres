# Stage 18 — Enterprise Foundation

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 18 — Enterprise Foundation)
**Companion docs:** `docs/architecture/ENTERPRISE_ARCHITECTURE.md`,
`api/ENTERPRISE_API.md`, `docs/server/MULTI_USER_ARCHITECTURE.md`,
`decisions/ADR-018-enterprise-foundation.md`, `docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Groundwork: ADR-018, `ErrorCategory::Enterprise` + 9 codes, storage layout (`<data>/enterprise/`) | Done |
| B | Enterprise store & model: versioned documents, personal bootstrap, centralized ownership registry, profile adoption | Done |
| C | Authorization engine: permission enum, role matrix, fail-closed evaluator, `LaunchPolicy` seam + IPC guards | Done |
| D | Policy engine: restrictive-wins merge, launch gate (engines + concurrency), settings pins | Done |
| E | Audit: append-only JSONL store (rotation/cap/retention/redaction), guarded operations, `enterprise_audit_query` | Done |
| F | Frontend: types/service/store + Diagnostics audit history (the only visible surface) | Done |
| G | Gates & docs closure | Done |

### Implementation record (2026-08)

- **Phase A:** `decisions/ADR-018-enterprise-foundation.md` records D1–D6
  (local primitives not remote management; personal-by-default with a
  **centralized** ownership registry; model-only identity until Stage 32;
  fail-closed RBAC with a pinned matrix; enforcement at seams — launch-gate
  trait + IPC guards + settings pins; append-only local audit log).
  `ErrorCategory::Enterprise` added to the Rust taxonomy and the TS union
  with codes `PERMISSION_DENIED` / `POLICY_VIOLATION` / `SETTINGS_PINNED` /
  `ORGANIZATION_NOT_FOUND` / `WORKSPACE_NOT_FOUND` / `USER_NOT_FOUND` /
  `RESOURCE_NOT_FOUND` / `ENTERPRISE_DATA_CORRUPTED` /
  `AUDIT_WRITE_FAILED`.
- **Phase B:** `src-tauri/src/enterprise/` — `model.rs` (Organization,
  Workspace, User, Team, Membership, Role, Visibility, ResourceKind,
  OwnershipEntry, Actor; schema v1 with strict version rejection),
  `store.rs` (atomic JSON documents under `<data>/enterprise/{org,
  resources,policies}.json`; corrupt or unknown-schema content is a loud
  error, never a silent rewrite). Bootstrap is idempotent on every startup:
  `org_personal` + `ws_personal` + `user_local` (Owner). Existing profiles
  are adopted by a startup sweep plus registration-on-create; adoption never
  rewrites existing entries. Profile schema stays v3 — ownership lives in
  the registry, not in resource files.
- **Phase C:** `authz.rs` — capability-style permissions that double as
  audit action names; five-role matrix (Owner/Administrator = everything;
  Manager = resources + workspaces but not engine/security/settings/org/
  policy management; Member = read/launch/execute/create-task +
  `organization.read`; Viewer = read-only) pinned by a test;
  `DefaultAuthorizer` evaluates actor → ownership entry → active
  membership → workspace access (member, admin, or organization-wide read
  share) → role, denying on any unresolved context. The desktop user is
  `Actor::LocalUser`; `Actor::User(id)` exists so non-member denials are
  proven by tests today and real after Stage 32.
- **Phase D:** `policy.rs` — per-scope policies
  (`allowed_engines`, `max_concurrent_runtimes`, `pinned_settings`);
  restrictive-wins merge (workspace may narrow, never loosen — §18 worked
  example tested; empty allow-list legal = nothing allowed); validation of
  caps and pin paths. Enforcement: (1) `LaunchPolicy` seam in
  `ProfileManager` installed as `EnterpriseLaunchGate` at startup — every
  launch path including MCP-driven ones is judged on its *resolved* engine
  against the allow-list and live concurrent-runtime count
  (`POLICY_VIOLATION`, actionable copy, no jargon); (2) settings pins diff
  serialized before/after configs in `config_update`, `mcp_configure`, and
  `gateway_configure` and refuse pinned leaf paths (`SETTINGS_PINNED`;
  parent pins block nested fields).
- **Phase E:** `audit.rs` — append-only JSONL under
  `<data>/enterprise/audit/events-YYYYMMDD.jsonl`; daily UTC rotation via a
  std-only civil-date conversion, size-capped numbered segments, retention
  prune to newest 30 files; metadata filtered through the shared
  cross-language `SENSITIVE_KEYS` list before writing (case-insensitive);
  reads skip torn trailing lines and report skipped counts. Protected
  commands run inside `EnterpriseManager::guarded`
  (profile create/update/delete/launch/stop, environment regenerate/update)
  or explicit enforce+audit pairs (async MCP/Gateway configure, token
  rotate/reveal, developer-access disclosure, config updates); credential
  set/clear enforce `profile.credentials`. Denied attempts audit with
  result `denied`; failures with `failed`. Token rotation discards the new
  token material — nothing secret is ever returned over IPC, logged, or
  audited.
- **Phase F:** TS types (+`ENTERPRISE` category, `EnterpriseStatus`,
  `AuditEvent/Page/Query`), `services/enterprise.ts`,
  `stores/enterpriseStore.ts`, and one component: `AuditLog` on Diagnostics
  — newest-first history with outcome filter and honest empty/skipped-line
  states. This is deliberately the ONLY enterprise surface: personal users
  get their own action history; org machinery stays invisible until real
  organizations exist (exit criterion "hidden from users who do not need
  it").
- **Phase G:** fmt clean; clippy `-D warnings` green after fixing six new-
  code lints (clamp pattern, `to_vec`, `unwrap_or_default`,
  field-reassign defaults in tests ×3); **898 Rust tests hermetic green**
  (+55 enterprise suite vs Stage 17's 843) covering model serde/migrations,
  bootstrap idempotency, registry round-trips, the full RBAC matrix with
  injected non-member/disabled/multi-org actors, visibility sharing,
  policy precedence and gates, audit rotation/retention/torn-line/redaction,
  guarded outcomes, and pin enforcement; **163 TS tests green** (+7:
  AuditLog rendering/filter/failure/empty states + enterpriseStore).
  npm lint/typecheck/format/test/build all green. Docs closed: ADR-018;
  `docs/architecture/ENTERPRISE_ARCHITECTURE.md` (new, Implemented);
  `api/ENTERPRISE_API.md` (new); MULTI_USER_ARCHITECTURE → "Partially
  Implemented — local primitives"; SECURITY.md §15 (authorization & audit
  map); PRIVACY.md §7 (audit-log data posture); ERROR_HANDLING.md §2/§2a
  (Enterprise category map); STORAGE_ARCHITECTURE.md (`enterprise/` tree);
  stage file; MEMORY journal.

Honest deviations & boundary statements:

- **"Organizations can manage Keres across multiple machines" (roadmap exit
  line) is NOT claimed.** Without authentication/server/cloud (Stages
  29–36) there is no multi-machine anything. This stage delivers the local
  primitive layer those stages consume unchanged — recorded explicitly in
  ADR-018 D1 and annotated here.
- **RBAC denials are unreachable through the UI today** because every
  desktop actor is the provisioned Owner. Denial correctness is proven by
  unit tests injecting non-member/disabled actors; this is groundwork, not
  dead enforcement.
- **Teams are data-only** (create/list IPC, no UI, no evaluation semantics)
  pending Stage 33's real membership management.
- Engine install/update-check/rollback require `engine.manage` but are not
  individually audited this stage (install/rollback are permission-gated;
  update-check is read-only).

## Objective

Establish the underlying organizational, ownership, authorization, policy,
and audit primitives so Keres can safely support teams later without
compromising the simple experience:

```text
Actor → Membership → Workspace → Resource → Role → Policy → Allow/Deny
                                                        ↓
                                              Audit(actual outcome)
```

> **Enterprise-grade underneath, simple on top.**

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Ownership representation | Centralized enterprise registry keyed by resource id; no profile-schema migration (stage18.md §45 compatibility adapter) |
| Users/Teams | Model-only, single provisioned local user owning a Personal workspace; no invitation flows, no fake members (AGENTS §48) |
| UI surface | Audit viewer only (Diagnostics); everything else invisible for personal users |
| Policy enforcement | Launch gates (allowed engines) + concurrency limits + settings pins enforced locally; approval hooks reserved for Stage 22 |

## Verified Current State (grounding for the implementer)

Confirmed in the repo at Stage 17 close:

- No organizational/workspace/user/role/policy/audit infrastructure existed
  anywhere in `src-tauri/src`.
- Config schema v4; profile schema v3; single implicit desktop user; no
  authentication, server, or remote clients.
- Contracts to build against: stage18.md vision; MULTI_USER_ARCHITECTURE
  (§27 explicit workspace access, §31 isolation chain, §39 local
  single-user mode, §43 no-bypass rule); AUTHENTICATION_ARCHITECTURE
  (auth ≠ authorization; offline local operation).
- Existing seams honored: keyring `CredentialStore` pattern for secrets;
  cross-language `SENSITIVE_KEYS` contract; atomic-write storage helper;
  per-layer error categories.

## Non-Goals

Stage 18 does not implement:

- Invitations/email, SSO, SCIM, device pairing, identity federation.
- Multi-machine sync, remote management, server/cloud/billing.
- Agent/task/schedule ownership semantics beyond forward-compatible types.
- Connector control (no connectors exist yet).
- Team-scoped permission evaluation (data-only teams this stage).
- Any org-management UI (members/workspaces/policies screens).

## Exit Criteria

Stage 18 is complete when:

- Organizations can exist (personal bootstrap idempotent; additional
  workspaces/teams creatable via IPC), users belong to organizations
  (model + membership records), roles can be assigned and are enforced
  through ONE central matrix — **proven by the 55-test enterprise suite**.
- Resources have explicit ownership in a single registry; profiles without
  entries are inaccessible even to the Owner (fail closed).
- Policies restrict behavior: disallowed engines refuse launches
  (`POLICY_VIOLATION`), concurrent-runtime caps hold, pinned settings
  refuse changes (`SETTINGS_PINNED`) across config/MCP/Gateway surfaces —
  all test-proven, including the §18 precedence example.
- Sensitive operations fail closed on unresolved context; sensitive actions
  produce structured audit events recording actual outcomes; audit data
  structurally cannot contain secrets.
- Desktop consumes one authorization model; personal users see zero change
  beyond an honest audit-history view; enterprise machinery stays hidden
  unless used.
- All gates pass: fmt/clippy `-D warnings`/hermetic suites/npm
  lint+typecheck+format+test+build.

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| Guard touches many IPC paths | One shared `guarded` wrapper + async enforce/audit pair; each protected command exercised through manager-level tests |
| Over-build toward Stage 33 | Model-only rule + explicit non-goals; forward contracts carry `#[allow(dead_code)]` with documented rationale |
| Audit growth | Daily rotation + size caps + 30-file retention from day one |
| Personal-mode regression | AuditLog is additive on Diagnostics; no other UI renders enterprise state (asserted by Diagnostics suite) |
| Same-lock deadlocks in the facade | Nested same-RwLock acquisitions eliminated during review (status computes from one acquisition; config snapshot taken before write guard) |
