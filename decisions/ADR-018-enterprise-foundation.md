# ADR-018 — Enterprise Foundation

**Status:** Accepted
**Date:** August 2026
**Stage:** 18 — Enterprise Foundation

---

## Context

Stage 18 closes the Browser Platform with organizational primitives:
organizations, teams, users, roles, permissions, resource ownership, audit,
and policies. Constraints discovered at planning time:

- Keres today is a **local-first single-user desktop application**. There is
  no authentication (Stage 32), no server (Stage 31), no multi-user
  deployment (Stage 33), and no remote clients (Stages 29+).
- The roadmap's Stage 18 exit line ("Organizations can manage Keres across
  multiple machines") cannot honestly be satisfied this side of the
  Distributed Platform stages. What _can_ be built now — and what Stages
  31–33 must not have to re-architect — is the **local primitive layer**.
- `MULTI_USER_ARCHITECTURE.md` §39/§43 already defines Local Single-User
  Mode: a personal installation operates as `Local User → Personal
Workspace → resources`, and no client may bypass the
  Organization → Workspace → Resource → Action authorization chain.
- Repository culture (AGENTS §48): model-only data for entities that do not
  exist yet; never fake multi-member UI with one real user.

## Decisions

### D1 — Local enterprise primitives, not remote management

This stage ships the organizational, ownership, authorization, policy, and
audit primitives **embedded in the Rust runtime**, fully local, zero new
hosts contacted. Remote/multi-machine management arrives when real identity
and transport exist (Stages 29–36) and consumes these same contracts. The
roadmap exit line is annotated accordingly in `stages/stage18.md`.

### D2 — Personal by default; centralized ownership registry

Every installation bootstraps an implicit personal organization +
personal workspace + a single provisioned local user (`user_local`, Owner).
Existing resources are adopted into the personal workspace via a startup
sweep plus registration-on-create — **no profile-schema migration**
(profile.json stays v3). Ownership lives in ONE authoritative document
(`<data>/enterprise/resources.json`); resources never embed tenant fields,
so portable profile exports stay organization-clean (stage18.md §45).

### D3 — Model-only identity until authentication exists

Users, teams, and memberships are real versioned data with exactly one
provisioned member. No invitation flows, no placeholder members, no org
management UI beyond what has an owner (AGENTS §48). The `Actor::User(id)`
variant and the `Authorizer` seam exist so non-local actors are testable
today and real after Stage 32 without changing call sites.

### D4 — Fail-closed RBAC with role matrix as source of truth

Authorization evaluates Actor → Membership → Workspace access → Role →
Permission and **denies on any unresolved context** (stage18.md §41).
Five roles (Owner/Administrator/Manager/Member/Viewer per stage18.md §8)
map to capability permissions through one table in `enterprise/authz.rs`;
a pinning test fails if the table changes silently. Policy restrictions
(engine allow-list, concurrency caps, settings pins) apply on top of RBAC;
restrictive-wins merging means a workspace can narrow but never loosen the
organization scope.

### D5 — Enforcement at seams, not scattered checks

- **Launch gate:** `ProfileManager` gains a narrow `LaunchPolicy` seam; the
  enterprise gate installs into it at startup. Every launch path — desktop
  IPC and MCP-driven alike — passes policy enforcement where the engine
  resolves, so `automatic` profiles are judged on the engine they would
  actually launch. The profile layer stays enterprise-independent
  (`None` gate = hermetic tests unchanged).
- **IPC guards:** protected commands route through
  `EnterpriseManager::guarded` (sync ops) or explicit enforce+audit pairs
  (async ops). Read-only queries are permission-checked but not audited.
- **Settings pins:** `config_update` / MCP / Gateway config paths diff the
  serialized before/after configs and refuse pinned leaf paths
  (`SETTINGS_PINNED`).

### D6 — Append-only local audit log

Audit events are JSONL under `<data>/enterprise/audit/`, rotated daily UTC,
size-capped per segment, retention-pruned (30 files). Events carry the full
stage18.md §21 shape (actor, organization, workspace, resource, action,
result, timestamps, metadata) record the **actual outcome**
(allowed/denied/failed) of protected operations, and pass metadata through
the shared cross-language `SENSITIVE_KEYS` filter so secrets structurally
cannot enter the log. Reads tolerate a torn trailing write and report how
many lines were skipped instead of hiding them.

## Consequences

- Personal users see **one** new surface: the audit history on Diagnostics.
  Everything else is invisible unless a second organization/workspace is
  ever created.
- With a single always-owner actor, RBAC denials are unreachable through
  the UI today — their correctness is proven by unit tests injecting
  non-member actors, which is honest groundwork rather than dead weight:
  Stages 32/33 wire real identities into the same evaluator.
- Config schema stays v4; profile schema stays v3. Zero migration risk to
  existing installs.
- New error category `ENTERPRISE` (+10 codes) joins the taxonomy and TS
  union.
