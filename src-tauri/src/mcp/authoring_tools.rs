//! ADR-100 MCP tools for workflow authoring, capture, tasks, schedules,
//! watches and workspace files. Every handler is a thin adapter that forwards
//! to `ToolBackend::authoring_call` (the shared WorkflowAuthoring service).

use serde_json::{json, Value};

use crate::mcp::preset::ToolTier;
use crate::mcp::protocol::ToolCallResult;
use crate::mcp::registry::{ToolContext, ToolDef, ToolError};

macro_rules! authoring_handler {
    ($name:ident, $method:literal) => {
        fn $name(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
            let mut params = args;
            if let Some(object) = params.as_object_mut() {
                object.insert("_connectionId".to_string(), json!(ctx.connection_id));
                object.insert("_clientLabel".to_string(), json!(ctx.client_label));
                object.insert("_preset".to_string(), json!(ctx.preset.as_str()));
            }
            let result = ctx
                .backend
                .authoring_call($method, params)
                .map_err(ToolError::from)?;
            Ok(ToolCallResult::structured(&result))
        }
    };
}

fn h_capabilities(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let mut params = args;
    if let Some(object) = params.as_object_mut() {
        object.insert("_connectionId".to_string(), json!(ctx.connection_id));
        object.insert("_clientLabel".to_string(), json!(ctx.client_label));
        object.insert("_preset".to_string(), json!(ctx.preset.as_str()));
    }
    let mut result = ctx
        .backend
        .authoring_call("workflow_capabilities", params)
        .map_err(ToolError::from)?;
    if let Some(object) = result.as_object_mut() {
        object.insert(
            "authoringEnabled".to_string(),
            json!(ctx.backend.workflow_authoring_enabled()),
        );
        object.insert("accessPreset".to_string(), json!(ctx.preset.as_str()));
    }
    Ok(ToolCallResult::structured(&result))
}

authoring_handler!(h_workflow_revisions, "workflow_revisions");
authoring_handler!(h_workflow_recipe_list, "workflow_recipe_list");
authoring_handler!(h_workflow_from_recipe, "workflow_from_recipe");
authoring_handler!(h_workflow_get_revision, "workflow_get_revision");
authoring_handler!(h_workflow_rollback, "workflow_rollback");
authoring_handler!(h_workflow_deployment_get, "workflow_deployment_get");
authoring_handler!(h_workflow_deployment_set, "workflow_deployment_set");
authoring_handler!(
    h_workflow_deployment_rollback,
    "workflow_deployment_rollback"
);
authoring_handler!(h_workflow_export, "workflow_export");
authoring_handler!(h_workflow_import, "workflow_import");
authoring_handler!(h_workflow_delete, "workflow_delete");
authoring_handler!(h_workflow_diff, "workflow_diff");
authoring_handler!(h_workflow_plan, "workflow_plan");
authoring_handler!(h_workflow_create, "workflow_create");
authoring_handler!(h_workflow_job_status, "workflow_job_status");
authoring_handler!(h_workflow_job_wait, "workflow_job_wait");
authoring_handler!(h_workflow_job_cancel, "workflow_job_cancel");
authoring_handler!(h_operation_status, "operation_status");
authoring_handler!(h_operation_result, "operation_result");
authoring_handler!(h_operation_cancel, "operation_cancel");
authoring_handler!(h_watch_refresh, "watch_refresh");
authoring_handler!(h_watch_restore, "watch_restore");
authoring_handler!(h_watch_reset_baseline, "watch_reset_baseline");
authoring_handler!(h_local_trigger_list, "local_trigger_list");
authoring_handler!(h_local_trigger_create, "local_trigger_create");
authoring_handler!(h_local_trigger_delete, "local_trigger_delete");
authoring_handler!(h_local_trigger_set_enabled, "local_trigger_set_enabled");
authoring_handler!(h_draft_list, "workflow_draft_list");
authoring_handler!(h_draft_get, "workflow_draft_get");
authoring_handler!(h_draft_begin, "workflow_draft_begin");
authoring_handler!(h_draft_open, "workflow_draft_open");
authoring_handler!(h_draft_update, "workflow_draft_update");
authoring_handler!(h_draft_add_step, "workflow_draft_add_step");
authoring_handler!(h_draft_update_step, "workflow_draft_update_step");
authoring_handler!(h_draft_remove_step, "workflow_draft_remove_step");
authoring_handler!(h_draft_move_step, "workflow_draft_move_step");
authoring_handler!(h_draft_apply_patch, "workflow_draft_apply_patch");
authoring_handler!(h_draft_undo, "workflow_draft_undo");
authoring_handler!(h_draft_verify, "workflow_draft_verify");
authoring_handler!(h_draft_try, "workflow_draft_try");
authoring_handler!(h_draft_diagnose, "workflow_draft_diagnose");
authoring_handler!(h_draft_save, "workflow_draft_save");
authoring_handler!(h_draft_discard, "workflow_draft_discard");
authoring_handler!(h_draft_restore, "workflow_draft_restore");
authoring_handler!(h_draft_focus, "workflow_draft_focus");
authoring_handler!(h_promote_preview, "workflow_promote_preview");
authoring_handler!(h_promote_apply, "workflow_promote_apply");
authoring_handler!(h_capture_start, "workflow_capture_start");
authoring_handler!(h_capture_pause, "workflow_capture_pause");
authoring_handler!(h_capture_resume, "workflow_capture_resume");
authoring_handler!(h_capture_stop, "workflow_capture_stop");
authoring_handler!(h_capture_status, "workflow_capture_status");
authoring_handler!(h_task_create, "task_create");
authoring_handler!(h_task_create_from_workflow, "task_create_from_workflow");
authoring_handler!(h_task_list, "task_list");
authoring_handler!(h_task_get, "task_get");
authoring_handler!(h_task_studio_state, "task_studio_state");
authoring_handler!(h_task_update, "task_update");
authoring_handler!(h_task_delete, "task_delete");
authoring_handler!(h_task_validate, "task_validate");
authoring_handler!(h_task_activate, "task_activate");
authoring_handler!(h_task_run, "task_run");
authoring_handler!(h_task_cancel, "task_cancel");
authoring_handler!(h_task_pause, "task_pause");
authoring_handler!(h_task_resume, "task_resume");
authoring_handler!(h_task_rearm, "task_rearm");
authoring_handler!(h_task_duplicate, "task_duplicate");
authoring_handler!(h_task_attempts, "task_attempts");
authoring_handler!(h_task_attempt_get, "task_attempt_get");
authoring_handler!(h_task_attempt_trace, "task_attempt_trace");
authoring_handler!(h_task_set_schedule, "task_set_schedule");
authoring_handler!(h_task_clear_schedule, "task_clear_schedule");
authoring_handler!(h_task_pause_schedule, "task_pause_schedule");
authoring_handler!(h_task_resume_schedule, "task_resume_schedule");
authoring_handler!(h_task_enable_schedule, "task_enable_schedule");
authoring_handler!(h_task_disable_schedule, "task_disable_schedule");
authoring_handler!(h_task_schedule_preview, "task_schedule_preview");
authoring_handler!(h_watch_configure, "watch_configure");
authoring_handler!(h_watch_arm, "watch_arm");
authoring_handler!(h_watch_disarm, "watch_disarm");
authoring_handler!(h_watch_pause, "watch_pause");
authoring_handler!(h_watch_resume, "watch_resume");
authoring_handler!(h_watch_test, "watch_test");
authoring_handler!(h_watch_list, "watch_list");
authoring_handler!(h_watch_status, "watch_status");
authoring_handler!(h_watch_history, "watch_history");
authoring_handler!(h_watch_analyze_page, "watch_analyze_page");
authoring_handler!(h_file_list, "workspace_file_list");
authoring_handler!(h_file_read, "workspace_file_read");
authoring_handler!(h_file_write, "workspace_file_write");
authoring_handler!(h_file_delete, "workspace_file_delete");
authoring_handler!(h_file_mkdir, "workspace_file_mkdir");

fn arg(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}
fn any_object() -> Value {
    json!({ "type": "object", "additionalProperties": true })
}
fn any_array() -> Value {
    json!({ "type": "array", "items": { "type": "object", "additionalProperties": true } })
}
fn schema(props: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": true
    })
}
fn draft_id_schema(extra: Value, required: &[&str]) -> Value {
    let mut props = json!({
        "draftId": arg("Workflow draft id from workflow_draft_begin/open."),
        "expectedRevision": json!({ "type": "integer", "description": "Optimistic concurrency guard." }),
        "idempotencyKey": arg("Optional retry-safe mutation key."),
    });
    if let (Some(map), Some(extra)) = (props.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            map.insert(key.clone(), value.clone());
        }
    }
    schema(props, required)
}
fn task_id_schema(extra: Value, required: &[&str]) -> Value {
    let mut props = json!({
        "taskId": arg("Task id from task_list / task_create_from_workflow."),
        "idempotencyKey": arg("Optional retry-safe mutation key."),
    });
    if let (Some(map), Some(extra)) = (props.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            map.insert(key.clone(), value.clone());
        }
    }
    schema(props, required)
}

fn tool(
    name: &'static str,
    description: &'static str,
    tier: ToolTier,
    input_schema: Value,
    handler: crate::mcp::registry::ToolHandler,
) -> ToolDef {
    ToolDef {
        name,
        description,
        tier,
        input_schema,
        handler,
    }
}

pub fn tools() -> Vec<ToolDef> {
    let session_props = || {
        json!({
            "sessionId": arg("MCP-owned browser session id (browser_open / workflow_capture_start)."),
            "pageId": arg("Optional page id."),
            "allowKeresAi": json!({ "type": "boolean", "description": "Allow Keres AI provider spend for this call." }),
            "variables": any_object(),
        })
    };
    let mut props = session_props();
    if let Some(map) = props.as_object_mut() {
        map.insert("draftId".into(), arg("Workflow draft id."));
        map.insert("expectedRevision".into(), json!({ "type": "integer" }));
        map.insert("seq".into(), json!({ "type": "integer" }));
        map.insert("step".into(), any_object());
        map.insert("patch".into(), any_object());
        map.insert("stepPatch".into(), any_object());
        map.insert("verify".into(), arg("auto | live | static"));
        map.insert("insertAt".into(), json!({ "type": "integer" }));
    }
    let step_schema = schema(props, &["draftId", "step"]);
    let mut update_props = json!({
        "draftId": arg("Workflow draft id."),
        "seq": json!({ "type": "integer" }),
        "step": any_object(),
        "patch": any_object(),
    });
    if let Some(session) = session_props().as_object() {
        if let Some(map) = update_props.as_object_mut() {
            for (key, value) in session {
                map.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
    }
    let update_schema = schema(update_props, &["draftId", "seq"]);

    vec![
        tool(
            "workflow_capabilities",
            "Describe Keres workflow authoring: modes, all step kinds, proof levels, limits, and configured AI providers. Read-only; available without the authoring grant.",
            ToolTier::Safe,
            schema(json!({}), &[]),
            h_capabilities,
        ),
        tool(
            "workflow_revisions",
            "List saved revision numbers for a canonical workflow.",
            ToolTier::Standard,
            schema(json!({ "workflowId": arg("Workflow id.") }), &["workflowId"]),
            h_workflow_revisions,
        ),
        tool(
            "workflow_recipe_list",
            "List built-in workflow recipes (id, version, inputs, requirements) for common HTTP/API and alert patterns. Read-only; no network.",
            ToolTier::Standard,
            schema(json!({}), &[]),
            h_workflow_recipe_list,
        ),
        tool(
            "workflow_from_recipe",
            "Instantiate a built-in recipe into a new workflow draft using values (e.g. recipeId=http_get_to_variable, values={url,variable}). Static validation only; no network or browser side effects during instantiation.",
            ToolTier::Standard,
            schema(
                json!({
                    "recipeId": arg("Recipe id from workflow_recipe_list."),
                    "values": { "type": "object", "additionalProperties": true, "description": "Recipe input values." },
                    "name": arg("Optional draft name."),
                    "goal": arg("Optional draft goal."),
                    "profileId": arg("Optional profile binding."),
                    "idempotencyKey": arg("Retry-safe mutation key.")
                }),
                &["recipeId"],
            ),
            h_workflow_from_recipe,
        ),
        tool(
            "workflow_get_revision",
            "Get one saved workflow revision (values redacted).",
            ToolTier::Standard,
            schema(json!({ "workflowId": arg("Workflow id."), "revision": json!({ "type": "integer" }) }), &["workflowId", "revision"]),
            h_workflow_get_revision,
        ),
        tool(
            "workflow_rollback",
            "Create a new current workflow revision by restoring the steps/settings of an older revision (revision history is preserved; tasks pinned to revisions keep their pin until explicitly upgraded).",
            ToolTier::Standard,
            schema(
                json!({
                    "workflowId": arg("Workflow id."),
                    "revision": { "type": "integer", "minimum": 1, "description": "Existing revision to restore." }
                }),
                &["workflowId", "revision"],
            ),
            h_workflow_rollback,
        ),
        tool(
            "workflow_deployment_get",
            "Read a workflow's deployment pointers (environment, stable revision, canary revision/percent). Floating tasks resolve these; pinned tasks ignore them.",
            ToolTier::Standard,
            schema(json!({ "workflowId": arg("Workflow id.") }), &["workflowId"]),
            h_workflow_deployment_get,
        ),
        tool(
            "workflow_deployment_set",
            "Set deployment pointers for a workflow: stableRevision, canaryRevision, canaryPercent (0-100), environment. Canary assignment is deterministic per task id; pinned tasks never enter canary.",
            ToolTier::Standard,
            schema(
                json!({
                    "workflowId": arg("Workflow id."),
                    "environment": arg("Deployment environment label (default production)."),
                    "stableRevision": { "type": ["integer", "null"], "minimum": 1 },
                    "canaryRevision": { "type": ["integer", "null"], "minimum": 1 },
                    "canaryPercent": { "type": "integer", "minimum": 0, "maximum": 100 }
                }),
                &["workflowId"],
            ),
            h_workflow_deployment_set,
        ),
        tool(
            "workflow_deployment_rollback",
            "Point a workflow's deployment stable revision at an existing revision and clear canary. Future floating runs use it; pinned tasks and existing attempts are unchanged.",
            ToolTier::Standard,
            schema(
                json!({
                    "workflowId": arg("Workflow id."),
                    "revision": { "type": "integer", "minimum": 1 }
                }),
                &["workflowId", "revision"],
            ),
            h_workflow_deployment_rollback,
        ),
        tool(
            "workflow_export",
            "Export a workflow definition with secret-bearing values redacted.",
            ToolTier::Standard,
            schema(json!({ "workflowId": arg("Workflow id.") }), &["workflowId"]),
            h_workflow_export,
        ),
        tool(
            "workflow_diff",
            "Summarize added/removed/changed steps between two workflow revisions or workflows.",
            ToolTier::Standard,
            schema(json!({ "workflowId": arg("Workflow id."), "otherWorkflowId": arg("Optional other workflow id."), "otherRevision": json!({ "type": "integer" }) }), &["workflowId"]),
            h_workflow_diff,
        ),
        tool(
            "workflow_create",
            "One-call declarative authoring: validate and prove every step, save a workflow revision, and optionally create a task with schedule/watch/delivery. Returns the workflow, draft, proofs, and task without saving when proof fails.",
            ToolTier::Standard,
            schema(
                json!({
                    "name": arg("Workflow name."),
                    "goal": arg("Workflow goal."),
                    "profileId": arg("Bound browser profile."),
                    "steps": any_array(),
                    "variables": any_array(),
                    "verify": arg("auto | live | static"),
                    "allowKeresAi": json!({ "type": "boolean" }),
                    "sessionId": arg("MCP-owned session for live proof of browser steps."),
                    "pageId": arg("Optional page id."),
                    "task": any_object(),
                    "idempotencyKey": arg("Retry-safe mutation key."),
                }),
                &["name", "steps"],
            ),
            h_workflow_create,
        ),
        tool(
            "workflow_plan",
            "Start Keres Build-with-AI planning as a pollable job (workflow_job_status/wait). Needs a configured AI provider and allowKeresAi: true. Returns jobId; the finished job carries a draft.",
            ToolTier::Standard,
            schema(
                json!({
                    "prompt": arg("Plain-English task description."),
                    "profileId": arg("Browser profile for planning/recon."),
                    "name": arg("Optional workflow name."),
                    "urls": json!({ "type": "array", "items": { "type": "string" } }),
                    "target": arg("auto | browser | apps | mixed"),
                    "allowVision": json!({ "type": "boolean" }),
                    "useConnectedApps": json!({ "type": "boolean" }),
                    "agentId": arg("Optional existing agent id; otherwise Keres resolves or creates one."),
                    "allowKeresAi": json!({ "type": "boolean", "description": "Must be true; planning uses Keres AI." }),
                }),
                &["prompt", "profileId"],
            ),
            h_workflow_plan,
        ),
        tool(
            "workflow_job_status",
            "Poll an authoring job (plan/verify/etc.) for progress and completion.",
            ToolTier::Standard,
            schema(json!({ "jobId": arg("Job id.") }), &["jobId"]),
            h_workflow_job_status,
        ),
        tool(
            "workflow_job_wait",
            "Wait (bounded) for an authoring job to finish; returns current status when the wait times out.",
            ToolTier::Standard,
            schema(json!({ "jobId": arg("Job id."), "timeoutMs": json!({ "type": "integer" }) }), &["jobId"]),
            h_workflow_job_wait,
        ),
        tool(
            "workflow_job_cancel",
            "Cancel an authoring job by id.",
            ToolTier::Standard,
            schema(json!({ "jobId": arg("Job id.") }), &["jobId"]),
            h_workflow_job_cancel,
        ),
        tool(
            "operation_status",
            "Read status/progress of a long-running Keres operation (jobId/operationId).",
            ToolTier::Standard,
            schema(json!({ "jobId": arg("Operation/job id.") }), &["jobId"]),
            h_operation_status,
        ),
        tool(
            "operation_result",
            "Read result/error of a long-running Keres operation once terminal.",
            ToolTier::Standard,
            schema(json!({ "jobId": arg("Operation/job id.") }), &["jobId"]),
            h_operation_result,
        ),
        tool(
            "operation_cancel",
            "Request cancellation of a long-running Keres operation by id.",
            ToolTier::Standard,
            schema(json!({ "jobId": arg("Operation/job id.") }), &["jobId"]),
            h_operation_cancel,
        ),
        tool(
            "workflow_draft_list",
            "List workflow drafts visible to this connection/user.",
            ToolTier::Standard,
            schema(json!({}), &[]),
            h_draft_list,
        ),
        tool(
            "workflow_draft_get",
            "Get one workflow draft, including steps, variables, authority and proof metadata.",
            ToolTier::Standard,
            schema(json!({ "draftId": arg("Draft id.") }), &["draftId"]),
            h_draft_get,
        ),
        tool(
            "workflow_draft_begin",
            "Create a workflow draft (mode: compose | saved | import | capture). Modes are entry points; steps can then be combined freely.",
            ToolTier::Standard,
            schema(json!({
                "mode": arg("compose | saved | import | capture"),
                "name": arg("Draft name."),
                "goal": arg("Draft goal."),
                "profileId": arg("Bound browser profile."),
                "workflow": any_object(),
                "startUrl": arg("Capture-mode start URL."),
                "sessionId": arg("Existing MCP-owned session for capture."),
                "driver": arg("Capture driver: agent | human | both"),
                "idempotencyKey": arg("Retry-safe mutation key."),
            }), &["mode"]),
            h_draft_begin,
        ),
        tool(
            "workflow_draft_open",
            "Open a saved workflow or legacy recording into an editable draft.",
            ToolTier::Standard,
            schema(json!({
                "workflowId": arg("Workflow id."),
                "recordingId": arg("Legacy recording id."),
                "profileId": arg("Optional profile override."),
                "idempotencyKey": arg("Retry-safe mutation key."),
            }), &["workflowId"]),
            h_draft_open,
        ),
        tool(
            "workflow_draft_update",
            "Update draft metadata/variables/settings/watchDraft/steps. Pass expectedRevision for conflict safety.",
            ToolTier::Standard,
            schema(json!({
                "draftId": arg("Draft id."),
                "expectedRevision": json!({ "type": "integer" }),
                "name": arg("Draft name."),
                "goal": arg("Draft goal."),
                "profileId": arg("Profile id."),
                "variables": any_array(),
                "settings": any_object(),
                "requirements": any_object(),
                "watchDraft": any_object(),
                "steps": any_array(),
            }), &["draftId"]),
            h_draft_update,
        ),
        tool(
            "workflow_draft_add_step",
            "Prove and add one step to a draft. Script steps pass the dry-run proof; browser steps execute once against sessionId/pageId (live proof); AI/app/notify/transform are marked declared. Failed proof never mutates the draft.",
            ToolTier::Standard,
            step_schema,
            h_draft_add_step,
        ),
        tool(
            "workflow_draft_update_step",
            "Replace or patch a draft step; re-runs the same proof gate and invalidates stale proof.",
            ToolTier::Standard,
            update_schema,
            h_draft_update_step,
        ),
        tool(
            "workflow_draft_remove_step",
            "Remove a step from a draft.",
            ToolTier::Standard,
            draft_id_schema(json!({ "seq": json!({ "type": "integer" }) }), &["draftId", "seq"]),
            h_draft_remove_step,
        ),
        tool(
            "workflow_draft_move_step",
            "Move a draft step to another index.",
            ToolTier::Standard,
            draft_id_schema(json!({ "seq": json!({ "type": "integer" }), "toIndex": json!({ "type": "integer" }) }), &["draftId", "seq", "toIndex"]),
            h_draft_move_step,
        ),
        tool(
            "workflow_draft_apply_patch",
            "Apply a batch of draft operations (add/update/remove/move) with per-operation proof. Atomic: a failed proof leaves the draft unchanged.",
            ToolTier::Standard,
            draft_id_schema(json!({ "operations": any_array(), "sessionId": arg("MCP session for live proofs."), "pageId": arg("Page id."), "variables": any_object(), "allowKeresAi": json!({ "type": "boolean" }) }), &["draftId", "operations"]),
            h_draft_apply_patch,
        ),
        tool(
            "workflow_draft_undo",
            "Undo the last draft edit snapshot.",
            ToolTier::Standard,
            draft_id_schema(json!({}), &["draftId"]),
            h_draft_undo,
        ),
        tool(
            "workflow_draft_verify",
            "Validate a draft (execute: static) or run a live trial (execute: live) and return per-step proofs, failures and output variables.",
            ToolTier::Standard,
            draft_id_schema(json!({ "execute": arg("static | live"), "sessionId": arg("MCP session for browser steps."), "pageId": arg("Page id."), "variables": any_object(), "allowKeresAi": json!({ "type": "boolean" }) }), &["draftId"]),
            h_draft_verify,
        ),
        tool(
            "workflow_draft_try",
            "Execute the draft through the existing playback loop on the MCP session (or locally for browserless scripts), updating proof metadata on success.",
            ToolTier::Standard,
            draft_id_schema(json!({ "sessionId": arg("MCP session."), "pageId": arg("Page id."), "variables": any_object(), "allowKeresAi": json!({ "type": "boolean" }) }), &["draftId"]),
            h_draft_try,
        ),
        tool(
            "workflow_draft_diagnose",
            "Statically diagnose a draft: invalid steps, unverified steps, and variables that are never produced.",
            ToolTier::Standard,
            draft_id_schema(json!({}), &["draftId"]),
            h_draft_diagnose,
        ),
        tool(
            "workflow_draft_save",
            "Save a draft as a canonical workflow revision. Optional strict proof gate and createTask.",
            ToolTier::Standard,
            draft_id_schema(json!({ "requireVerified": json!({ "type": "boolean" }), "createTask": json!({ "type": "boolean" }), "allowKeresAi": json!({ "type": "boolean" }), "name": arg("Task name when createTask is true."), "schedule": any_object(), "watch": any_object(), "watches": any_array(), "delivery": any_object() }), &["draftId"]),
            h_draft_save,
        ),
        tool(
            "workflow_draft_discard",
            "Discard a workflow draft.",
            ToolTier::Standard,
            schema(json!({ "draftId": arg("Draft id.") }), &["draftId"]),
            h_draft_discard,
        ),
        tool(
            "workflow_draft_restore",
            "Restore a saved workflow revision's steps into an existing draft.",
            ToolTier::Standard,
            draft_id_schema(json!({ "workflowId": arg("Workflow id."), "revision": json!({ "type": "integer" }) }), &["draftId", "workflowId"]),
            h_draft_restore,
        ),
        tool(
            "workflow_draft_focus",
            "Ask the desktop UI to bring this draft (and capture view) to the foreground.",
            ToolTier::Standard,
            schema(json!({ "draftId": arg("Draft id.") }), &["draftId"]),
            h_draft_focus,
        ),
        tool(
            "workflow_import",
            "Import a workflow JSON as a new, reviewed workflow. Owned by the connection with its authority cap.",
            ToolTier::Advanced,
            schema(json!({ "workflow": any_object() }), &["workflow"]),
            h_workflow_import,
        ),
        tool(
            "workflow_delete",
            "Delete a canonical workflow. Legacy recordings are not silently removed.",
            ToolTier::Advanced,
            schema(json!({ "workflowId": arg("Workflow id.") }), &["workflowId"]),
            h_workflow_delete,
        ),
        tool(
            "workflow_promote_preview",
            "Preview AI-step promotion verdicts from the latest successful workflow run.",
            ToolTier::Standard,
            schema(json!({ "workflowId": arg("Workflow id.") }), &["workflowId"]),
            h_promote_preview,
        ),
        tool(
            "workflow_promote_apply",
            "Replace a proven AI step with deterministic steps in a new workflow revision.",
            ToolTier::Standard,
            schema(json!({ "workflowId": arg("Workflow id."), "stepSeq": json!({ "type": "integer" }) }), &["workflowId", "stepSeq"]),
            h_promote_apply,
        ),
        tool(
            "workflow_capture_start",
            "Start capture mode on a profile: optional start URL, MCP-owned session/page, proven live steps from browser_* calls, and an event that opens Task Studio + the in-page pill.",
            ToolTier::Standard,
            schema(json!({
                "profileId": arg("Profile id to capture in."),
                "name": arg("Draft name."),
                "startUrl": arg("Optional first URL to open and record."),
                "sessionId": arg("Optional existing MCP-owned session."),
                "pageId": arg("Optional existing page id."),
                "draftId": arg("Optional draft to attach capture to."),
                "driver": arg("agent | human | both"),
                "idempotencyKey": arg("Retry-safe mutation key."),
            }), &["profileId"]),
            h_capture_start,
        ),
        tool(
            "workflow_capture_pause",
            "Pause recording of MCP operations for an active capture draft.",
            ToolTier::Standard,
            schema(json!({ "draftId": arg("Capture draft id.") }), &["draftId"]),
            h_capture_pause,
        ),
        tool(
            "workflow_capture_resume",
            "Resume recording for a paused capture draft.",
            ToolTier::Standard,
            schema(json!({ "draftId": arg("Capture draft id.") }), &["draftId"]),
            h_capture_resume,
        ),
        tool(
            "workflow_capture_stop",
            "Stop capture, keep the draft open in Task Studio, and remove the capture binding.",
            ToolTier::Standard,
            schema(json!({ "draftId": arg("Capture draft id.") }), &["draftId"]),
            h_capture_stop,
        ),
        tool(
            "workflow_capture_status",
            "Get capture binding, status, and live step count for a draft.",
            ToolTier::Standard,
            schema(json!({ "draftId": arg("Capture draft id.") }), &["draftId"]),
            h_capture_status,
        ),
        tool(
            "task_create_from_workflow",
            "Create (and by default activate) a task from a canonical workflow, with optional schedule, watches and delivery.",
            ToolTier::Standard,
            schema(json!({
                "workflowId": arg("Workflow id."),
                "workflowRevision": json!({ "type": "integer" }),
                "recordingId": arg("Legacy recording id fallback."),
                "name": arg("Task name."),
                "goal": arg("Task goal."),
                "agentId": arg("Optional owner agent id; defaults to local replay."),
                "profileId": arg("Optional profile binding."),
                "activate": json!({ "type": "boolean", "description": "Default true." }),
                "schedule": any_object(),
                "watch": any_object(),
                "watches": any_array(),
                "delivery": any_object(),
                "idempotencyKey": arg("Retry-safe mutation key."),
            }), &["workflowId"]),
            h_task_create_from_workflow,
        ),
        tool(
            "task_create",
            "Create a task (workflow-backed or agent-goal) with optional schedule, watches and delivery.",
            ToolTier::Standard,
            schema(json!({
                "workflowId": arg("Workflow id."),
                "name": arg("Task name."),
                "goal": arg("Task goal."),
                "agentId": arg("Owner agent id."),
                "profileId": arg("Profile binding."),
                "schedule": any_object(),
                "watch": any_object(),
                "watches": any_array(),
                "delivery": any_object(),
                "idempotencyKey": arg("Retry-safe mutation key."),
            }), &[]),
            h_task_create,
        ),
        tool(
            "task_list",
            "List local tasks with status, workflow binding, schedule/watch summary.",
            ToolTier::Standard,
            schema(json!({}), &[]),
            h_task_list,
        ),
        tool(
            "task_get",
            "Get one task definition.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_get,
        ),
        tool(
            "task_studio_state",
            "Task Studio view for one task (taskId) or workspace tasks (optional workflowId): task definition, redacted workflow revision, step proofs, validation issues, recent attempts with run logs, schedule, watch status/history. Read-only.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Optional task id."), "workflowId": arg("Optional workflow id filter.") }), &[]),
            h_task_studio_state,
        ),
        tool(
            "task_update",
            "Update a task definition (name, goal, workflow binding, watches, etc.).",
            ToolTier::Standard,
            task_id_schema(json!({ "name": arg("Task name."), "goal": arg("Task goal."), "description": arg("Description."), "instructions": arg("Instructions."), "workflowId": arg("Workflow id."), "watches": any_array() }), &["taskId"]),
            h_task_update,
        ),
        tool(
            "task_delete",
            "Delete a task and its attempt history. Refused while running.",
            ToolTier::Advanced,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_delete,
        ),
        tool(
            "task_validate",
            "Return validation issues for a task (empty = ready).",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_validate,
        ),
        tool(
            "task_activate",
            "Activate a draft task (READY for manual runs).",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_activate,
        ),
        tool(
            "task_run",
            "Queue a task for immediate execution (activating/re-arming as needed).",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_run,
        ),
        tool(
            "task_cancel",
            "Cancel a queued/running task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_cancel,
        ),
        tool(
            "task_pause",
            "Pause a running task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_pause,
        ),
        tool(
            "task_resume",
            "Resume a paused task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_resume,
        ),
        tool(
            "task_rearm",
            "Re-arm a terminal task, preserving attempt history.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_rearm,
        ),
        tool(
            "task_duplicate",
            "Duplicate a task as a fresh draft.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_duplicate,
        ),
        tool(
            "task_attempts",
            "List attempt records for a task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_attempts,
        ),
        tool(
            "task_attempt_get",
            "Get one attempt record.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id."), "attemptId": arg("Attempt id.") }), &["taskId", "attemptId"]),
            h_task_attempt_get,
        ),
        tool(
            "task_attempt_trace",
            "Read the sanitized persisted replay trace for one task attempt (bounded JSONL: kind, step position, status, timings, allowlisted summary; no page content/prompts/AI answers). Supports limit (1-500) and afterSeq.",
            ToolTier::Standard,
            schema(
                json!({
                    "taskId": arg("Task id."),
                    "attemptId": arg("Attempt id."),
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500 },
                    "afterSeq": { "type": "integer", "minimum": 0 }
                }),
                &["taskId", "attemptId"],
            ),
            h_task_attempt_trace,
        ),
        tool(
            "task_set_schedule",
            "Attach/replace a schedule (same shape as Task Studio) and arm the task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id."), "schedule": any_object() }), &["taskId", "schedule"]),
            h_task_set_schedule,
        ),
        tool(
            "task_clear_schedule",
            "Remove a task's schedule (history kept).",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_clear_schedule,
        ),
        tool(
            "task_pause_schedule",
            "Pause a task's schedule in place.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_pause_schedule,
        ),
        tool(
            "task_resume_schedule",
            "Resume a paused schedule (recomputes next run from now).",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_resume_schedule,
        ),
        tool(
            "task_enable_schedule",
            "Enable a retained disabled schedule.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_enable_schedule,
        ),
        tool(
            "task_disable_schedule",
            "Disable a schedule while retaining it.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_task_disable_schedule,
        ),
        tool(
            "task_schedule_preview",
            "Preview upcoming run times for a schedule request.",
            ToolTier::Standard,
            schema(json!({ "schedule": any_object(), "count": json!({ "type": "integer" }) }), &["schedule"]),
            h_task_schedule_preview,
        ),
        tool(
            "watch_configure",
            "Set one or more live watch triggers on a task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id."), "watch": any_object(), "watches": any_array() }), &["taskId"]),
            h_watch_configure,
        ),
        tool(
            "watch_arm",
            "Arm live watching for a task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_watch_arm,
        ),
        tool(
            "watch_disarm",
            "Disarm live watching for a task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_watch_disarm,
        ),
        tool(
            "watch_pause",
            "Pause live watching without removing the trigger.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_watch_pause,
        ),
        tool(
            "watch_resume",
            "Resume a paused live watch.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_watch_resume,
        ),
        tool(
            "watch_refresh",
            "Reload the watched page now and diff against the previous baseline. Returns the current watch status.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_watch_refresh,
        ),
        tool(
            "watch_restore",
            "Return the watch task tab to the configured watched URL and reinstall the observer.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_watch_restore,
        ),
        tool(
            "watch_reset_baseline",
            "Reinstall the watch observer and replace the baseline with the current page contents (does not emit items).",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_watch_reset_baseline,
        ),
        tool(
            "local_trigger_list",
            "List workspace-local file/poll triggers. These run while Keres is open and queue their bound task through the normal event admission path.",
            ToolTier::Standard,
            schema(json!({}), &[]),
            h_local_trigger_list,
        ),
        tool(
            "local_trigger_create",
            "Create a local trigger bound to a task: kind=file with workspace-relative path, kind=poll with http(s) url and intervalMs (5s-24h), or kind=http returning a loopback capability hookUrl (POST /hooks/<token>). Emits trigger.* variables on change.",
            ToolTier::Standard,
            schema(
                json!({
                    "taskId": arg("Task id."),
                    "name": arg("Trigger name."),
                    "kind": { "type": "string", "enum": ["file", "poll", "http"] },
                    "path": arg("Workspace-relative file path (file kind)."),
                    "url": arg("http(s) URL (poll kind)."),
                    "intervalMs": { "type": "integer", "minimum": 5000, "maximum": 86400000 }
                }),
                &["taskId", "kind"],
            ),
            h_local_trigger_create,
        ),
        tool(
            "local_trigger_delete",
            "Delete a workspace-local trigger by id.",
            ToolTier::Standard,
            schema(json!({ "triggerId": arg("Local trigger id.") }), &["triggerId"]),
            h_local_trigger_delete,
        ),
        tool(
            "local_trigger_set_enabled",
            "Enable or disable a workspace-local trigger. Re-enabling resets its baseline so old changes do not fire immediately.",
            ToolTier::Standard,
            schema(
                json!({ "triggerId": arg("Local trigger id."), "active": { "type": "boolean" } }),
                &["triggerId", "active"],
            ),
            h_local_trigger_set_enabled,
        ),
        tool(
            "watch_test",
            "Run a one-shot watch test and report the detected event.",
            ToolTier::Standard,
            schema(
                json!({
                    "taskId": arg("Task id."),
                    "mode": { "type": "string", "enum": ["simulate", "deliver"], "description": "simulate (default) checks detection only; deliver queues the synthetic event through the real task pipeline." }
                }),
                &["taskId"],
            ),
            h_watch_test,
        ),
        tool(
            "watch_list",
            "List armed/paused live watches.",
            ToolTier::Standard,
            schema(json!({}), &[]),
            h_watch_list,
        ),
        tool(
            "watch_status",
            "Get watch status for a task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id.") }), &["taskId"]),
            h_watch_status,
        ),
        tool(
            "watch_history",
            "Get recent watch events for a task.",
            ToolTier::Standard,
            schema(json!({ "taskId": arg("Task id."), "limit": json!({ "type": "integer" }) }), &["taskId"]),
            h_watch_history,
        ),
        tool(
            "watch_analyze_page",
            "Inspect a page for watchable areas/lists/forms. Pass sessionId+pageId to inspect the active MCP-owned page, or profileId+pageUrl to use a watch preview.",
            ToolTier::Standard,
            schema(json!({ "profileId": arg("Optional profile id (preview mode)."), "pageUrl": arg("Optional page URL (preview mode)."), "sessionId": arg("Active MCP-owned session id."), "pageId": arg("Page id in that session.") }), &[]),
            h_watch_analyze_page,
        ),
        tool(
            "workspace_file_list",
            "List files/folders in the saved-files workspace.",
            ToolTier::Standard,
            schema(json!({ "dir": arg("Optional relative folder.") }), &[]),
            h_file_list,
        ),
        tool(
            "workspace_file_read",
            "Read a workspace file as bounded text: UTF-8 directly, documents (PDF/DOCX/XLSX/CSV/JSON/HTML...) through the local parser, or images through local OCR. Use workspace-relative paths.",
            ToolTier::Standard,
            schema(json!({ "path": arg("Relative workspace path.") }), &["path"]),
            h_file_read,
        ),
        tool(
            "workspace_file_write",
            "Write a text file inside the saved-files workspace (bounded).",
            ToolTier::Standard,
            schema(json!({ "path": arg("Relative workspace path."), "content": arg("File contents.") }), &["path", "content"]),
            h_file_write,
        ),
        tool(
            "workspace_file_mkdir",
            "Create a folder inside the saved-files workspace.",
            ToolTier::Standard,
            schema(json!({ "path": arg("Relative folder path.") }), &["path"]),
            h_file_mkdir,
        ),
        tool(
            "workspace_file_delete",
            "Delete a file/folder inside the saved-files workspace (Fully automate only).",
            ToolTier::Advanced,
            schema(json!({ "path": arg("Relative workspace path.") }), &["path"]),
            h_file_delete,
        ),
    ]
}

/// Tools that require the user's ADR-100 authoring grant. `workflow_capabilities`
/// stays available so agents can discover the feature before it is enabled.
pub fn tool_requires_workflow_authoring(name: &str) -> bool {
    name != "workflow_capabilities"
        && (name.starts_with("workflow_draft_")
            || name.starts_with("workflow_capture_")
            || name.starts_with("task_")
            || name.starts_with("watch_")
            || name.starts_with("workspace_file_")
            || name.starts_with("operation_")
            || name.starts_with("local_trigger_")
            || matches!(
                name,
                "workflow_revisions"
                    | "workflow_get_revision"
                    | "workflow_rollback"
                    | "workflow_deployment_get"
                    | "workflow_deployment_set"
                    | "workflow_deployment_rollback"
                    | "workflow_export"
                    | "workflow_diff"
                    | "workflow_create"
                    | "workflow_plan"
                    | "workflow_job_status"
                    | "workflow_job_wait"
                    | "workflow_job_cancel"
                    | "workflow_import"
                    | "workflow_delete"
                    | "workflow_promote_preview"
                    | "workflow_promote_apply"
            ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authoring_tools_are_gated_except_capabilities() {
        assert!(!tool_requires_workflow_authoring("workflow_capabilities"));
        assert!(tool_requires_workflow_authoring("workflow_draft_add_step"));
        assert!(tool_requires_workflow_authoring("workflow_capture_start"));
        assert!(tool_requires_workflow_authoring("task_create"));
        assert!(tool_requires_workflow_authoring("workspace_file_write"));
        let names: Vec<&str> = tools().iter().map(|tool| tool.name).collect();
        for expected in [
            "workflow_capabilities",
            "workflow_create",
            "workflow_draft_add_step",
            "workflow_capture_start",
            "task_create_from_workflow",
            "workspace_file_read",
            "task_studio_state",
        ] {
            assert!(names.contains(&expected), "missing {expected}");
        }
    }
}
