# ADR-047: Agent Step and Shared Replay AI Context

**Status:** Accepted  
**Date:** October 2026  
**Related:** `src/lib/humanFlow.ts`, `src/components/HumanRecorder.tsx`, `src-tauri/src/human/playback.rs`, `src-tauri/src/human/script.rs`, ADR-037, ADR-043

## Context

The recorder exposed two adjacent, similarly named tools: **AI decides** (a
model runs every replay) and **Script** (AI writes a deterministic Rhai recipe
once, then replay is free). Users could not tell why both existed. Script
generation itself also uses an AI provider, which made the distinction even
less clear.

At the same time, Conditions branch actions refused AI steps at replay. If the
Agent-step choice is offered inside Conditions, that refusal would make the UI
lie.

## Decisions

### D1 — One user-facing Agent step

`Add` owns manual, deterministic tools. A new **Agent step** sits beside it and
opens one chooser:

- **Script** — AI writes the script once and proves it against live values;
  verify and replay are local and free.
- **AI decides** — the model runs on every replay, with page/service/file tools.

The same Agent step is available in Conditions actions. `script` and `ai`
remain distinct `HumanStepKind`s internally for compatibility; they are hidden
from the manual pickers.

### D2 — One AI execution path

Top-level AI steps and branch AI steps call the same `run_ai_step`. A
`ReplayEnv` carries stable dependencies (automation, sessions, AI, Composio,
storage, profile, options); a short-lived `ReplayState` lends mutable run state
(variables, page, tabs, usage, fixes, promotion captures, job ledger).

This avoids growing `run_branch_actions` with a second AI implementation and
keeps usage accounting, provider fallback, output distribution, and audit
records consistent.

### D3 — Placement policy

`StepPlace` makes the differences explicit:

- AI `goto_step` is allowed only at the top level.
- Promotion capture ("Save actions as steps") happens only for top-level AI.
- Branch AI cannot jump; it is a value producer, so a failed AI branch stops
  the parent Conditions step instead of silently continuing.
- Existing branch interaction steps remain best-effort.
- Branch AI does not feed promotion because conditional actions are not a
  proven linear plan.

### D4 — Script numeric and PDF compatibility

Script cells arrive as strings. The primitive surface now provides
`to_number`, `to_float(text)`, `to_int(text)`, `parse_number`, `number_or`,
`is_number`, `ceil`, `round_to`, `sort_rows_numeric`, and `first_rows`.
Common string aliases (`to_upper`, `to_lower`) are registered instead of
being listed but missing.

`write_pdf(path, title, lines)` writes a real, sandboxed, text-only PDF using
the existing `lopdf` graph entry. It uses the built-in Courier font and
transliterates the Naira sign to `NGN`; Unicode font embedding is a separate
feature. The guide teaches conversion before arithmetic and `write_pdf` for
reports.

## Consequences

- Existing recordings keep replaying; no schema migration.
- Script and AI remain different runtime contracts, but there is one place to
  choose and one AI runner.
- Conditions gain real AI support without a second agent loop.
- Script-generated reports can rank numerically and write PDF without tokens at
  replay.
- `SCRIPT_PRIMITIVES_VERSION` moves to 5; the change is additive.
