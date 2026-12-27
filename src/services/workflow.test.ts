import { beforeEach, describe, expect, it, vi } from "vitest";

import type { WorkflowDefinition } from "../types";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import {
  deleteWorkflow,
  ensureWorkflow,
  getWorkflow,
  getWorkflowRevision,
  listWorkflowRevisions,
  listWorkflows,
  migrateWorkflows,
  saveWorkflow,
} from "./workflow";

function workflow(): WorkflowDefinition {
  return {
    schemaVersion: 1,
    workflowId: "hrec_1",
    revision: 1,
    name: "Invoice",
    goal: "Download the invoice",
    source: { kind: "human", legacyRecordingId: "hrec_1" },
    steps: [],
    settings: { aiFixBudget: 5 },
    requirements: { engine: "chromium" },
    defaultProfileId: "profile_1",
    warnings: [],
    createdAtMs: 1,
    updatedAtMs: 2,
  };
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockResolvedValue(undefined);
});

describe("workflow facade", () => {
  it("uses the canonical IPC names and camelCase ids", async () => {
    mocks.invoke.mockResolvedValueOnce([workflow()]);
    await expect(listWorkflows()).resolves.toHaveLength(1);
    expect(mocks.invoke).toHaveBeenCalledWith("workflow_list");

    mocks.invoke.mockResolvedValueOnce(workflow());
    await getWorkflow("hrec_1");
    expect(mocks.invoke).toHaveBeenLastCalledWith("workflow_get", {
      workflowId: "hrec_1",
    });

    mocks.invoke.mockResolvedValueOnce(workflow());
    await saveWorkflow(workflow());
    expect(mocks.invoke).toHaveBeenLastCalledWith("workflow_save", {
      workflow: workflow(),
    });

    mocks.invoke.mockResolvedValueOnce(true);
    await deleteWorkflow("hrec_1");
    expect(mocks.invoke).toHaveBeenLastCalledWith("workflow_delete", {
      workflowId: "hrec_1",
    });

    mocks.invoke.mockResolvedValueOnce(workflow());
    await ensureWorkflow("rec_1");
    expect(mocks.invoke).toHaveBeenLastCalledWith("workflow_ensure", {
      recordingId: "rec_1",
    });

    mocks.invoke.mockResolvedValueOnce([2, 1]);
    await expect(listWorkflowRevisions("wf_1")).resolves.toEqual([2, 1]);
    expect(mocks.invoke).toHaveBeenLastCalledWith("workflow_revisions", {
      workflowId: "wf_1",
    });

    mocks.invoke.mockResolvedValueOnce(workflow());
    await getWorkflowRevision("wf_1", 1);
    expect(mocks.invoke).toHaveBeenLastCalledWith("workflow_get_revision", {
      workflowId: "wf_1",
      revision: 1,
    });
  });

  it("normalizes editor timestamp sequences before workflow_save", async () => {
    const w = workflow();
    w.steps = [
      { seq: 1_795_703_523_475, kind: "navigate", meta: {} },
      { seq: 1_795_703_524_001, kind: "click", meta: {} },
    ];
    mocks.invoke.mockResolvedValueOnce(w);
    await saveWorkflow(w);
    const calls = mocks.invoke.mock.calls;
    const sent = calls[calls.length - 1]?.[1] as {
      workflow: WorkflowDefinition;
    };
    expect(sent.workflow.steps.map((step) => step.seq)).toEqual([1, 2]);
  });
  it("defaults migration to a dry run", async () => {
    mocks.invoke.mockResolvedValueOnce({
      dryRun: true,
      humanCreated: 1,
      agentCreated: 0,
      existing: 0,
      failed: [],
    });
    const report = await migrateWorkflows();
    expect(mocks.invoke).toHaveBeenCalledWith("workflow_migrate", {
      dryRun: true,
    });
    expect(report.humanCreated).toBe(1);
  });
});
