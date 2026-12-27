# ADR-100: MCP Workflow Authoring, Capture, and Task Parity

**Status:** Accepted
**Date:** December 2026
**Related:** ADR-011 (native MCP), ADR-024 (tasks), ADR-025/026 (recordings/replay), ADR-043/049 (Rhai proof), ADR-073/074 (unified authoring), ADR-088 (watch triggers), `src-tauri/src/workflows/authoring_service/`, `src-tauri/src/workflows/authority.rs`, `src-tauri/src/mcp/authoring_tools.rs`

## Context

MCP exposed browser control plus legacy `workflow_list/get/replay`, while the desktop UI could plan workflows, capture browser sessions with an in-page pill, compose/build steps in Task Studio, verify Rhai scripts, try drafts, save canonical revisions, and create/schedule/watch tasks. External agents therefore had to find workarounds instead of using Keres' own authoring surfaces.

## Decisions

### D1 — One shared WorkflowAuthoringService

`WorkflowAuthoring` (one per workspace) owns drafts, capture bindings, step proof, workflow publication, task/schedule/watch creation, workspace file staging, planning jobs and promotion. Desktop IPC and MCP both call it; there is no second workflow model or playback engine. Existing `WorkflowDefinition`, `HumanStep`, playback, task and watch managers remain authoritative.

### D2 — Backend-owned drafts visible to Task Studio

Drafts persist at `<workspace>/workflows/drafts/<draft_id>.json` with owner/client label, modes used, revision, authority, capture binding and proof metadata. One Tauri event channel `workflow-authoring://event` carries `draft_updated`, `capture_started`, `capture_state`, `capture_step`, `capture_stopped` and `focus_requested`, so the desktop Task Studio/recorder hydrate the same draft and render the existing in-page pill. MCP capture operations and UI edits share the draft with optimistic revisions; pausing/stopping from the pill updates the capture binding so operations during a pause are not recorded.

### D3 — Authoring grant, separate from browser presets

`McpSettings.workflow_authoring` is a user toggle (Settings → AI access → "Let agents create and edit workflows and tasks"), default **off**. Read-only `workflow_capabilities` remains discoverable. When enabled, the existing MCP preset still caps step capabilities through `WorkflowAuthority`; `Observe only` cannot author, `Browse & interact` gets standard native/pure-transform steps, `Fully automate` adds uploads, scripts, AI/app/notify, file mutation and deletion.

### D4 — Server-owned proof before add

`workflow_draft_add_step` / `update_step` / `apply_patch` / `workflow_create` prove before mutating:

- `Script` → existing dry-run `verify_script` gate; verified hash/source version stored.
- Browser native steps → execute once against the bound MCP-owned session/page (live proof) unless captured from an already-successful MCP operation (`captured_live`).
- `Ai`/`App`/`Notify`/`SetVariable`/`Transform` → static/declaration proof (`declared`), never faked as verified.
- Clients cannot supply proof metadata: it is stripped and stored in `HumanStep.meta["authoringProof"]`.
- Failed proof leaves the draft unchanged. `workflow_draft_verify` / `try` provide whole-draft proof and diagnostics.

### D5 — Workflow authority envelope

MCP-authored workflows and tasks carry `WorkflowAuthority` (source/client/preset, allowed profiles, external-effect/script/upload/evaluate/AI flags, bounds). Enforced during authoring and step proof, checked by playback (`PlaybackRunOptions.authority`) before each step, and enforced by the scheduled task runner (step capability, AI and profile checks, plus MCP `workflow_replay` with `allowKeresAi`). UI/legacy workflows have no restricted envelope and keep full local-user authority.

### D6 — Capture with pill and Task Studio parity

`workflow_capture_start` ensures the profile/browser, creates/reuses an MCP-owned `ApiClient` session/page, optionally navigates the start URL (recording it), creates a draft and binding, and emits `capture_started`. MCP operations are recorded into the draft via `AutomationManager::capture_mcp_op` → `WorkflowAuthoring::record_capture_op`; tab events via the session event bus. The UI opens Task Studio capture mode bound to that draft/session/page and injects the existing pill; agent-driven capture suppresses DOM event capture so MCP operations are the single source of truth. `pause/resume/stop/status` are exposed as tools; explicit capture sessions are separate from legacy `McpCapture` auto-save.

### D7 — Task, schedule, watch and workspace files parity

MCP can create/activate/run/cancel/pause/resume/rearm/duplicate/delete tasks, configure schedules (same `ScheduleRequest` shape), configure/arm/test watches, analyze pages via the WatchManager outline, and read/write/mkdir/delete files inside `ai_files` with existing sandbox bounds. Task creation uses local replay owner unless an agent is supplied; workflow authority/profile checks apply.

### D8 — Jobs, idempotency and compatibility

Long-running Build-with-AI planning is a pollable `AuthoringJob` (`workflow_job_status/wait/cancel`). Mutating tools accept `idempotencyKey` cached per workspace/connection for 10 minutes. Existing MCP tools/schemas remain; `workflow_list/get` prefer canonical workflows (with legacy fallback); new authoring tools are filtered out of `tools/list` when the grant is off and rejected with `MCP_PERMISSION_DENIED`.

## Consequences

- An MCP agent can plan, capture, compose, combine modes, verify steps, save revisions, inspect results, and manage tasks/schedules/watches through the same authoring surface humans use; users see live drafts/capture/pill in Task Studio.
- Capability bypass and proof spoofing are structurally blocked; secrets stay redacted in saved workflow reads; workspace files remain sandboxed.
- New dependencies: none.
- Deferred: MCP resources/prompts, full AI-step replay with provider budget caps, delivery UI parity, cloud/account/billing parity.
