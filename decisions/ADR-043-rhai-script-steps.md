# ADR-043: AI-Authored Rhai Recipes as Recording Steps

**Status:** Accepted
**Date:** October 2026
**Product approval:** Owner directive — "AI generates a Rhai script for what users ask, usable in recording steps, to prevent token usage during replay."
**Related:** `src-tauri/src/human/script.rs`, `recording.rs` (`HumanStepKind::Script`), `playback.rs` (Script arm), `transform.rs` (ValueTransform precedent), AGENTS.md §§22, 26, 28

## Context

Repeat extraction flows ("scrape 50 products into a CSV") had two replay
shapes: chains of single-op Transform steps (verbose, brittle) or an `Ai`
intercept per item (model cost on every replay — the `ai_fix_budget`
machinery exists precisely because model-at-replay is expensive and
flaky). The goal: pay the model once at authoring, pay nothing at replay.

## Decisions

### D1 — Rhai as control layer, Rust as primitives ("kitchen vs recipe")

New dependencies, §26 justification each:

- **`rhai 1.26`** (MIT): the recipe language. Small (~1MB), no-std
  compatible, actively maintained, designed for exactly this embedding
  ("thin dynamic wrapper over Rust"). Alternatives rejected: Lua (C FFI
  through mlua — heavier sandbox review), embedded JS (boa/quickjs —
  larger, faster-moving targets).
- **`scraper 0.27`** (MIT/Apache): real HTML parsing for `parse_html` /
  `extract_text` / `extract_table`. The browser DOM stays the live path;
  scripts parse *saved* HTML offline.
- **`chrono 0.4`** (MIT/Apache): `current_time` / `format_date`.
- **`regex 1.13`** (MIT/Apache): match/replace/extract with per-call
  compile and capped inputs.

`rand`, `csv`, `sha2`, `serde_json`, `ureq` were already dependencies —
no new surface there.

### D2 — 29-primitive surface, grown from demand, never a stdlib

Files (5, workspace-sandboxed) · Data (5) · Regex (3) · Random (4,
seeded) · CSV family (3, Rust-side escaping) · HTTP (2, http(s) only,
timeout + byte cap + 5-call ceiling) · System (2) · Keres (3:
`log`, `fail`, `send_to_composio`-via-injected-sender). Rhai natives
cover strings/numbers — duplicated nothing. Rejected: `exec`/shell,
`sleep` (belongs to Wait steps), PUT/DELETE (escape hatch on real
demand). `send_to_composio` is a seam: wired at authoring (AppState
owns the integration), honest error at replay until the manager is
threaded through `execute_step` callers.

### D3 — Scripts inherit recording authority; budgets, not prompts

No per-primitive permission dialogs: the workspace resolver makes
escape structural, and a replay that stops to ask is not a replay
(Transform/Loop steps already run silent). Safety is: primitive
boundaries + engine budgets (500k ops, 32 call levels, size caps,
`eval`/`import` disabled, print routed to logs) + the authoring gate.
External effects (`http_*`, `send_to_composio`) are approved once at
authoring, audit-logged always (IDs only, §§22/28).

### D4 — Authoring gate: verified-or-it-doesn't-ship

`verify_script` runs the candidate against live inputs; with an
`expected` value it accepts only byte-equal reproduction (the
Transform-step rule). The UI's Verify button stores the output hash on
the step; editing the source invalidates the proof and blocks adding
until re-verified. `SCRIPT_PRIMITIVES_VERSION` pins the surface — a
bump marks existing scripts for re-verification instead of silently
changing what their source means.

### D5 — Determinism contract

Same source + seed + inputs = same output. Seeds are stable per step
position (salt + seq), so replays reproduce exactly; `random_*` streams
restart per execution. `current_time` and unbounded HTTP are inherently
time-dependent — scripts using them verify by success, not byte-equality.

### D6 — Recipe idiom: Rhai strings mutate (verified against rhai 1.26)

`trim` / `replace` / `make_upper` / `make_lower` take `&mut` and return
unit — there is no string `to_upper()`. Recipes copy-then-mutate (`let
clean = raw; clean.replace("$", ""); clean.trim();`). The editor
starter, module docs, and engine tests all teach this form; AI guidance
for script authoring must too, or every first draft fails with
"Function not found".

## Consequences

- Replay of scripted flows works with providers unreachable (the token
  proof test).
- Hostile scripts (infinite loop, huge allocation, traversal, `import`,
  non-http schemes) die inside the engine with named codes; replay
  pauses honestly via the existing healing ladder.
- Promote-pass script *synthesis* (AI proposing scripts mid-promote) is
  explicitly out of scope — the engine + gate land first, synthesis
  follows on evidence of demand.
