# ADR-095: Adaptive, Resumable Workflow Planning

**Status:** Accepted
**Date:** December 2026
**Related:** ADR-093 (cloud control room), ADR-094 (cloud browser reliability)

## Context

Build with AI planning uses serial model calls: an outline, then batches of
workflow steps. On a real prompt the outline and batch 1 succeeded, then batch
2 timed out three times after the model was asked for another 5–8 rich steps.
The retry path claimed it was using a smaller batch, but it resent the same
prompt, same 8,192-token budget, and same 90-second timeout. The server
provider timeout could also exceed Cloudflare's ~100-second edge window,
surfacing as HTTP 520–524 and a misleading "Managed AI took too long" error.

Increasing tokens or batch size alone makes timeout failures worse because
generation latency grows with output size. Planning needs smaller bounded
requests, real timeout-aware adaptation, aligned server deadlines, and a way
to continue from completed steps instead of discarding the whole plan.

## Decisions

### D1 — Adaptive batch sizing

- Batch requests start at 4 steps and stay within 2–5 steps per request.
- The batch planner allows up to 24 batches and 120 total steps; more batches
  replace oversized batches, preserving capacity without increasing per-request
  latency.
- A successful slow batch (>=30s) reduces the next batch by one step; a fast
  batch (<=12s) may increase toward the 5-step cap.
- On timeout, the next attempt genuinely reduces the step target, reduces the
  output-token budget (to 2–4k), and sends a timeout-specific compact response
  hint. Output tokens are increased only when the model reports
  `finish_reason=length`; truncation also reduces the step target.
- Progress messages report the actual target step count and retry reason.

### D2 — Server deadline below the edge limit

`llm-router` enforces an overall request budget (default 80s, optionally
`KERES_LLM_REQUEST_BUDGET_MS`) shared across provider attempts. Each attempt is
capped at 70s and reserves budget for failover. Provider timeout configuration
is propagated into attempts. When the budget is exhausted the server returns
`LLM_TIMEOUT`/504 instead of letting the edge produce 520–524.

### D3 — Resumable plan checkpoints

After the outline and after every successful batch, the desktop writes a local
JSON checkpoint under `<workspace data>/plan-checkpoints/<planId>.json`
(prompt/target fingerprint, outline, completed steps, warnings, batch index,
next batch size). Failed plans keep the checkpoint; the Build with AI failure
view offers **Continue planning** using the same planId, so completed batches
are reused. Successful plans delete the checkpoint; old checkpoints expire
after 7 days. Checkpoints store only local planning state, never provider keys.

### D4 — UI and contracts

Build with AI exposes Continue planning alongside Start over. The discovery
prompt in `opencode_input.txt` is the acceptance case: outline and all
subsequent batches must complete without repeated timeout errors, or resume
from the saved batch.

## Validation

- Rust unit tests cover checkpoint round-trip/mismatch, timeout classification,
  timeout retries reducing steps and tokens, and length cutoffs increasing
  tokens while reducing steps.
- Server tests cover provider timeout propagation, timeout failover, clean 504,
  and overall budget exhaustion.
- Frontend tests cover Continue planning reusing the failed planId.
- Server deployed staging/production with the aligned timeout budget; desktop
  rebuilt and installed to the launch binary path.
