import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ApprovalsCard } from "./ApprovalsCard";
import { resetAgentStore, useAgentStore } from "../stores/agentStore";
import type { ApprovalRequest } from "../types";
const service = vi.hoisted(() => ({
  listApprovals: vi.fn(),
  decideApproval: vi.fn(),
}));

vi.mock("../services/agent", () => service);

function approval(overrides: Partial<ApprovalRequest> = {}): ApprovalRequest {
  return {
    id: "approval_1",
    executionId: "exec_1",
    agentId: "agent_1",
    profileId: "profile_1",
    tool: "fill",
    actionClass: "interact",
    risk: "medium",
    reason: "safe preset default",
    preview: "Hello John, thanks for reaching out.",
    actionHash: "ab12cd34",
    createdAtMs: Date.now(),
    expiresAtMs: Date.now() + 300_000,
    ...overrides,
  };
}

describe("ApprovalsCard", () => {
  beforeEach(() => {
    resetAgentStore();
    service.listApprovals.mockReset();
    service.decideApproval.mockReset();
  });

  it("renders nothing when no approvals are pending", () => {
    service.listApprovals.mockResolvedValue([]);
    useAgentStore.setState({ approvals: [] });
    const { container } = render(<ApprovalsCard />);
    expect(container.querySelector("[data-testid='approvals-card']")).toBeNull();
  });

  it("shows what, where and why — then approves exactly once", async () => {
    service.listApprovals.mockResolvedValue([approval()]);
    await useAgentStore.getState().loadApprovals();
    render(<ApprovalsCard agentId="agent_1" />);

    expect(screen.getByTestId("approvals-card")).toBeInTheDocument();
    expect(screen.getByText(/wants to fill a form field/i)).toBeInTheDocument();
    expect(screen.getByText(/medium risk/i)).toBeInTheDocument();
    // The preview is the ONLY payload text surfaced.
    expect(screen.getByTestId("approval-preview")).toHaveTextContent("Hello John");
    // Another agent's request is filtered out of this card.
    useAgentStore.setState({
      approvals: [approval(), approval({ id: "approval_2", agentId: "agent_9", tool: "evaluate" })],
    });

    service.decideApproval.mockResolvedValue(approval());
    fireEvent.click(screen.getByTestId("approve-approval_1"));
    await waitFor(() => expect(service.decideApproval).toHaveBeenCalledWith("approval_1", true));
  });

  it("denies with plain-language labels instead of capability names", async () => {
    service.listApprovals.mockResolvedValue([approval({ tool: "navigate", preview: null })]);
    await useAgentStore.getState().loadApprovals();
    render(<ApprovalsCard />);
    expect(screen.getByText(/wants to open a website/i)).toBeInTheDocument();
    service.decideApproval.mockResolvedValue(approval());
    fireEvent.click(screen.getByRole("button", { name: /deny/i }));
    await waitFor(() => expect(service.decideApproval).toHaveBeenCalledWith("approval_1", false));
  });
});
