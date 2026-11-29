import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  get: vi.fn(),
  save: vi.fn(),
  ensure: vi.fn(),
}));

vi.mock("../services/workflow", () => ({
  listWorkflowRevisions: mocks.list,
  getWorkflowRevision: mocks.get,
  saveWorkflow: mocks.save,
  ensureWorkflow: mocks.ensure,
}));

import { WorkflowHistoryDialog } from "./WorkflowHistoryDialog";

function workflow(revision: number) {
  return {
    schemaVersion: 1,
    workflowId: "hrec_1",
    revision,
    name: "Invoice",
    goal: "Download invoice",
    source: { kind: "human" },
    steps: [{ seq: 1, kind: "navigate", meta: {} }],
    variables: [],
    settings: {},
    requirements: {},
    warnings: [],
    createdAtMs: 1,
    updatedAtMs: 2,
  };
}

beforeEach(() => {
  mocks.list.mockReset();
  mocks.get.mockReset();
  mocks.save.mockReset();
  mocks.ensure.mockReset();
  mocks.list.mockResolvedValue([2, 1]);
  mocks.get.mockImplementation(async (_id: string, revision: number) => workflow(revision));
  mocks.save.mockImplementation(async (w: ReturnType<typeof workflow>) => ({
    ...w,
    revision: w.revision + 1,
  }));
});

describe("WorkflowHistoryDialog", () => {
  it("lists revisions and restores a copy forward", async () => {
    render(<WorkflowHistoryDialog recordingId="hrec_1" open onClose={() => {}} />);
    await waitFor(() => expect(screen.getByTestId("workflow-revision-1")).toBeInTheDocument());
    fireEvent.click(screen.getByTestId("workflow-revision-1"));
    await waitFor(() => expect(screen.getByText("Revision 1")).toBeInTheDocument());
    fireEvent.click(screen.getByTestId("workflow-history-restore"));
    await waitFor(() => expect(mocks.save).toHaveBeenCalled());
    expect(mocks.save.mock.calls[0][0]).toMatchObject({ revision: 3 });
  });

  it("canonicalizes a legacy recording when no revisions exist", async () => {
    mocks.list.mockResolvedValueOnce([]).mockResolvedValueOnce([1]);
    render(<WorkflowHistoryDialog recordingId="hrec_legacy" open onClose={() => {}} />);
    await waitFor(() => expect(mocks.ensure).toHaveBeenCalledWith("hrec_legacy"));
    await waitFor(() => expect(screen.getByTestId("workflow-revision-1")).toBeInTheDocument());
  });
});
