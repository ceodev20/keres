# ADR-101 — Workspace-Only Agent Files, Local Watches, and PWA Alerts

**Status:** Accepted  
**Date:** December 2026  
**Related:** ADR-022, ADR-100, `docs/SECURITY.md`, `docs/PROTOCOL*`

## Context

Installed v0.1.4 could hang on `browser_open` when MCP captured the new session,
and agent/workflow/MCP file operations still accepted or resolved paths outside
the active workspace on several paths. Users also need imported OS files to be
usable by agents and workflows without giving those agents broad host access.

## Decision

1. **One workspace sandbox.** `agent::workspace::{resolve_sandboxed,
resolve_existing_file, validate_relative}` is the single resolver for agent,
   workflow replay, MCP, and Files IPC. Absolute paths, `..`, ADS, control
   characters, reserved names, symlinks, junctions, and reparse escapes are
   refused. Legacy absolute paths are accepted only when already inside the
   active workspace.
2. **Explicit OS import.** The Files UI and OS picker are the trust boundary.
   `human_files_import_plan` / `human_files_import_apply` expose a review step
   (conflicts: keep both, replace, skip), reject links/junctions, and enforce
   bounded file/depth/size limits before copying into the workspace.
   MCP/workflow/script tools never receive host paths.
3. **No OS clipboard over MCP.** Clipboard tools are not exposed in MCP and
   MCP/workflow authority never grants clipboard access. Playback conditions,
   tab URLs, app arguments, recursive branch steps, and direct clipboard steps
   all honor the same authority ceiling.
4. **Local watch execution.** Watches run locally while Keres is open and
   recover after restart. A watch owns its task session, so an active
   non-user MCP session for the same profile is reported as
   `WATCH_SESSION_CONFLICT`; callers close the MCP session before `watch_arm`.
   Watched navigation is restored after a task run.
5. **PWA-only alerts.** Default agent/watch notification instructions use the
   local Keres PWA/in-app feed. No external push/email delivery is required for
   the core monitor workflow, and no private-network blocking is added because
   local model providers must remain reachable.
6. **Downloads stay in the workspace.** Browser downloads are routed to
   `<workspace>/Downloads`; MCP exposes `browser_downloads` and
   `browser_wait_for_download` without host paths or secret contents, and
   document/image readers use the same sandbox.

## Consequences

- Agents must ask the user to import OS files through Files before upload/read.
- MCP clipboard-dependent workflows require local UI authority or a separate
  reviewed feature; MCP clients get an explicit permission error.
- Watch and MCP session lifecycles are mutually exclusive per profile, with a
  structured conflict error instead of a stuck lock.
- Browser download and document flows remain local-first and inspectable.
