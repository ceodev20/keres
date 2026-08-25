import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { useEnterpriseStore } from "../stores/enterpriseStore";
import type { AuditEvent } from "../types";
import { AuditLog } from "./AuditLog";

const mock = vi.hoisted(() => ({
  getEnterpriseStatus: vi.fn(),
  queryAuditLog: vi.fn(),
}));

vi.mock("../services/enterprise", () => ({
  getEnterpriseStatus: mock.getEnterpriseStatus,
  queryAuditLog: mock.queryAuditLog,
}));

function event(overrides: Partial<AuditEvent> = {}): AuditEvent {
  return {
    eventId: "evt_1",
    timestampMs: Date.parse("2026-08-24T09:00:00Z"),
    organizationId: "org_personal",
    workspaceId: "ws_personal",
    actorId: "user_local",
    resourceType: "profile",
    resourceId: "profile_1",
    action: "profile.launch",
    result: "allowed",
    requestId: null,
    metadata: {},
    ...overrides,
  };
}

describe("AuditLog", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useEnterpriseStore.setState({
      status: null,
      loading: false,
      error: null,
      audit: null,
      auditLoading: false,
      auditError: null,
    });
  });

  it("renders recorded actions newest-first with honest outcome badges", async () => {
    mock.queryAuditLog.mockResolvedValue({
      events: [
        event({ eventId: "evt_2", action: "profile.delete", result: "failed" }),
        event({ eventId: "evt_1", action: "profile.launch", result: "allowed" }),
      ],
      skippedMalformed: 0,
      hasMore: false,
    });

    render(<AuditLog />);

    await waitFor(() => expect(screen.getByTestId("audit-list").children.length).toBe(2));
    expect(mock.queryAuditLog).toHaveBeenCalledWith({ limit: 50 });
    // Newest first.
    const first = screen.getByTestId("audit-list").children[0];
    expect(first.textContent).toContain("profile.delete");
  });

  it("shows the empty state before any protected action exists", async () => {
    mock.queryAuditLog.mockResolvedValue({
      events: [],
      skippedMalformed: 0,
      hasMore: false,
    });

    render(<AuditLog />);

    await waitFor(() => expect(screen.getByTestId("audit-empty")).toBeInTheDocument());
    expect(screen.getByText(/No recorded actions yet/)).toBeInTheDocument();
  });

  it("filters by outcome through the refresh action", async () => {
    mock.queryAuditLog.mockResolvedValue({
      events: [event({ result: "denied" })],
      skippedMalformed: 0,
      hasMore: false,
    });

    render(<AuditLog />);
    await waitFor(() => expect(screen.getByTestId("audit-list")).toBeInTheDocument());

    fireEvent.change(screen.getByTestId("audit-result-filter"), {
      target: { value: "denied" },
    });
    fireEvent.blur(screen.getByTestId("audit-result-filter"));

    await waitFor(() =>
      expect(mock.queryAuditLog).toHaveBeenLastCalledWith({
        limit: 50,
        result: "denied",
      }),
    );
  });

  it("surfaces load failures as alerts without pretending success", async () => {
    mock.queryAuditLog.mockRejectedValue({
      code: "PERMISSION_DENIED",
      category: "ENTERPRISE",
      message: "permission denied: audit history requires permission",
      context: null,
      recoverable: true,
    });

    render(<AuditLog />);

    await waitFor(() => expect(screen.getByRole("alert")).toBeInTheDocument());
    expect(screen.getByRole("alert").textContent).toContain("permission denied");
  });

  it("reports skipped malformed lines instead of hiding them", async () => {
    mock.queryAuditLog.mockResolvedValue({
      events: [event()],
      skippedMalformed: 2,
      hasMore: false,
    });

    render(<AuditLog />);

    await waitFor(() => expect(screen.getByText(/2 unreadable line/)).toBeInTheDocument());
  });
});

describe("enterpriseStore", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useEnterpriseStore.setState({
      status: null,
      loading: false,
      error: null,
      audit: null,
      auditLoading: false,
      auditError: null,
    });
  });

  it("loadStatus stores the enterprise status", async () => {
    mock.getEnterpriseStatus.mockResolvedValue({
      mode: "personal",
      organizationId: "org_personal",
      organizationName: "Personal",
      workspaceCount: 1,
      memberCount: 1,
      teamCount: 0,
      managedResourceCount: 3,
    });

    await useEnterpriseStore.getState().loadStatus();

    const { status } = useEnterpriseStore.getState();
    expect(status?.mode).toBe("personal");
    expect(status?.managedResourceCount).toBe(3);
    expect(useEnterpriseStore.getState().error).toBeNull();
  });

  it("queryAudit maps failures to a readable error", async () => {
    mock.queryAuditLog.mockRejectedValue({
      code: "PERMISSION_DENIED",
      category: "ENTERPRISE",
      message: "permission denied",
      context: null,
      recoverable: true,
    });

    await useEnterpriseStore.getState().queryAudit();

    expect(useEnterpriseStore.getState().auditError).toBe("permission denied");
  });
});
