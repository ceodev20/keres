# ADR-074: Canonical Workflows and Outcome-First Task Studio

**Status:** Accepted, implemented (optional raw-Rhai eject deferred)
**Date:** November 2026
**Related:** ADR-024 (tasks), ADR-025/026 (recordings/replay), ADR-037 (compiled
workflows), ADR-043/049 (Rhai and proof), ADR-070 (Developer Mode), ADR-073
(unified authoring)

## Context

ADR-073 established one timeline for recording, AI authoring, Smart steps, and
AI steps, but the persisted artifacts remained split:

- `HumanRecording` (`hrec_*`) with native playback,
- `TaskRecording` (`rec_*`) with compiled playback,
- `TaskDefinition` requiring an agent/goal and referencing a recording, with
  `LOCAL_REPLAY_AGENT_ID` as a sentinel,
- MCP/gateway endpoints already named `workflows.*` but backed by recordings.

Authoring surfaces therefore have to know which recording type they hold, and
non-technical users still read the product as a macro recorder because the
first action is "Record".

## Decisions

### D1 — `WorkflowDefinition` is the canonical authoring artifact

The workflow describes **what** a task does. It reuses the existing
`HumanStep` JSON as its step node; native actions, conditions, Smart steps
(verified Rhai), and AI steps keep their existing semantics. No second step
schema and no second execution engine are introduced.

```jsonc
{
  "schemaVersion": 1,
  "workflowId": "wf_* | hrec_* | rec_*",
  "revision": 1,
  "name": "...",
  "goal": "...",
  "source": { "kind": "human|agent|template|import", "legacyRecordingId": "..." },
  "steps": [ /* HumanStep JSON */ ],
  "settings": { "aiFixBudget": 5 },
  "requirements": { "engine": "chromium" },
  "defaultProfileId": "profile_*",
  "warnings": []
}
```

A task owns **when/where/for whom** (schedule, profile binding, delivery,
permissions); the workflow owns **what**. Agents are optional executors, not
workflow owners.

### D2 — Migrated workflows keep their legacy ids

Human/agent recordings retain `hrec_*`/`rec_*` ids when canonicalized; new
workflows use `wf_*`. This keeps existing tasks, cloud bundles, MCP
`recordingId` callers, PWA catalogs, and older clients working. The original
source is recorded in `source.legacyRecordingId`.

### D3 — Dual-read, explicit write

`workflow_list` and `workflow_get` merge canonical files with unconverted
legacy recordings. `workflow_save` writes canonical files only. The legacy
stores stay untouched. `workflow_migrate` backfills with a dry-run and is
idempotent. `workflow_ensure` canonicalizes one recording when an existing
authoring flow saves it.

### D4 — Existing playback stays authoritative

Canonical workflows execute through the existing native playback loop. Agent
recordings (`rec_*`) stay on compiled playback for full fidelity. Migrated
human workflows keep `hrec_*` and now use the canonical copy when one exists.
No JSON→Rhai rewrite.

### D5 — Task Studio is outcome-first

The primary authoring surface is **Create a task** with an outcome prompt and
**Ask Keres** first. Capture is a secondary tool ("Capture steps", "Capturing")
and build-manual uses the same draft. The primary navigation label is **Tasks**.
Task Studio routes work automatically:

1. native action/condition,
2. Smart step for deterministic data/text/file/page logic,
3. AI step for judgment,
4. App step for external actions (later phase).

Rhai remains invisible by default; source and proof live under Details /
Developer Mode. "Make this run free" is a Task Studio v1 action for provable
AI-step conversions.

## Implementation status

Implemented in this slice:

- `workflows/model.rs`, `store.rs`, `convert.rs`, `migrate.rs`:
  canonical model, `<data>/workflows/<id>/workflow.json` + revisions,
  human/agent conversion, dry-run idempotent migration.
- IPC: `workflow_list/get/save/delete/migrate/ensure`, registered without
  removing legacy commands.
- Execution bridge: `wf_*` and canonicalized `hrec_*` workflow tasks replay
  through the existing native loop; `rec_*` stays compiled.
- Describe now canonicalizes the recording it saves (best-effort, honest toast
  on failure).
- `TaskDefinition` schema v4 adds optional `workflowId`/`workflowRevision` and
  `ExecutionTarget::Workflow`; validation lets workflow tasks omit an agent and
  goal, and preflight skips agent lookup. The dispatcher prefers
  `workflowId`, then `recordingId`, then the agent. `LOCAL_REPLAY_AGENT_ID`
  remains a compatibility owner but is no longer required for workflow tasks.
- Task Studio start screen at `/create`, Tasks navigation, Home entry, one
  "New task" action on the Tasks page; "Record a workflow" is no longer a
  primary action.
- Task Studio draft Finish: a captured draft shows a grouped timeline
  (consecutive actions collapse; Smart/AI steps stay standalone), Try it
  replay, name, schedule, and Create task. Creating saves the canonical
  workflow and a `workflow` task.
- Intent-based step router: “Do something on the page” returns to capture,
  “Clean or transform data” generates and proves a Smart step, and “Let Keres
  decide” adds an explicit AI step. Users do not choose Rhai vs AI directly.
- “Make this run free” on AI steps attempts a proved Smart-step replacement;
  failure is reported honestly and the AI step stays.
- In-page capture pill: capture injects a Shadow-DOM pill (“Keres · Capturing”)
  with Add step, Pause/Resume, and Done. Its clicks are excluded from capture;
  commands drain back to Keres and stay in sync. The pill is re-installed on
  stop/start and on stale tabs (the old early-return path was fixed), updates
  its step count from Keres, and is removed on stop.
- Capture setup: the profile/browser is chosen inside a Start capture modal opened by Capture, not on the Create Task start screen. Pill buttons use stable IDs and an open Shadow DOM; a capture-phase wrapper handler was removed after it blocked every click.
- Task page: AI providers live in Settings; Tasks / Schedules / Captured are separate; a Continue draft card is shown when a draft exists.
- Task Studio capture mode: Capture/Build opens the profile browser and keeps
  Task Studio as the editor. A capture-only HumanRecorder engine runs hidden;
  the pill controls capture; the Task Studio grouped timeline updates live.
  The old floating recorder remains only as an advanced fallback.
- Explicit App step (`kind: "app"`): configuration lives in step meta
  (`toolSlug`, JSON `arguments`, optional connected account, destructive
  allowance, output variable). The main replay loop resolves variables and
  dispatches through the existing Composio manager with no model calls.
  Task Studio’s Add step exposes “Use an app”; branches refuse App steps
  honestly because they lack the connector manager.
- Revision history: canonical saves write immutable revisions; the recordings
  list exposes History with revision preview and copy-forward restore.
- Tests: 14 Rust workflow tests, facade tests, Task Studio/start/nav/Describe
  updates.

Still phased:

- “Eject to raw Rhai” (optional advanced export).

## Non-goals

- Replacing native playback with generated Rhai.
- A new execution runtime.
- Rewriting legacy recordings in place.
- Removing legacy ids/fields before cloud/PWA/CLI compatibility is proven.
- Exposing Rhai or selectors on the default surface.

### Capture lifecycle update (Nov 2026)

- Step ids in the editor are presentation ids; every IPC boundary normalizes `seq` to contiguous `1..n`, including nested then-do actions. This prevents u32 deserialization failures on Try/Create.
- Capture setup owns an optional Start URL. A fresh capture navigates there before recording and adds a Navigate step first; an existing draft is not silently reordered.
- Link clicks stay Click steps. The element locator is the dynamic placeholder; href/target/modifiers are metadata, not a frozen navigation target. URL changes without a click add a clearly marked navigation fallback.
- Tabs are reconciled from `session://event` with the 700 ms page poll as fallback: TabOpen for new browser tabs, TabClose on close, active-tab follow, and previous-tab fallback when the active tab closes. Click-opened tabs are correlated to avoid duplicate TabOpen steps. Browser-internal blank pages cannot host the pill until they load a normal page.
- Pill Done queues finish, disables itself, reports Saved, and removes the overlay. Task Studio keeps only a slim capture status; the duplicate profile/card controls are removed.