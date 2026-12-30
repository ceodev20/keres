// Shared neutral product fixtures for guide screenshots, E2E scripts and UI tests.
export const productFixtures = {
  task_attempt_trace: {
    executionId: "exec_e2e",
    taskId: "task_e2e",
    attemptId: "attempt_e2e",
    attemptStatus: "running",
    events: [
      { seq: 1, kind: "started", summary: "Replaying workflow" },
      {
        seq: 2,
        kind: "step",
        stepSeq: 1,
        stepIndex: 1,
        stepTotal: 2,
        ok: true,
        summary: "Step 1/2: Opening page",
      },
    ],
    returned: 2,
    truncated: false,
    missing: false,
  },
  task_progress_fixture: {
    type: "ATTEMPT_PROGRESS",
    executionId: "exec_e2e",
    seq: 3,
    kind: "step",
    stepSeq: 2,
    stepIndex: 2,
    stepTotal: 2,
    ok: true,
    summary: "Step 2/2: Downloading attachment",
  },
  mobile_approvals_fixture: {
    approvals: [
      {
        id: "apr_e2e",
        workspaceId: "ws_default",
        executionId: "exec_e2e",
        agentId: "agent_e2e",
        tool: "click",
        risk: "medium",
        reason: "Action requires approval",
        preview: "Click button: Submit order",
        state: "pending",
        createdAt: new Date().toISOString(),
        expiresAt: new Date(Date.now() + 300000).toISOString(),
        decidedAt: null,
        decidedBy: "",
      },
    ],
  },
};
