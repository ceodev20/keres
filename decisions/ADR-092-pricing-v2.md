# ADR-092 — Pricing v2: Free / Plus / Pro, Service-Aware Credits, Always-On Slots

**Status:** Accepted (development)
**Date:** December 2026
**Supersedes:** ADR-038 D1/D4 price table; amends ADR-039, ADR-081, ADR-087, ADR-089
**Related:** `server/src/billing/rates.ts`, `server/src/billing/catalog.ts`,
`server/src/billing/free-ai.ts`, `server/supabase/migrations/0040_pricing_v2.sql`

## Context

The previous table (Free / Pro $29 / Agency $149) produced a 5× price cliff,
four drifting price surfaces, and two cloud meters. The compute cost anchor
(`$0.00025/s`) was ~45× the real Fly cost, so 10,000 credits lasted ~3.7 hours
and users perceived the product as overcharging.

## Decisions

### D1 — One ladder

- **Free $0:** 3 profiles, 2 devices, 1 workspace, 2,000 free AI credits/month
  (managed AI only), 10 managed app actions/month.
- **Plus $19:** unlimited profiles/devices, 5 workspaces, 10,000 credits/month,
  cloud + managed AI + app actions + Camoufox + sync.
- **Pro $49:** unlimited workspaces (fair use), 50,000 credits/month, one
  managed Always-On workspace included, client seats/RBAC.
- **Guest** is the signed-out local mode: 2 profiles, 1 install, BYO keys only.

### D2 — One wallet, service-aware rate card

One credit = $0.001 retail. Infrastructure carries 3×; pass-through services
carry 2×.

- Efficient 1 GB: 0.5 credits/min; Balanced 2 GB: 1/min; Power 4 GB: 2/min.
- Managed AI: 2× provider cost (DeepSeek Flash peak/off-peak, OpenRouter at its
  rate).
- Managed app action: 5 credits.
- Network: first 10 GB + fixed IP included; 40 credits/GB after.
- Remove the legacy `computeMinutesLimit` as a user-facing meter.

10,000 credits therefore represents ~166 hours of Balanced cloud, not ~3.7.

### D3 — Free AI is a restricted lot

Free AI lives in the same ledger as a lot with `restricted_to = 'ai'`, monthly
expiry, and a grant keyed by account + install + month. A new email on an
existing machine, or an existing account on a new machine, gets nothing. It
can never pay for compute or app actions.

### D4 — Always-On is a persistent workspace runner

- One persistent restart-always machine per Always-On workspace.
- One managed slot = one managed runner; Pro includes one, extras are $19/mo.
- BYO server uses the same runner/control plane, is free on Plus/Pro, and does
  not consume a managed slot.
- Watches require an Always-On runner. Idle watching and watch-triggered runs
  consume **zero compute credits**; only managed AI and Keres-carried egress
  are metered.

### D5 — Catalog and checkout are server-authoritative

`server/src/billing/catalog.ts` is the source of truth. Desktop mirrors it for
rendering. Plan SKUs are `plan_free`, `plan_plus`, `plan_pro`; the only add-on
is `addon_always_on`.

### D6 — Development reset is allowed

There are no production subscribers. Credit/billing test tables may be reset
and fresh accounts created. Production migrations remain additive; no
grandfathering work is required now. The production upgrade policy (prorated
upgrade, keep old plan lot until expiry) remains documented for launch.

## Consequences

- Pricing surfaces must render Free / Plus / Pro and the Guest strip.
- Free AI abuse is bounded by install + account + month, plus email hygiene,
  CAPTCHA, rate limits and monitoring.
- The ledger must prove `wallet = active lots`, `reserved = active holds`, and
  `wallet = signed ledger movements`; `CreditService::checkInvariants` exposes
  this, and the `v_org_credit_invariants` view remains the operator check.
- BYO/BYOK usage must be recorded at zero credits so receipts stay complete.
