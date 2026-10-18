import { fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ActivityRail } from "./ActivityRail";

const mock = vi.hoisted(() => ({
  runtimes: [] as { runtimeId: string; state: string; profileId: string | null }[],
  profiles: [] as { id: string; name: string }[],
  tasks: [] as { id: string; name: string; status: string }[],
  approvals: [] as {
    id: string;
    tool: string;
    reason: string;
  }[],
  approvalBusyId: null as string | null,
  recorderOpen: false,
  entries: [] as { id: number; atMs: number; kind: string; severity: string; label: string }[],
  loadApprovals: vi.fn(),
  decideApproval: vi.fn(async () => true),
  clear: vi.fn(),
}));

vi.mock("../stores/runtimeStore", () => ({
  useRuntimeStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ runtimes: mock.runtimes }),
}));
vi.mock("../stores/profileStore", () => ({
  useProfileStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ profiles: mock.profiles }),
}));
vi.mock("../stores/taskStore", () => ({
  useTaskStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ tasks: mock.tasks }),
}));
vi.mock("../stores/agentStore", () => ({
  useAgentStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({
      approvals: mock.approvals,
      approvalBusyId: mock.approvalBusyId,
      loadApprovals: mock.loadApprovals,
      decideApproval: mock.decideApproval,
    }),
}));
vi.mock("../stores/humanRecorderOverlayStore", () => ({
  useHumanRecorderOverlay: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ open: mock.recorderOpen }),
}));
vi.mock("../stores/activityStore", () => ({
  useActivityStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ entries: mock.entries, clear: mock.clear }),
}));

describe("ActivityRail", () => {
  beforeEach(() => {
    mock.runtimes = [];
    mock.profiles = [];
    mock.tasks = [];
    mock.approvals = [];
    mock.approvalBusyId = null;
    mock.recorderOpen = false;
    mock.entries = [];
    mock.loadApprovals.mockClear();
    mock.decideApproval.mockClear();
    mock.clear.mockClear();
  });

  function renderRail() {
    return render(
      <MemoryRouter>
        <ActivityRail onCollapse={vi.fn()} />
      </MemoryRouter>,
    );
  }

  it("shows an idle state when nothing is running", () => {
    renderRail();
    expect(screen.getByText("Nothing running right now.")).toBeInTheDocument();
    expect(screen.queryByTestId("activity-rail-live-count")).not.toBeInTheDocument();
    expect(screen.queryByTestId("activity-rail-needs-you")).not.toBeInTheDocument();
  });

  it("lists running browsers, active tasks, and the recorder", () => {
    mock.profiles = [{ id: "p1", name: "Client A" }];
    mock.runtimes = [{ runtimeId: "r1", state: "RUNNING", profileId: "p1" }];
    mock.tasks = [{ id: "t1", name: "Morning check", status: "running" }];
    mock.recorderOpen = true;
    renderRail();
    expect(screen.getByText("Client A")).toBeInTheDocument();
    expect(screen.getByText("Morning check")).toBeInTheDocument();
    expect(screen.getByText("Recording a workflow…")).toBeInTheDocument();
    expect(screen.getByTestId("activity-rail-live-count")).toHaveTextContent("3 live");
  });

  it("shows approvals with working approve/reject buttons", () => {
    mock.approvals = [{ id: "a1", tool: "send_message", reason: "Send reply to John" }];
    renderRail();
    expect(screen.getByTestId("activity-rail-needs-you")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("approve-a1"));
    expect(mock.decideApproval).toHaveBeenCalledWith("a1", true);
    fireEvent.click(screen.getByTestId("reject-a1"));
    expect(mock.decideApproval).toHaveBeenCalledWith("a1", false);
  });

  it("shows recent activity and clears it", () => {
    mock.entries = [
      { id: 1, atMs: Date.now(), kind: "runtime", severity: "success", label: "Browser started" },
    ];
    renderRail();
    expect(screen.getByText("Browser started")).toBeInTheDocument();
    fireEvent.click(screen.getByLabelText("Clear activity"));
    expect(mock.clear).toHaveBeenCalled();
  });

  it("collapses when the collapse button is pressed", () => {
    const onCollapse = vi.fn();
    render(
      <MemoryRouter>
        <ActivityRail onCollapse={onCollapse} />
      </MemoryRouter>,
    );
    fireEvent.click(screen.getByTestId("activity-rail-collapse"));
    expect(onCollapse).toHaveBeenCalled();
  });
});
