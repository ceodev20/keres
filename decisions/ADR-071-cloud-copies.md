# ADR-071: Cloud Copies and Schedule Handoff

**Status:** Accepted
**Date:** November 2026
**Related:** ADR-060 (managed cloud execution), ADR-070 (Developer Mode)
**Amends:** ADR-060's "a task is moved to cloud" workflow (presentation + copy semantics)

## Context

Moving a task to the cloud rewrote `execution_target` in place. The desktop
lost its scheduled runs, the UI's "Run in cloud" could leave a task
cloud-targeted after a failed start (so nothing ran anywhere), and deleting the
cloud task deleted the only copy. Users asked for a copy, not a move.

Server identity is derived from the task id (catalog key, deterministic
schedule id, occurrence ids), so a cloud copy must have its own id.

## Decisions

### D1 — A cloud copy is a real task

- Copying creates a new `TaskDefinition` with a new id, named `"<name> (Cloud)"`.
- `cloudCopyOf` records the desktop origin id (optional field, schema v3).
- The copy is READY immediately.
- The source surface decides what travels:
  - **Tasks → Copy to cloud** drops the schedule; the copy is a Cloud task
    (one-off runs / PWA schedules).
  - **Schedules → Copy to cloud** keeps the schedule; the copy is a Cloud
    schedule only. It is excluded from the cloud task catalog and the Cloud
    tasks list, so the two surfaces never duplicate.
- The desktop original is never mutated.

### D2 — One copy per task

The UI disables "Copy to cloud" when a copy already exists and offers the
Cloud page instead. The service is idempotent: an existing copy is returned.

### D3 — Schedules arrive unstarted

A copied schedule is registered on the server and immediately paused, so it
appears under Cloud → Unstarted schedules. **The local schedule is switched
off** at the same time, so the same work never runs twice. Re-enabling the
local schedule is one click and remains a user choice.

### D4 — Start is explicit and never mutates the desktop

Cloud "Start" mirrors the PWA exactly: `resume` the server schedule, then
`cloud_run_now`. It queues a job (visible in Cloud queues and the PWA) and does
not touch the original. It works from the server schedule id, so it does not
depend on the local copy still existing.

### D5 — Delete removes only the cloud copy

`POST /v1/cloud/tasks/:taskId/delete` removes that task's schedules, cancels
its active jobs, deletes terminal jobs, and removes the catalog row. The
desktop then deletes the local copy. The original stays.

Legacy cloud tasks created before this ADR (no `cloudCopyOf`) are treated as
the only copy: delete first creates a desktop duplicate (recording tasks keep
their recording target) and only then removes the cloud task.

### D6 — Queues are runs, schedules are schedules

- **Cloud schedules** holds every server schedule with Start (paused), Pause
  (active), Run now, and Delete.
- **Cloud queues** lists jobs only. Cancel/Delete act on the run; deleting a
  run never deletes the schedule, so it can be started again.
- No Update button: the server is authoritative and Start/Run now use the
  current definition.

## Consequences

- `TASK_SCHEMA_VERSION` 3; older files load with `cloudCopyOf = None`.
- `task_duplicate` accepts an optional target and returns the copy.
- New IPC `cloud_task_delete`; new server route and service method.
- Cloud pages list copies; PWA schedule creation works unchanged (catalog).
- Tests: Rust model/duplicate, server delete isolation, frontend copy/delete
  flows, PWA catalog.
