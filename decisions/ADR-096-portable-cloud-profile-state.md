# ADR-096 — Ephemeral Cloud compute with encrypted portable profile state

## Decision

Managed Cloud stays ephemeral-only (ADR-080). Interactive sessions require an
escrow-encrypted profile bundle, explicitly acknowledge profile-state save
success/failure before machine retirement, and carry engine-neutral logical
login state (`portable-state/<profile>.json`, cookies + available origin
storage) inside that encrypted bundle. Black-screen readiness is proven by a
mapped window plus non-black painted-window sampling, not just process start.

## Consequences

- Cloud changes survive machine destruction and can be restored on another OS
  even when raw Chromium cookies are OS-bound (DPAPI).
- Close can take up to the Fly grace window; the UI shows saving/saved/failed
  instead of pretending save happened.
- Session state is observable via `state_status`/`state_error`; runner failures
  are surfaced without leaking cookies or credentials.
- Origin storage is best-effort where the browser protocol only applies storage
  to a matching page origin; cookies are the required portable login state.
