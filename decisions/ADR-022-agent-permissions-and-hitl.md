# ADR-022: Agent Permissions & Human-in-the-Loop

**Status:** Accepted
**Date:** August 2026
**Stage:** 22 — Agent Permissions & HITL
**Supersedes:** none
**Related:** ADR-019/020/021 (agent platform, execution, memory),
ADR-018 (enterprise foundation — audit store reuse),
`docs/agent/AGENT_PERMISSIONS.md`, `docs/agent/HUMAN_IN_THE_LOOP.md`,
`docs/agent/AGENT_AUDIT_ARCHITECTURE.md`, `stages/stage22.md`

## Context

Stages 19–21 gave agents a bounded execution loop whose only authorization is
the MCP-derived preset: tools above the ceiling are filtered from the catalog
and refused at the tier gate; denials are terminal for the call. Nothing can
ask a human. The contracts (`AGENT_PERMISSIONS.md`,
`HUMAN_IN_THE_LOOP.md`) require a centralized Permission Engine deciding
ALLOW / DENY / ASK **before** any action reaches the Automation API, with
scoped expiring approvals and runtime-level pause/stop control. Stage 20's
state machine already reserves `WaitingForPermission` and `Paused` with pinned
exit rules so this stage cannot improvise a divergent machine.

The central principle (AGENT_PERMISSIONS §100):

> «The model proposes. The permission system decides. The runtime enforces.»

## Decisions

### D1 — Ceiling + overlay; one permission vocabulary

The existing MCP access preset stays the capability ceiling exactly as Stage 19
delegated it (`mcp::preset::session_permissions`; tier gate unchanged). On top,
a NEW agent-scoped **approval policy** classifies each authorized tool by risk
and resolves ALLOW / ASK / DENY. There is deliberately no second tier enum, no
per-tool permission flags: presets remain policy templates over one vocabulary
(AGENT_PERMISSIONS §96), and the wizard presents both choices.

### D2 — Deterministic pure-function evaluation; honest scope subset

The evaluator is a pure function `(action classification, policy) → Decision`
— same request + same policy state ⇒ same decision (AGENT_PERMISSIONS §98).
Scope hierarchy is honestly reduced to what exists locally:
app-default policy ← agent policy (most restrictive wins); task scope arrives
with Stage 23, org/user scopes with the multi-user stages. Classification is
**tool-level risk** (LOW/MEDIUM/HIGH; CRITICAL reserved) plus URL-domain rules
on navigate — semantic actions like `message.send` are not reliably detectable
over generic browser ops and are documented as a limitation, not silently
claimed. Unknown risk classes fail closed to ASK.

### D3 — Approvals are single-use, hash-bound, and expire

An approval request captures `(agent_id, execution_id, tool, action_hash,
risk, reason, redacted preview)` where `action_hash` = SHA-256 over the
canonical serialization of the exact `AutomationOperation` (sha2 is already a
dependency). Resolution is atomic (first decision wins); before executing, the
runtime re-validates the binding and re-runs the policy evaluation so a policy
changed to DENY during the wait refuses execution despite the approval
(HUMAN_IN_THE_LOOP §88–89). Expiry uses fixed internal constants (~5 min,
bounded re-request loop) — no configuration surface this stage. Requests live
in an in-memory registry: executions die with the process anyway, decisions
persist via the audit store and execution records.

### D4 — Enforcement is centralized in the single tool funnel

The engine runs inside `RunContext::invoke_tool` — the one place every browser
tool call already passes through — never as per-tool branches in the loop and
never inside individual tools (stage vision §2/§21). Control-plane tools
(`finish`, memory tools) bypass approvals because they do not touch the
browser. The loop core learns only two things: pause checks at safe points and
an extended denial classifier. `WaitingForPermission` is entered around the
bounded, cancel-sliced wait; `Paused` at loop safe points; both per the
pinned transition table.

### D5 — Audit reuses the enterprise append-only store; payloads stay out

Every permission-sensitive event (allowed/denied/approval lifecycle/pause/
stop/policy change) appends to the existing enterprise JSONL audit store via
a narrow callback seam injected into the runtime — no second audit
architecture (stage vision §31). Audit metadata carries ids, codes, and risk
labels only; action previews (form values, scripts, URLs) appear exclusively
in the in-memory approval request for UI display, secret-shape-screened and
size-capped, never traced, logged, or audited.

### D6 — Stop authority never depends on the model

Pause/resume flip a flag checked at loop safe points; stop/emergency stop set
the existing cancel flag AND force-resolve pending approvals (CANCELLED) AND
cancel the registered in-flight automation action id. MCP/Gateway interactive
approvals stay deferred (`-32003` remains reserved): their clients share the
same boundary underneath, and interactive remote approval needs Task/Scheduler
context (Stage 23+).

## Consequences

- `AgentDefinition` gains `approval_policy` as a serde-defaulted field —
  schema stays v1; Stage 19/20/21 definitions parse unchanged.
- New stable error codes under the Agent category (`AGENT_APPROVAL_*`,
  `AGENT_PAUSED`-family refusals) extend `is_permission_denial` so steps
  classify as denied, not generic failures.
- The state-machine table adds the entries that _produce_ the reserved states;
  the "reserved unreachable" test is replaced by production-reachability tests.
- Approval latency bounds interact with execution deadlines: waits respect the
  remaining wall clock, so a near-deadline run fails honestly rather than
  waiting forever.
