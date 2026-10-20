# ADR-027 — Three-Tier Rerun + Provider-Only Reasoning

- **Status:** Accepted
- **Date:** 2026-09
- **Related:** ADR-025 (recording + playback), ADR-026 (replay compiler), ADR-023 (Keres Local sidecar — retired), ADR-022 (permissions + HITL), ADR-020 (execution engine)
- **Source:** `opencode_input.txt` three-tier blueprint + agents-sdk effective-use review

## Context

Recorded tasks broke on dynamic sites (positional `nth-of-type` selectors,
literal value replay, no scoped repair — the run aborted honestly instead of
healing). Agent setup added friction (a built-in local model with its own
quality curve beside cloud providers; a wizard that exposed too many knobs).
The hand-rolled ReAct loop (~6k LOC) owned reasoning, orchestration, guardrails,
and repair in one place.

## Decision

1. **Three-tier rerun is the only rerun path.**
   - Tier 1 — Fast replay: compiled blueprint, ~0 tokens (existing
     recording/playback + compiler, hardened).
   - Tier 2 — Blueprint repair: one failed step goes to a _scoped_ repair
     call (`agent::repair` policy: ≤2 attempts, 200 tokens, 15 s, sanitized
     selector, fail-closed on `Ask`, `RECOVERY_STARTED/COMPLETED` trace).
     Page excerpts are secret-redacted and injection-screened
     (`agent::guardrails`).
   - Tier 3 — Full re-explore: a fresh bounded agent run under the same
     permission engine (unchanged authority).
2. **Blueprint IR v2.** Snapshot collector and `css_path_expression`
   prefer semantic hooks (`#id`, `[data-testid]`, `[aria-label]`, `[name]`)
   over positional chains. `RefSelector` carries `locator_kind`
   (semantic/css/positional); identity re-derivation scores candidates and
   prefers semantic live matches. Recording schema v3, compiled schema v5;
   v1/v2/v4 load or recompile.
3. **Provider-only reasoning.** `KeresLocal` is retired for new agents
   (variant kept for parsing legacy definitions; IPC refuses new bindings
   with a redirect to cloud/self-hosted providers). Rationale: one
   LLM-quality surface, fewer setup branches, lower support cost. The
   sidecar module stays dormant for existing installs; no new UI.
4. **agents-sdk, Rust-native.** No second runtime. SDK patterns are ported
   as pure Rust: specialist phases in the system prompt
   (NAVIGATE → INTERACT → VERIFY → FINISH), guardrail screens, bounded
   session compaction (unchanged), trace export (unchanged funnel). A future
   TS-sidecar Runner remains possible but is _not_ introduced here.
5. **Choose-don't-configure.** Wizard keeps `browse_and_interact` +
   `balanced` defaults and auto-selects the first connected provider; new
   goal templates (incl. the emailnator → nairaland registration flow) seed
   name + preset + first goal. Replay stays one click.

## Consequences

- Rerun success rate is the acceptance metric (eval harness +
  `Tier1 hit % / Tier2 rescue % / tokens-per-rerun`).
- Recording v3 / compiled v5 artifacts regenerate automatically; old
  artifacts keep working.
- `USER_SELECTABLE` shrinks 16 → 15; tests pin the retired-provider refusal.
- Security invariants unchanged: Rust permission engine is the authority;
  repair suggestions are untrusted input; no secrets in prompts/traces/audit.
