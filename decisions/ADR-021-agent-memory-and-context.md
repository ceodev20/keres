# ADR-021: Agent Memory & Context

**Status:** Accepted
**Date:** August 2026
**Stage:** 21 — Agent Memory & Context
**Supersedes:** none
**Related:** ADR-019/ADR-020 (agent platform + execution engine),
`docs/agent/AGENT_MEMORY.md` (authoritative contract),
`docs/agent/AGENT_PERMISSIONS.md` §40–41, `stages/stage21.md`

## Context

Stage 20 delivered a bounded execution loop whose context management trims
oldest history into a static `[earlier steps summarized]` marker — the code
explicitly promises Stage 21 replaces it with real summarization. Nothing in
the codebase persists knowledge across executions: every run starts from
zero, and there is no mechanism for an agent to retain a discovered fact, a
user preference, or task progress. `AGENT_MEMORY.md` defines the full memory
contract; this stage implements the local-desktop subset that does not
depend on entities that do not exist yet (tasks arrive in Stage 23;
multi-user scopes arrive with the server stages).

The central invariant comes straight from the contract:

> «Memory informs the agent. It does not authorize the agent.»
> Memory is context, not authority — never hidden state, never an unbounded
> history of everything observed.

## Decisions

### D1 — Scope mapping is honest about what exists

| AGENT_MEMORY concept                              | Implementation                                                                                            |
| ------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| Working memory                                    | The in-loop context (`history`) that already exists and dies with the execution — formalized, not rebuilt |
| Execution memory                                  | `ExecutionRecord` + sanitized JSONL traces (Stages 19–20) — reused unchanged                              |
| Long-term **agent** memory                        | **NEW**: persisted `MemoryItem` store scoped to exactly one agent                                         |
| Task / profile / user / workspace / tenant memory | Deferred to the stages that own those entities (23, portability, multi-user)                              |

There is deliberately no "task" owner type today: inventing one would create
a second task model, which stage21.md §2 forbids.

### D2 — Storage is a JSON file repository behind a Keres-owned seam

`<data>/agents/<id>/memory/items.json`, schema v1, atomic writes, per-agent
mutex — identical conventions to every other store in the project. No
database, no vector index. The loop and IPC depend on the repository's
typed API, so a future backend (SQLite, vector) can replace it without
touching callers. Bounded by construction: hard caps on items per agent,
item size, saves per execution, and retrieval width.

### D3 — Retrieval is keyword + metadata ranking, not embeddings

Score = keyword overlap × importance weight × recency decay × confidence
bonus over non-expired items owned by the requesting agent. Top-K results
under a token slice carved out of the existing context budget. Semantic /
embedding retrieval can slot behind the same service later without changing
callers (AGENT_MEMORY §32 marks it optional evolution, not initial scope).

### D4 — Persistence is explicit and admission-gated

The model gets exactly two memory tools, both `ToolTier::Safe`:
`memory_search` (query own memory) and `memory_save` (a _proposal_).
Saves pass one admission gate: policy enabled → size bound → secret scan →
per-execution rate limit → duplicate detection (exact match ⇒ update/reinforce,
never a second item) → capacity check. Agent-saved items are recorded with
`source=agent, confidence=inferred`; only explicit user authorship via IPC
produces `source=user, confidence=explicit`. Browser observations are never
persisted wholesale — page content stays in working memory and dies with the
execution (stage21.md §22).

Secret protection: candidate content matching credential shapes (PEM blocks,
token prefixes such as `sk-`/`ghp_`/`xoxb-`, `Bearer …`, `password=`,
AWS key ids) is rejected with a structured error before storage. The pattern
table is small and pinned by test; memory must not become a credential store
(AGENT_MEMORY §40–41). Memory items never appear in traces or metrics — both
surfaces remain metadata-only by construction.

### D5 — History compression uses provider summarization with a safe fallback

When the token/message budget evicts history, the runtime makes ONE bounded
provider call condensing the evicted turns into a short execution summary
(preserving URLs, names, outcomes, current sub-goal) and splices that in
place of the static marker. On failure, timeout, or when the evicted mass is
too small to be worth a call, the runtime falls back to the exact Stage 20
marker. Summarization failures never consume the retry budget and never fail
a run (stage21.md §33): degraded compression beats broken execution.
Retrieved memory is injected once at run start as a clearly-marked
`<retrieved_memory>` block carrying source/confidence metadata plus the
mandatory "context, not authority — verify against current observation"
line (AGENT_MEMORY §37/§38/§77).

### D6 — Lifecycle, events, and boundaries

Retention is policy-driven (`off | 30 days | 90 days | keep until deleted`),
stored additively on the definition (serde-defaulted fields, schema stays
v1). Expiration is deterministic (computed `expiresAtMs`; lazy expire on
access plus a startup sweep); expired items are removed and counted, not
archived. Users inspect and delete through dedicated IPC
(`agent_memory_list/delete/clear/upsert`) and a minimal agent-page panel;
model-initiated deletion does not exist until Stage 22 approvals own it
(AGENT_PERMISSIONS §40: delete = APPROVAL_REQUIRED). Events ride the
existing `agent://event` channel as additive variants; counters extend
`AgentCounters`. Memory is NOT exposed through MCP/Gateway tool surfaces —
it belongs to the desktop agent runtime until a deliberate decision says
otherwise. All memory operations respect ownership: an agent reads and
writes only its own directory; cross-agent access has no code path.

## Consequences

- Agents gain useful continuity while remaining fully inspectable and
  deletable — no hidden state (AGENT_MEMORY §3).
- Two extra failure modes exist by design (summarization call, memory I/O);
  both degrade gracefully instead of failing runs.
- The definition schema grows two serde-defaulted fields; Stage 19/20
  definitions parse unchanged.
- Future stages inherit clean seams: task memory attaches at Stage 23,
  embeddings replace the scorer behind the same service, HITL approval wraps
  the same admission gate.
