# WORKFLOW_API.md

**Status:** Implemented foundation (ADR-074)
**Stability:** Additive; legacy recording commands remain supported
**Channel:** Tauri IPC (`invoke`)

---

## 1. Scope

Canonical workflows are the authoritative description of **what** a task does.
They reuse the recorder's `HumanStep` JSON, so native actions, conditions,
Smart steps (verified Rhai), and AI steps keep their existing replay semantics.

Legacy `human_recording_*` and `recording_*` commands still work. Listing and
loading merge legacy recordings so the migration can be incremental.

Layout:

```text
<data>/workflows/<id>/workflow.json
<data>/workflows/<id>/revisions/<revision>.json
```

Migrated human/agent recordings keep their `hrec_*` / `rec_*` ids; new
workflows use `wf_*`.

---

## 2. Commands

| Command                 | Args                     | Returns                   | Notes                                                      |
| ----------------------- | ------------------------ | ------------------------- | ---------------------------------------------------------- |
| `workflow_list`         | —                        | `WorkflowDefinition[]`    | Canonical + unconverted legacy, newest first               |
| `workflow_get`          | `workflowId`             | `WorkflowDefinition`      | Canonical first, then legacy                               |
| `workflow_save`         | `workflow`               | `WorkflowDefinition`      | Normalizes ids/timestamps/sequences, writes canonical      |
| `workflow_delete`       | `workflowId`             | `boolean`                 | Deletes only the canonical copy; legacy stays              |
| `workflow_ensure`       | `recordingId`            | `WorkflowDefinition`      | Canonicalizes one legacy recording on first use            |
| `workflow_revisions`    | `workflowId`             | `number[]`                | Revision numbers, newest first                             |
| `workflow_get_revision` | `workflowId`, `revision` | `WorkflowDefinition`      | Loads an immutable revision                                |
| `workflow_migrate`      | `dryRun?: boolean`       | `WorkflowMigrationReport` | Dry-run by default; idempotent; never overwrites canonical |

---

## 3. WorkflowDefinition

```jsonc
{
  "schemaVersion": 1,
  "workflowId": "wf_...",          // migrated: hrec_* / rec_*
  "revision": 1,
  "name": "Download newest invoice",
  "goal": "Every Monday, download the newest invoice and email it.",
  "source": {
    "kind": "human" | "agent" | "template" | "import",
    "legacyRecordingId": "hrec_...",
    "agentId": null,
    "sourceExecutionId": null
  },
  "steps": [ /* existing HumanStep JSON */ ],
  "variables": [],
  "settings": { "aiFixBudget": 5 },
  "requirements": { "engine": "chromium" },
  "defaultProfileId": "profile_...",
  "warnings": [],
  "createdAtMs": 0,
  "updatedAtMs": 0
}
```

`steps` is the existing recorder step model. This endpoint does not introduce
a second step schema.

---

## 4. MigrationReport

```jsonc
{
  "dryRun": true,
  "humanCreated": 0,
  "agentCreated": 0,
  "existing": 0,
  "failed": [{ "source": "agent", "id": "rec_...", "error": "..." }],
}
```

`workflow_migrate` is idempotent. Existing canonical ids are counted as
`existing`, never overwritten.

---

## 5. Execution bridge

During the migration window:

- `wf_*` tasks replay through the existing native human playback loop.
- Canonicalized `hrec_*` tasks use the canonical copy when present.
- `rec_*` agent recordings stay on compiled playback for full fidelity.

No new playback engine is introduced.

---

## 6. Task references

Tasks now support `workflowId`/`workflowRevision` with
`executionTarget: "workflow"`. Validation allows workflow tasks to omit an
agent and goal; preflight skips the agent lookup. `LOCAL_REPLAY_AGENT_ID`
remains accepted as a compatibility owner. Dispatch prefers `workflowId`, then
`recordingId`, then agent execution.

## 7. Not yet implemented

- “Eject to raw Rhai” (optional advanced export; ADR-073 D4).

## 8. App steps

An explicit App step is `kind: "app"` with config in `meta`:

```jsonc
{
  "toolSlug": "SLACK_SEND_MESSAGE",
  "arguments": "{\"channel\":\"#ops\",\"text\":\"{{summary}}\"}",
  "connectedAccountId": "ca_...",
  "allowDestructive": "true",
  "outputVariable": "send_receipt",
}
```

Replay resolves variables in the JSON string leaves, dispatches through the
existing Composio manager, and stores the receipt preview in the output
variable. No model is called.
