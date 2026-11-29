# ADR-039: Free-Trial Taste-Then-Pay for Integrations (amends ADR-038 D2/D3)

**Status:** Accepted
**Date:** October 2026
**Amends:** ADR-038 D2/D3 (integrations leg only — Koofr and Camoufox unchanged)
**Amended by:** ADR-062 (Koofr removed; no Koofr gate remains)
**Related:** ADR-038, `src/lib/pricing.ts`, `docs/PRODUCT.md` §18

## Context

ADR-038 put Composio integrations behind Pro at _connect_ time: Free users
could see the catalog but never touch it. That charges for access before the
user has felt value — people pay to keep something they already love, not to
unlock a door. Without cloud execution as a Pro anchor, integrations are the
most magnetic surface in the product; walling them off starves the top of
the funnel that sells Pro.

## Decisions

### D1 — Connects are free; runs are metered (10/month)

Free users connect any service (key, OAuth, key-form) with no paywall. Each
tool _execution_ consumes one trial run: 10 per calendar month (local
month bucket, `YYYY-MM`), then `ENTITLEMENT_REQUIRED` naming the quota.
Reads (status, test, list, catalog) are never metered.

### D2 — Grandfathering is enrollment-shaped, not state-shaped

Pre-existing setups (saved key, no trial doc) never enroll and never count —
unlimited forever, no take-backs. The first connect under the trial regime
creates the trial doc; from then on the meter applies. Disconnecting or
clearing keys does NOT reset the meter (the doc survives credential wipes);
a new calendar month does. Rationale: quota is per-machine-month; wiping
credentials to earn fresh runs would cost the user their whole setup for 10
runs — a fair trade, not an exploit.

### D3 — Key-first error precedence

`execute` resolves the key before the gate, so a keyless setup hears "not
connected" (with the Settings path) instead of "needs Pro", and a call that
fails before executing never burns a run.

### D4 — The meter is visible; exhaustion fires the existing moment

The Settings card shows the live meter (`X of 10 free runs left — resets
{Month}`), an invite before enrollment, and an inline Upgrade button at
zero. Exhaustion reuses the single upgrade moment (ADR-038 D4) — no new
paywall UI. The pricing table row becomes `10 runs/mo | Unlimited`.

## Consequences

- `AuthStore` gains `trial.json` (`{schema_version, month, used}`); absent
  file = never metered. `AuthManager` gains `integrations_trial_enroll`,
  `integrations_run_allowed`, `integrations_trial_status`; `ComposioManager`
  gains nothing except the reordered gate (single seam preserved — IPC,
  recorder, CLI, MCP all meter uniformly).
- New IPC: `integrations_trial` (local reads only).
- Koofr sync and Camoufox keep ADR-038 connect-time gates (no trial there —
  sync has no per-use value unit worth metering, and hardening is install-once).
- Explicitly deferred: trial for other surfaces, server-side accounting,
  Team tier.
