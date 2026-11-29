import { invoke } from "@tauri-apps/api/core";

import { normalizeStepsForIpc } from "../lib/humanFlow";
import type { WorkflowDefinition, WorkflowMigrationReport } from "../types";

/**
 * Canonical workflow facade (ADR-074).
 *
 * New authoring surfaces should use this service rather than the legacy
 * recording commands. Loading and listing merge legacy recordings, so the
 * migration can stay incremental.
 */
export function listWorkflows(): Promise<WorkflowDefinition[]> {
  return invoke("workflow_list");
}

export function getWorkflow(workflowId: string): Promise<WorkflowDefinition> {
  return invoke("workflow_get", { workflowId });
}

export function saveWorkflow(workflow: WorkflowDefinition): Promise<WorkflowDefinition> {
  return invoke("workflow_save", {
    workflow: { ...workflow, steps: normalizeStepsForIpc(workflow.steps) },
  });
}

export function deleteWorkflow(workflowId: string): Promise<boolean> {
  return invoke("workflow_delete", { workflowId });
}

/** Available revision numbers, newest first. */
export function listWorkflowRevisions(workflowId: string): Promise<number[]> {
  return invoke("workflow_revisions", { workflowId });
}

export function getWorkflowRevision(
  workflowId: string,
  revision: number,
): Promise<WorkflowDefinition> {
  return invoke("workflow_get_revision", { workflowId, revision });
}

/** Converts legacy recordings into canonical files. Dry-run by default. */
export function migrateWorkflows(dryRun = true): Promise<WorkflowMigrationReport> {
  return invoke("workflow_migrate", { dryRun });
}

/**
 * Canonicalizes one just-saved recording. Existing canonical files win, so
 * edited workflows are never overwritten by the legacy copy.
 */
export function ensureWorkflow(recordingId: string): Promise<WorkflowDefinition> {
  return invoke("workflow_ensure", { recordingId });
}
