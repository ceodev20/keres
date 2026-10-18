# ADR-037: Unified Compiled Workflows — Provenance, Intelligence Steps, Autonomy

**Status:** Accepted
**Date:** September 2026
**Stage:** Recording/playback hardening (follows Stage 25)
**Supersedes:** none
**Related:** ADR-022 (permissions/HITL), ADR-024 (task system), ADR-026
(replay compiler), ADR-027 (Blueprint IR v2), ADR-029 (scheduler), ADR-030
(Composio), `docs/architecture/AUTOMATION_ARCHITECTURE.md`,
`docs/agent/HUMAN_IN_THE_LOOP.md` SS2-4, `docs/output/NOTIFICATION_ARCHITECTURE.md`

## Context

Keres has two parallel record-and-replay systems: agent tool-call
recordings (`agent/recording.rs`, schema v3) compiled to `CompiledTask` IR
(`agent/compiler.rs`, schema v5) with LLM-free replay, and human recordings
(`human/recording.rs`, schema v2) replayed by `human/playback.rs`. Both save
tokens on re-runs, but three gaps block general web-automation reuse:

1. **No value provenance.** The compiler tracks page-produced values
   (`FlowEdge`), but cannot distinguish user-provided literals (from the goal
   text) from model-invented values (hallucinated usernames, passwords).
   Invented values replay as stale literals — wrong and sometimes colliding.
2. **All-or-nothing intelligence.** Compiled replays are fully deterministic
   or fall back to a full agent loop. Steps needing judgment (clean/structure
   fetched data, generate meaningful text) have no middle representation.
3. **HITL blocks by default.** Approval pauses hold automation hostage;
   users want automation that runs, with human input opt-in and reports
   delivered to chosen channels (Keres built-in + Composio Gmail/Slack).

## Decisions

### D1 — One compile target: `CompiledTask` v6 (JSON IR, interpreted, never generated code)

Rejected: generating per-task Rust via cargo-script. Generated code would
bypass the Tool Router + Permission Engine (security regression), require a
user-machine toolchain, add compile latency, and gain nothing — the savings
come from not calling the model, not from native speed. `CompiledTask`
gains `source: agent_run | human_recording` + source id; human `HumanStep`
kinds lower onto existing IR concepts (click/fill/navigate → deterministic,
Extract → query, `Ai` → intelligence, `If` → condition branch).
`human/playback.rs` remains the legacy runner until the unified runner
reaches parity.

### D2 — Provenance tags on every string argument leaf (record/compile time, pure)

- In goal text (exact/case-insensitive) → `user_provided`: replay verbatim;
  a re-run started with a different goal value substitutes the new one.
- Matches a query-step result → `page_produced`: existing `FlowEdge` live
  re-read, unchanged.
- Neither → `model_invented` + semantic role (username, password, free text…).

### D3 — Replay policy per provenance (regenerate-when-safe default)

- `user_provided` → literal (or new goal value).
- `page_produced` → live substitution via edges.
- `model_invented` → role default: regenerable roles (password, random
  handle) re-run the observed generation _strategy_ via deterministic
  generators (zero tokens); meaningful roles (names, bios, message text) →
  one scoped, temperature-low, token-capped model call whose output is
  schema-checked against the recorded result shape; stable-identity values
  (site-known username) → deliberate literal reuse, flagged.
- Save-screen review (skippable): user pins become `user_provided`; skipped
  → role defaults. Per-step "Always/Never ask AI" pins survive recompiles.
- Unresolvable invented value → escalate to a full agent run from that step,
  audited as `invented_value_unresolved`. Invented credentials get secret
  treatment (redacted, local-only).

### D4 — Intelligence steps as value producers

`intelligence` joins `deterministic | query` as a compiled step tag.
Intelligence nodes may produce values consumed downstream (e.g. cleaned rows
→ `composio_execute` args) via the same substitution mechanism keyed on the
recorded value. Scoped-call failure (validation, double error, no provider)
→ full-agent escalation for the remainder, audited as
`scoped_ai_failed → escalated`.

### D5 — Composio replay rules

- `composio_list_tools` (planning-time discovery) is dropped by the
  compiler; the recorded `tool_slug` is pinned and re-validated at replay.
  Disconnected toolkit → fail closed ("reconnect …"), never silent success.
- `composio_execute` replays carry the execution idempotency key
  (`execution_id + action_id`); no double-append on retry/overlap.

### D6 — Global autonomy preset (global-only), HITL never default

One setting, three presets — **Automatic** (default) / Supervised / Ask on
everything. The preset changes prompting, never permissions: disabling HITL
converts `ASK` → auto-deny + audit + notify, never → `ALLOW`. The Permission
Engine is unaware of the setting. In Automatic mode nothing pauses; denied
items are bundled into the run report ("done X, skipped Y needing input").

### D7 — Notification routing: Keres default + Composio channels

Keres built-in (desktop + in-app feed, incl. the Activity rail "Needs you"
section) is always on. Connected Composio services (Gmail, Slack) appear as
one-toggle delivery options for run reports and (in Supervised mode)
approval requests. Fills the Stage 25-deferred "notification-connector
delivery of approvals" item.

## Consequences

- Schema bump to `COMPILED_SCHEMA_VERSION` v6; v5 artifacts auto-recompile
  (v4→v5 precedent). Recording schemas unchanged (provenance is derived at
  compile time from goal text + query results already stored).
- Scheduler prefers compiled artifacts for recurring tasks (the
  `recording.rs` design goal: "fed to the scheduler as a runnable unit").
- Run history records tokens spent per replay — the measurable proof.
- Local-first preserved: no new dependencies, no cloud, no toolchain.
- Docs to update on implementation: `AUTOMATION_ARCHITECTURE.md` §17,
  `TASK_ARCHITECTURE.md` (scheduler prefers compiled), `HUMAN_IN_THE_LOOP.md`
  (preset), `NOTIFICATION_ARCHITECTURE.md` (channel routing).
