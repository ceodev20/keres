# Stage 21 — Agent Memory & Context

**Status:** In progress (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 21 — Agent Memory & Context)
**Companion docs:** `docs/agent/AGENT_MEMORY.md` (authoritative contract),
`docs/agent/AGENT_PERMISSIONS.md` §40–41, `api/AGENT_API.md`,
`decisions/ADR-020-agent-execution-engine.md` (prior),
`decisions/ADR-021-agent-memory-and-context.md` (new), `docs/MEMORY.md`

> **Positioning guard (AGENTS.md §4):** unchanged. Memory is infrastructure
> beside the execution engine — it never becomes the product identity and
> never turns Keres into "an AI that remembers everything".

## Objective

Give agents **controlled, agent-scoped long-term memory** on top of the
Stage 20 engine: explicit persistence through an admission gate, keyword +
metadata retrieval, context injection under a token budget, provider-based
history summarization replacing the Stage 20 placeholder marker, policy-
driven retention with deterministic expiration, first-class deletion,
inspection APIs, and a minimal UI panel.

Central principle (stage vision §40):

> «An agent should remember only what it is allowed and intended to
> remember, and retrieve only what is relevant to the work it is doing.»

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Compression | **Provider summarization** of evicted history — one bounded attempt, falls back to the static `[earlier steps summarized]` marker on failure; never consumes retry budget, never fails a run (§33) |
| Retrieval | **Keyword + metadata ranking** (overlap × importance × recency decay × confidence bonus). No embeddings/vector DB this stage; the service seam keeps them replaceable (§27) |
| Storage | **JSON file repo** `<data>/agents/<id>/memory/items.json`, schema v1, atomic writes, per-agent mutex. No SQLite/vector DB (§27) |
| Model tools | **`memory_search` + `memory_save`**, both `ToolTier::Safe`, admission-gated. No model-facing delete (`APPROVAL_REQUIRED` = Stage 22 per AGENT_PERMISSIONS §40); users delete via IPC/UI |
| UI | **Minimal memory panel** on the agent page: item list (content/source/kind/expires), delete one, clear all, disabled-state copy |

## Memory Model — as-built mapping (no duplicate architecture)

| AGENT_MEMORY.md concept | Stage 21 implementation |
| --- | --- |
| Working memory | In-loop `history` (goal + observations + recent tool results) — **exists** since Stage 19, dies with the execution; formalized in docs only |
| Execution memory | `ExecutionRecord` + sanitized JSONL traces (Stages 19–20) — reused unchanged |
| Long-term agent memory | **NEW**: persisted `MemoryItem` store scoped to one agent |
| Task memory | **Deferred to Stage 23** — no task entity exists yet; inventing a key now would create a second task model (vision §2) |
| Profile / user / workspace / tenant memory | Deferred to portability / multi-user stages |

## Phases

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | ADR-021 | Done |
| B | `agent/memory.rs`: model, repository, admission gate, scorer, expiration | |
| C | Loop integration: injection, memory tools via `LoopIo`, summarizing compaction | |
| D | Events, counters, error codes, IPC commands, wiring | |
| E | Frontend: types/service/store, wizard choice, agent-page memory panel | |
| F | Hermetic suites (repo + FakeIo loop + cross-execution E2E), live-gate extension, gates | |
| G | Docs closure | |

### Implementation record (2026-08)

- **Phase A:** `decisions/ADR-021-agent-memory-and-context.md` records D1–D6
  (honest scope mapping with task memory deferred to Stage 23; JSON repo
  behind a Keres-owned seam; keyword+metadata retrieval; admission-gated
  persistence with a secret-shape deny list; provider summarization with
  static-marker fallback; lifecycle/boundaries incl. no MCP/Gateway surface).
- **Phase B:** `agent/memory/` — `model.rs` (MemoryItem schema v1,
  MemoryPolicy/RetentionPreset on the definition via serde-defaulted fields
  so Stage 19/20 definitions parse unchanged, admission gate ordering
  cheap→secrets→rate→duplicate-reinforce→capacity, pinned secret-pattern
  table, tokenizer + scorer with recency half-life), `repo.rs` (atomic-write
  items.json, per-agent mutex map shared by workers + IPC, deterministic
  lazy expiry that rewrites on sweep, structural ownership, loud corruption),
  `mod.rs` (ranked `<retrieved_memory>` renderer bounded to its own token
  slice; memory tool name constants).
- **Phase C:** runtime integration — retrieval runs once at execution start
  against the goal and degrades to empty on failure; `memory_search` /
  `memory_save` are Safe-tier control-plane tools intercepted inside
  `invoke_tool` before any browser dependency (they work even with a dead
  session); `enforce_history_budget` now condenses large evictions through
  ONE bounded provider call (`SUMMARY_TIMEOUT_CEILING_SECS = 30`, declined
  when <2000 evicted chars or zero seconds remain) and falls back verbatim
  to `[earlier steps summarized]`; summarization never touches the retry
  budget. Traces gained a metadata-only `targetId` field for memory ids.
- **Phase D:** additive `AgentEvent::{MemorySaved, MemoryDenied,
  MemoryDeleted, MemoryCleared}` riding `agent://event` (content never on
  the wire); `AgentCounters` += memoryWrites/memoryReads/memoryDeletes/
  memoryDenied/historySummaries; six new AGENT-category error codes; IPC
  `agent_memory_list/add/delete/clear` (mutations enterprise-guarded);
  startup expiry sweep wired in `build_agents`.
- **Phase E:** types/service/store extensions (scoped `memoryByAgent`
  cache, event-driven refresh, activity-feed descriptions), wizard Review
  step memory choice (toggle + retention preset), agent-page `MemoryCard`
  (item list with kind/source/confidence/expiry, add explicit note, delete
  one, confirm-guarded "Forget all", disabled-state copy). Fixed en route:
  the first note was unaddable at zero items.
- **Phase F:** hermetic suites — model (admission/secrets/scoring/ranking/
  policy serde), repository (CRUD/isolation/torn+corrupt/expiry/duplicates/
  concurrency), renderer bounds, FakeIo loop tests (injection on/off, save
  result in history, summary used/fallback/small-skip/deadline-skip),
  metrics counters, definition round-trip. Live gate
  `agent_memory_persists_across_executions_over_real_chromium` proves §36:
  exec 1 saves over real Chromium, exec 2 retrieves it (store bump + read
  counter + exactly-one-item), browser cleaned up both times.
- **Phase G gates:** fmt clean; clippy `-D warnings` green after derive-
  Default/too-many-arguments/redundant-closure fixes; **1017 Rust hermetic**
  (+41 vs Stage 20's 976) — one unrelated lab-fixture loopback abort flake
  (os 10053, documented Stage 16 precedent) passed on isolated rerun;
  frontend chain lint/typecheck/format/test/build green (**193 TS**).
- **Docs closure:** ADR-021; AGENT_MEMORY.md → Partially Implemented v1.1;
  AGENT_RUNTIME.md status line; ERROR_HANDLING.md §2a memory codes;
  api/AGENT_API.md memory section + events + counters;
  STORAGE_ARCHITECTURE.md tree; SECURITY.md §17; this record; MEMORY.md.

## Exit criteria (vision §39 → verification)

- Working memory operates during executions — existing loop history,
  documented mapping.
- Long-term memory persists across executions **only when explicitly saved**
  and retrieved only when relevant (cross-execution hermetic E2E + live
  gate).
- Ownership enforced — every item pinned to its agent directory; no code
  path reaches another agent's store (isolation tests).
- Context budgets enforced with memory inside them (FakeIo budget tests).
- Provider summarization works with safe fallback (unit tests both paths).
- Retention presets compute deterministic expiry; lazy + startup sweep
  remove expired items (injectable-clock tests).
- Deletion is first-class for users (IPC + UI); model cannot delete.
- Inspection supported through APIs and the minimal panel.
- Secrets rejected at admission (pinned pattern-table tests); memory never
  enters traces/metrics/events payloads beyond ids and counts.
- Memory failures degrade safely: disabled/denied/full/corrupt all produce
  structured results or continue-without-memory, never broken runs.
- No second agent/execution/permission/task architecture introduced.

## Explicit non-goals

Task-scoped memory (23) · model-initiated forgetting / approvals (22) ·
embeddings & vector index · workspace/user/org scopes · promotion/demotion
flows · memory tools over MCP/Gateway · archive states (expired = deleted) ·
CLI/PWA surfaces · cloud sync · encryption beyond platform conventions
(honest note in SECURITY.md).

---
_Historical vision document replaced 2026-08 by this phased plan
(stage13/14 pattern). The original 40-section text remains the contract of
record via `docs/agent/AGENT_MEMORY.md`._
