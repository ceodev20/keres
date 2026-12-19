import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { normalizeStepsForIpc } from "../lib/humanFlow";
import type { WorkflowDefinition, WorkflowMigrationReport, WorkflowPlan } from "../types";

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

export async function saveWorkflow(workflow: WorkflowDefinition): Promise<WorkflowDefinition> {
  const saved = await invoke<WorkflowDefinition>("workflow_save", {
    workflow: { ...workflow, steps: normalizeStepsForIpc(workflow.steps) },
  });
  // Workflow definitions travel in the encrypted Cloud bundle. Refresh the
  // cloud copy in the background so a PWA/Cloud run sees the edit even when
  // the user does not open Cloud on this machine first.
  void import("./cloud")
    .then(({ refreshCloudWorkspaceBundle }) => refreshCloudWorkspaceBundle())
    .catch(() => undefined);
  return saved;
}

export const WORKFLOW_PLAN_PROGRESS_CHANNEL = "workflow-plan://progress";

export interface WorkflowPlanProgress {
  planId: string;
  stage: string;
  level: "info" | "warn" | "error";
  message: string;
  target: string;
}

export async function subscribeWorkflowPlanProgress(
  handler: (event: WorkflowPlanProgress) => void,
): Promise<() => void> {
  return listen<WorkflowPlanProgress>(WORKFLOW_PLAN_PROGRESS_CHANNEL, (event) => {
    handler(event.payload);
  });
}

export interface WorkflowPlanRequest {
  prompt: string;
  agentId: string;
  profileId?: string | null;
  urls?: string[];
  allowVision?: boolean;
  target?: "browser" | "apps" | "auto";
  planId?: string;
  useConnectedApps?: boolean;
}

/** Plan a workflow from English plus optional read-only page evidence. */
export function planWorkflow(request: WorkflowPlanRequest): Promise<WorkflowPlan> {
  return invoke("workflow_plan", { request });
}

/** AI-step promotion verdicts from the latest successful task run. */
export function previewWorkflowPromotion(
  workflowId: string,
): Promise<import("../types").PromotedCandidate[]> {
  return invoke("workflow_promote_preview", { workflowId });
}

/** Apply one AI-step promotion and return the new workflow revision. */
export function applyWorkflowPromotion(
  workflowId: string,
  stepSeq: number,
): Promise<WorkflowDefinition> {
  return invoke("workflow_promote_apply", { workflowId, stepSeq });
}

/** Import a downloaded workflow as a fresh, reviewed definition. */
export function importWorkflow(workflow: WorkflowDefinition): Promise<WorkflowDefinition> {
  return invoke("workflow_import", { workflow });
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
