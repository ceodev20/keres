# ADR-083 — Workspace Availability and Pause Policy

**Status:** Accepted — partially implemented (Stage 32H)
**Date:** November 2026
**Related:** ADR-079, ADR-060

## Context

Agencies need to pause a client workspace without deleting data or stopping
their own access. Two different pauses exist and must not be conflated:
client-portal access and automated execution. Scheduled automation inside a
pause must not spend credits or silently duplicate work on resume.

## Decision

1. **Workspace availability is a first-class setting**, stored in
   `workspaces.settings.availability`:
   ```json
   {
     "mode": "always | scheduled | paused",
     "timezone": "IANA",
     "windows": [{ "days": [1, 2, 3, 4, 5], "startMinute": 1080, "endMinute": 480 }],
     "pauseClientAccess": false,
     "pauseExecution": false,
     "pausedUntilMs": 0,
     "reason": ""
   }
   ```
2. **Two independent switches.** Client access and execution can be paused
   separately. Agency owners/administrators always retain management access.
3. **Enforcement is server-side**, not UI-only:
   - client seat session resolution rejects data routes with `423` while
     client access is paused;
   - execution pause must gate scheduler wakes and run-now (scheduler guard is
     the remaining implementation step);
   - `/v1/client/me` still reports the paused state so the client sees a clean
     message and resume time.
4. **Scheduled occurrences inside a pause are skipped and recorded as
   missed** with reason `workspace_paused`. No credits are charged. Resuming
   does not replay missed runs.
5. **Manual pause** uses `mode: "paused"` with `pausedUntilMs` (`0` = until
   explicitly resumed). Every pause/resume is audited.
6. **No second scheduler.** Availability is evaluated by the existing
   schedule/run paths.

## Consequences

- Agencies can freeze a client portal for billing or off-hours without
  touching automation.
- Clients see a clear status instead of an error or a dead screen.
- Cost and side-effect surprises on resume are eliminated.

## Implementation

- Client data routes enforce client-access pause with `423`; `/v1/client/me`
  still reports the pause.
- `CloudService` receives an execution gate from the Worker. Scheduler wakes
  and `run-now` return `CLOUD_WORKSPACE_PAUSED`; scheduled occurrences inside
  a pause are recorded as `missed` and no credits are charged.
- Manual pause/resume and availability updates are audited.

## Remaining work

- UI affordance in the desktop/PWA admin surfaces.
- Per-workspace scheduled-window preview in the client console.
