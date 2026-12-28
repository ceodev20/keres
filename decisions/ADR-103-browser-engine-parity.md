# ADR-103 — Browser Engine Parity and Live Test Contract

**Status:** Accepted  
**Date:** 2026-12-28

## Context

Keres ships three browser engines: Chromium (CDP), Gecko/Firefox (BiDi), and
Camoufox (BiDi). Several tests and fixtures were Chromium-only or silently
passed when an engine was unavailable. This allowed workflow, watch, download,
script, and MCP behavior to drift between engines.

## Decision

1. Every real Keres browser test or acceptance scenario is defined once in an
   engine-neutral contract and executed on **Chromium, Gecko, and Camoufox**.
2. Chromium variants (system Chrome, Edge, Brave) remain the `Chromium` engine;
   they are covered by an additional Chromium variant smoke where relevant.
3. Capabilities are **parity-or-explicit-exception**. When an engine genuinely
   cannot support a capability, `automation/capabilities.rs` must declare it
   unsupported and the other engines must have a negative test asserting
   `CAPABILITY_UNSUPPORTED`.
4. Tests must never silently resolve `Automatic` to Chromium. They select an
   explicit `ProfileEngine` from `KERES_SMOKE_ENGINE` / the CI matrix.
5. A requested engine that cannot resolve is a hard test failure. CI runs one
   isolated job per engine to bound RAM and browser start-up cost.
6. The Compatibility & Detection Lab is the shared live harness. Its live gate
   fails on any skipped cell. Provider gates and workflow record→replay smoke
   run per engine against the same provisioned binaries.
7. Browser-facing unit tests use engine-parameterized fakes where a real engine
   is not required; live gates cover production adapters.
8. Documentation (`docs/engines/ENGINE_COMPATIBILITY.md`,
   `docs/COMPATIBILITY.md`) and the capability matrix must stay aligned with
   the tested matrix.

## Consequences

- Feature work cannot merge with Chromium-only live coverage unless the feature
  is declared engine-specific and negative-tested on the other engines.
- CI requires provisioned Chrome/Chromium, Firefox/Gecko, and Camoufox binaries.
  Camoufox is downloaded from its public release with digest verification.
- New engine-neutral workflow/MCP/watch tests are added to the shared harness
  and the CI matrix rather than private Chromium-only modules.
