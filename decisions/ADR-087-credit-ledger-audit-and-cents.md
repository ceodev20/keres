# ADR-087 - Credit Ledger Audit, Manual Billing, and Cents Display

**Status:** Accepted
**Date:** December 2026
**Related:** ADR-080, ADR-081

## Context

The credit wallet could be changed without a complete, queryable audit trail.
Manual cloud-browser sessions were metered but never debited. Refund lots
violated the schema, and admin top-up/reconcile actions were not attributed to
an operator. Users also perceived integer credit debits (for example 215) as
disproportionate even when the equivalent retail value was 21.5 cents.

## Decision

1. Keep integer credits as the authoritative ledger unit.
2. Display user-facing balances and run costs in cents/dollars:
   `1 credit = $0.001`; 215 credits = 21.5c; 5 credits = 0.5c.
3. Complete the ledger audit fields: lot, provider reference, balance after,
   actor, reason, hold/job/session, provider cost, retail cost, pricing version,
   and request ID.
4. Add admin read endpoints and a Credit Ledger tab covering global invariants,
   per-org lots/holds/ledger, cloud jobs/sessions/usage, and provider/retail
   reconciliation.
5. Audit every financial admin mutation with actor, reason, idempotency key,
   before/after values, and resulting ledger identifiers. Audit failure blocks
   the mutation when the backend is configured.
6. Manual browser sessions reserve at creation, settle connected time on close
   or expiry, and release never-connected sessions.
7. Managed Cloud is ephemeral-only in production via `CLOUD_EPHEMERAL_ONLY=1`.
   No new Fly Volumes are created. Persisted user state lives in R2 bundles and
   Cloud Files.
8. Do not destroy existing legacy volume data automatically. Existing volumes
   are drained or explicitly confirmed disposable before provider cleanup.

## Consequences

- Operators can prove wallet, lot, hold, ledger, usage, and run continuity.
- Historical balances remain explainable through append-only adjustments.
- Users see a meaningful money equivalent while accounting remains exact.
- Cold-start compute is absorbed for manual sessions rather than surprising the
  user with an extra charge.
- Legacy volume cleanup remains an explicit, auditable operation.
