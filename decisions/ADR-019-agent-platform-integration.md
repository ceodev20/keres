# ADR-019: Agent Platform Integration

**Status:** Accepted
**Date:** August 2026
**Stage:** 19 — Agent Platform Integration
**Supersedes:** none
**Related:** ADR-009 (session architecture), ADR-010 (automation API),
ADR-011 (native MCP), ADR-012 (Playwright compatibility),
ADR-018 (enterprise foundation)

## Context

The Browser Platform (Stages 1–18) is complete. Stage 19 connects the agent
architecture documents (`AGENT_ARCHITECTURE.md`, `AGENT_RUNTIME.md`,
`AI_PROVIDER_ARCHITECTURE.md`) to that platform. The roadmap is explicit:
there is no separate "agent core" stage that rebuilds established layers; the
first agent stage proves the end-to-end path through existing seams.

Two product constraints shape every decision:

1. Keres is **not primarily an autonomous agent platform** (AGENTS.md §4).
   Agents are one capability among profiles, automation, MCP, and Playwright.
2. «Choose, don't configure» — users pick a purpose, an AI, a profile, and a
   permission preset; the runtime handles protocol, limits, and policy.

## Decisions

### D1 — Definition and runtime state are separate; storage mirrors profiles

`AgentDefinition` (schema v1) is persistent configuration under
`<data>/agents/<id>/agent.json`; execution records are separate files under
`<data>/agents/<id>/executions/`. Runtime state (current execution, session,
step counter) lives in memory only, exactly as sessions do. Atomic writes,
strict schema-version rejection, loud corruption errors — the profile-store
conventions, unchanged.

### D2 — Provider-neutral adapter seam; BYOK keys in the OS keyring

`ProviderAdapter` normalizes chat + tool calling across providers. Stage 19
ships a deterministic MockProvider (tests + gated live check), an
OpenAI-compatible adapter (covers OpenAI, Ollama/vLLM/LM Studio via base URL,
and custom endpoints), and native Anthropic and Gemini adapters. API keys are
user-owned ("bring your own key") and stored only in the OS keyring under
`ai::<provider>`; provider configuration documents hold non-secret fields
only (base URL, model defaults). No new HTTP dependency: ureq, already in the
tree. Streaming is out of scope this stage and reported honestly in the
capability table.

### D3 — Permission presets are reused, not reinvented

An agent's browser authority is expressed with the same three presets users
already chose for MCP access (Observe only / Browse & interact / Fully
automate). The mapping to `SessionPermissions` reuses the `mcp::preset`
matrix; a pinned parity test fails if the two mappings drift. Sessions are
created as `SessionOwner::Agent { id }` via
`create_session_with_permissions` — the same user-authorized-override path
MCP uses. There is no second permission system.

### D4 — The loop runs in Rust with runtime-enforced limits

One worker thread per execution inside the desktop process. Hard limits from
the definition (max steps, max tool calls, wall-clock) are enforced by the
runtime before every model call and tool call — the model can never waive
them. Cancellation is cooperative, checked at safe points. Failures classify
(transient vs permanent); transient failures retry once, everything else
fails honestly. Structured results persist per execution.

### D5 — The four-layer no-bypass boundary is load-bearing

Every browser action an agent takes goes through
`AutomationManager::execute`, which enforces the session permission pipeline;
sessions come from `SessionManager`; launches go through `ProfileManager`
(inheriting the Stage 18 enterprise launch gate). The agent tool registry
maps each tool to exactly one `AutomationOperation` plus its tier; a pinned
test proves tier parity with the gateway's `operation_tier`, so an operation
an MCP preset would deny cannot become reachable by naming it differently in
the agent layer. Direct protocol/backend access from agent code is a build-
breaking review failure.

### D6 — Approvals stay reserved for Stage 22

Presets bound authority up front; mid-run approval requests, pause/resume,
and escalation do not exist yet and are never simulated. When a future policy
would demand approval, this stage's honest behavior is to stop with a clear,
structured result.

## Consequences

- The agent system adds no new config-schema surface and no new permission
  vocabulary; both stay owned by their existing stages.
- Provider wire formats are pinned by golden tests, so upstream API changes
  surface as test failures rather than silent breakage.
- Because agents reuse `ResourceKind::Agent`/`Permission::Agent*` from the
  Stage 18 model, enterprise authorization and audit apply without new
  plumbing once agents register their ownership entries.
- Memory (Stage 21), approvals (Stage 22), tasks/scheduler (Stage 23–24), and
  outputs (Stage 25–27) will extend this skeleton rather than replace it.
