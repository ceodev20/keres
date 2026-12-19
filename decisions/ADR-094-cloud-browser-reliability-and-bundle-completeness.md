# ADR-094: Interactive Cloud Browser Reliability, Instant Close, and Bundle Completeness

**Status:** Accepted
**Date:** December 2026
**Related:** ADR-060 (cloud runtime), ADR-071 (cloud copies), ADR-080 (ephemeral runs)

## Context

Cloud browser sessions could connect to noVNC and show an empty screen, while
the close button appeared dead. The interactive runner reported no startup
progress or failure reason, launched profiles with the profile's stored
`headless` flag, and killed the browser after the default 30-second startup
timeout. On close, the control plane waited up to 60 seconds for profile state
sync before responding, so both desktop and PWA clients blocked. Cloud bundles
also omitted `workflows/`, causing `WORKFLOW_NOT_FOUND` for workflow-backed
tasks. Build with AI still gated Managed AI to Pro even though pricing v2 gives
Free/Plus/Pro included AI credits.

## Decisions

### D1 — Cloud browser sessions are always headed

`ProfileManager::launch_headed` overrides saved profile headless metadata for
interactive cloud sessions. The runner sets a 90-second interactive startup
timeout (`KERES_INTERACTIVE_STARTUP_TIMEOUT_MS`) for Chromium, Gecko, and
Camoufox instead of the 30-second default.

### D2 — Runner reports startup phases and failures

`keres_cloud_sessions` stores `phase`, `error_code`, and `error_message`
(migration `0044_cloud_session_progress.sql`). The runner reports phases
(`booting`, `bundle_installed`, `browser_starting`, `browser_ready`,
`vnc_starting`, `ready`, `failed`) via `/v1/cloud/runner/sessions/:id/phase`.
Desktop and PWA poll the existing heartbeat/status endpoint while connecting
and show the actual failure instead of an indefinite black screen. The
heartbeat public session includes phase and safe error fields.

### D3 — Close is immediate; cleanup is deferred

`closeRemoteLogin` marks the session closed, records usage, and returns
immediately. Ephemeral stop, bounded state-sync wait, and retirement run in the
background through Worker `waitUntil` (or are awaited directly in tests/without
a context). Desktop and PWA close their UI/navigate immediately and send a
best-effort close request. Desktop pull waits briefly for the cloud bundle to
change before applying state.

### D4 — Cloud bundles include workflows

`workflows/` is part of both full and profile cloud bundles and the install
map. Desktop cloud run/retry paths refresh the profile bundle and task catalog
before queueing, and workflow saves trigger a best-effort background bundle
refresh so PWA-triggered runs see edits.

### D5 — Managed AI uses plan credits for eligible plans

Build with AI no longer requires `plan === "pro"`. Any signed-in account uses
Managed AI with its plan credits (Free includes 2,000 AI credits/month);
signed-out users still need to sign in. The modal copy states that plan AI
credits are used, and BYO provider readiness remains separate.

## Validation

- Server: 25 files / 221 tests, including instant close via `waitUntil` and
  session phase heartbeat status.
- Frontend: targeted Build with AI and Cloud tests; root/web/server typechecks;
  UI text check; ESLint 0 errors.
- Rust: `cargo check --lib`, cloud bundle workflow round-trip test code, debug
  desktop binary built.
- Live: Testing Profile on the production runner reported `ready` and a
  noVNC WebSocket returned `RFB 003.008`; close returned in about 1 second.
