# ADR-046 — Keres SDK naming and management surface

**Status:** Accepted
**Date:** October 2026
**Related:** ADR-012, ADR-045

## Context

The published clients were named `@keres/playwright` / `keres-playwright`, which
confused users into thinking they were stock Playwright. Keres also needs a
client surface for runtime management (profiles, sessions, workflows), not only
browser automation.

## Decision

1. Rename the Keres-native clients to `@keres/sdk` (npm) and `keres-sdk` (PyPI).
2. Keep the old package names as deprecated shims that re-export the new SDK.
3. Extend the Keres Automation Gateway with management methods (`profile.*`,
   `sessions.*`, `workflows.*`) so the SDK can drive profiles and workflows
   without shelling out to the CLI.
4. Full Playwright API compatibility remains available through the Playwright
   protocol server (stock `playwright` clients); the SDK is the convenient,
   Keres-flavoured surface plus management APIs.
5. All management calls remain local-first and permission-gated by the gateway
   access preset.

## Consequences

- Existing scripts keep working via shims with deprecation warnings.
- SDK exposes both automation and management APIs through one connection.
- Gateway protocol gains additive methods; old clients remain compatible.
