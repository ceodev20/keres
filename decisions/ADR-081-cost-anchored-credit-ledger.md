# ADR-081 — Cost-Anchored Credit Ledger

**Status:** Accepted — implementation pending (Stage 32E)
**Date:** November 2026
**Related:** ADR-060, ADR-069, ADR-081

## Context

Managed browser automation costs money continuously: compute seconds, LLM
tokens, and tool calls. A flat subscription is unsafe against runaway runs;
pure pay-as-you-go is hard for agencies to resell. Credits must be anchored to
real cost, not guessed per task.

## Decision

1. **Measure raw usage in micro-USD:** compute seconds, uncached/cached input
   tokens, output tokens, tool calls. Meter on the control plane only; the
   runner never computes its own bill.
2. **Credits are a display transform:** `1 credit = $0.001 retail`,
   `credits = ceil(raw_usd × markup × 1000)` with markup 2.5–3×.
3. **Wallet belongs to the organization.** Optional per-workspace budget caps.
4. **Append-only ledger** with holds:
   - pre-flight `balance >= minimum`, place a soft hold;
   - settle on terminal with one debit and a breakdown
     (`compute`, `llm`, `tools`);
   - release holds; never allow a negative balance.
5. **Idempotency:** one settlement per run/job; retries reuse the ledger key.
6. **BYOK** skips LLM/tool debits and still charges compute minutes.
7. **Stop at zero:** pause the run gracefully unless a BYOK fallback exists.

## Consequences

- Agency pricing can be base + workspaces + credits without changing the
  runtime.
- Transparent per-client receipts are possible.
- Billing correctness depends on the control-plane proxy/receipts being the
  sole source of usage events.

## Implementation

- Migration `0023`: `keres_credit_wallets`, `keres_credit_holds`,
  `keres_credit_ledger` (unique idempotency key).
- `server/src/billing/credits.ts`: unit rates, 3× markup, cost math, holds,
  release, settle, top-up, and summary; memory + Supabase stores.
- `CloudService` reserves before `run-now`/scheduled runs and settles measured
  compute on report, cancel, and timeout when `CLOUD_CREDITS_ENFORCED=1`.
  Ledger double-settlement is prevented by the run id.
- Balances never go negative; settlement is clamped to the available balance.

## Remaining work

- LLM/tool usage receipts from the managed proxy (router is implemented).
- Top-up/packs HTTP surface and operator reconciliation report.
- Per-workspace budget caps in the admin UI.
