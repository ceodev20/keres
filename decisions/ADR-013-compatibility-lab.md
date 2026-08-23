# ADR-013 — Compatibility & Detection Lab

**Status:** Accepted
**Date:** August 2026
**Stage:** 13 (`stages/stage13.md`)
**Depends on:** ADR-005 (engine architecture), ADR-006/ADR-007 (fork strategy and
variant policy), ADR-010 (Automation API)

---

## Context

Stages 4–12 built the browser platform out of interacting parts: engines,
profiles, fingerprint generation, network, sessions, automation, MCP, and the
Playwright gateway. Any change in one can silently change observable browser
behavior in another (an engine update shifts WebGL output; a pref change moves
locale; a BiDi fix alters automation signals). Before Stage 13 there was no
unified way to measure that behavior, compare it against accepted baselines,
and detect regressions before release.

The governing principle is fixed in `stages/STAGES.md` §13:

> «Testing measures observable behavior and consistency. Keres does not promise
> universal invisibility or guaranteed bypass of third-party detection systems.»

## Decision

### 1. The lab is test-only infrastructure, never a runtime subsystem

`src-tauri/src/lab/` is compiled only for tests (`#![cfg(test)]`, the
`live_automation.rs` precedent). It consumes Stages 4–12 contracts through the
same seams everything else uses — `RuntimeProvider::spawn`, `session_for`,
`AutomationBackend::evaluate`, the honest capability matrices — and nothing in
the runtime depends on it. The shipped binary contains no lab code.

### 2. Five statuses, not a boolean

Checks produce `Pass | Fail | Warning | Unsupported | ExpectedDifference`. The
two extra statuses carry the honesty model:

- `Unsupported`: the engine's capability matrix does not claim this surface;
  values are recorded for baselines but never judged.
- `ExpectedDifference`: documented engine reality that must not be counted as a
  bug (stock Gecko forcing `navigator.webdriver=true` under BiDi per ADR-007;
  Camoufox being unable to disclose automation at all).

### 3. Assertion strength is driven by each engine's own capability matrix

`Supported` cells are hard assertions (a mismatch FAILs); `Partial`/
`VersionDependent` cells warn at Low severity; `Unsupported` cells record only.
This keeps the matrices as single source of truth: upgrading an engine claim
automatically upgrades what the lab enforces, and over-claiming is caught here.

### 4. Deterministic identities from fixed seeds

Lab profiles come from the production generator with fixed seeds and pinned
timestamps. Behavior changes across runs are therefore real regressions, never
re-rolled identities. The lab never touches production profiles; every runtime
is a throwaway scratch spawn (`provider.spawn` + `cleanup`).

### 5. Baselines diff values, not just statuses

Baseline records are versioned JSON per `(suite, engine)` storing observed
values. Diff rules classify: Pass→Fail (High, or Critical for isolation/
security), Pass→Warning (Low), same-status value drift (Medium for config-
derived identity surfaces, Low elsewhere), missing/removed checks (Low).
There is deliberately **no composite score** — reports state what changed,
where, why (vision §43).

### 6. Profile isolation is the release gate

A cross-profile cookie leak is CRITICAL and BLOCKS the release gate
(`GateDecision::Blocked`). Any other Fail requires review; clean runs pass.
The gate is computed by `LabReport::compute_gate` from check severities alone.

### 7. Camoufox conformance is measured, not claimed

The identity suite verifies, in-page, that the values delivered via
`CAMOU_CONFIG` (screen, locale, timezone, platform, hardware concurrency,
media counts, WebGL vendor/renderer) are exactly what a launched Camoufox
reports. The same suite on stock Gecko produces the EXPECTED_DIFFERENCE
catalog instead of failures. The live run doubles as the formal evidence for
the pending `engines/gecko/camoufox/README.md` §6 stock-BiDi validation gate.

### 8. External research is opt-in and digest-only

The detection research harness runs behind `KERES_TEST_RESEARCH=1` with URLs
from `KERES_TEST_RESEARCH_URLS`, recording status, timing, byte length, and a
SHA-256 digest — never response bodies. Local fixtures remain the source of
truth for correctness; observations inform regression analysis and never gate
releases (AGENTS §21/§22).

## Consequences

- Engine/runtime/fingerprint changes become measurable before release:
  implement → measure → compare → investigate → baseline (stage13.md §74).
- Live gates stay developer-run env flags (`KERES_TEST_LAB=1`); hermetic lab
  logic joins default CI without launching browsers.
- Baseline files are machine-local artifacts unless explicitly shared; CI
  compares against committed baselines when a release pipeline adopts them.
- New surfaces (WebRTC behavior, service workers, permissions policies) slot
  into the matrix as new probes/suites without architectural change.

## Alternatives considered

- **Runtime diagnostics API + UI first**: rejected; measurement must exist
  before user-facing diagnostics make sense (Stage 14 consumes this later).
- **Third-party scanner sites as the core harness**: rejected; their behavior
  changes without notice and cannot gate releases (vision §46).
- **Separate lab crate/binary**: rejected for now; a cfg(test) module keeps
  zero packaging overhead while the lab matures, with extraction possible if
  it grows beyond developer tooling.
