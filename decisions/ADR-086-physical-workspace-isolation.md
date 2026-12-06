# ADR-086 — Physical Workspace Isolation

**Status:** Accepted  
**Date:** December 2026

## Context

Workspaces were logical server boundaries, but every local profile, task, recording, workflow, agent, file, and backup lived in one app-data root. Switching workspaces changed only cloud requests, so local data could leak between tenants.

## Decision

Local user data is physically nested under:

```text
<app-data>/workspaces/<workspace-id>/
├── profiles/
├── agents/
├── tasks/
├── recordings/
├── human_recordings/
├── workflows/
├── ai_files/
├── config/
├── enterprise/
├── backups/
└── extracts/
```

The app root keeps only shared state:

- workspace catalog (`workspaces.json`)
- auth/device state
- runtimes and sidecar
- cache, logs, temp, updates
- MCP/gateway endpoint files
- notifications

`StoragePaths` exposes both the global root (`app_data_dir`) and the active workspace root (`workspace_dir`). Existing stores continue to use `profiles_dir`, `tasks_dir`, etc.; those fields now point inside the active workspace.

## Migration

- Legacy top-level workspace directories move once into `workspaces/<active>/`.
- A marker (`workspaces/.layout-v1`) makes the migration idempotent.
- Existing data starts in `ws_default`.
- The first explicit switch away from `ws_default` carries that data into the selected workspace if the destination is empty. Later switches are isolated.
- Global auth/runtime/endpoint state never moves.

## Switching

Workspace-scoped managers are grouped into a `WorkspaceCore`. A `WorkspaceRegistry` keeps loaded cores and switches the active `Arc<WorkspaceCore>` in-process. Global services (auth, engines, runtime, sessions, automation, updates, sidecar, notifications) remain stable, so browser sessions and running attempts survive. Only the active workspace's local scheduler is enabled; running attempts continue. MCP and the automation gateway resolve the active core on every tool call.

## Consequences

- Profile/task/file/backup isolation is filesystem-enforced.
- Existing tests that use `from_base` keep their semantics; `from_workspace` adds the nesting.
- Workspace switching preserves running browsers; the desktop webview reloads its state but the process does not restart.
- Runner images and CLI invocations resolve the same workspace layout, so cloud bundles remain compatible.
