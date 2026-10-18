import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { DeliveryEditor } from "./DeliveryEditor";
import { resetIntegrationStore } from "../stores/integrationStore";
import { resetTaskStore, useTaskStore } from "../stores/taskStore";
import type { TaskDefinition } from "../types";

const taskMock = vi.hoisted(() => ({
  updateTask: vi.fn(),
  taskDeliveries: vi.fn(),
}));

vi.mock("../services/task", async (importOriginal) => ({
  ...((await importOriginal()) as Record<string, unknown>),
  updateTask: taskMock.updateTask,
  taskDeliveries: taskMock.taskDeliveries,
}));

const integrationsMock = vi.hoisted(() => ({
  integrationsStatus: vi.fn(),
  listAccounts: vi.fn(),
}));

vi.mock("../services/integrations", () => ({
  ...integrationsMock,
  setIntegrationsKey: vi.fn(),
  clearIntegrationsKey: vi.fn(),
  testIntegrations: vi.fn(),
  listToolkits: vi.fn(),
  listIntegrationTools: vi.fn(),
  connectAccount: vi.fn(),
  disconnectAccount: vi.fn(),
  setAccountEnabled: vi.fn(),
  executeIntegrationTool: vi.fn(),
}));

function task(overrides: Partial<TaskDefinition> = {}): TaskDefinition {
  return {
    id: "task_1",
    name: "Morning follow-up",
    description: "",
    agentId: "agent_1",
    goal: "Check inbox",
    instructions: "",
    priority: "normal",
    outputPolicy: "save_result",
    executionTarget: "auto",
    constraints: {},
    retry: { maxAttempts: 1, backoffMs: 5000 },
    dependsOn: [],
    schedule: null,
    delivery: null,
    status: "ready",
    version: 1,
    createdAtMs: 1,
    updatedAtMs: 1,
    schemaVersion: 2,
    ...overrides,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  resetTaskStore();
  resetIntegrationStore();
  taskMock.taskDeliveries.mockResolvedValue([]);
  integrationsMock.integrationsStatus.mockResolvedValue({
    configured: true,
    health: "healthy",
    accountCount: 1,
  });
  integrationsMock.listAccounts.mockResolvedValue([
    { id: "ca_1", toolkit: "slack", status: "active" },
  ]);
});

describe("DeliveryEditor", () => {
  it("shows Keres-only when no destinations are configured", () => {
    useTaskStore.setState({ tasks: [task()] });
    render(<DeliveryEditor task={task()} />);
    expect(screen.getByText(/keres only/i)).toBeInTheDocument();
  });

  it("adds a destination through the task update path", async () => {
    const current = task();
    useTaskStore.setState({ tasks: [current] });
    taskMock.updateTask.mockResolvedValue({ ...current, delivery: { channels: [] } });
    render(<DeliveryEditor task={current} />);
    fireEvent.click(screen.getByRole("button", { name: /notify somewhere else/i }));
    fireEvent.change(screen.getByLabelText(/service/i), { target: { value: "slack" } });
    fireEvent.change(screen.getByLabelText(/action/i), { target: { value: "slack_send_message" } });
    fireEvent.click(screen.getByRole("button", { name: /add destination/i }));
    await waitFor(() => expect(taskMock.updateTask).toHaveBeenCalled());
    const [, request] = taskMock.updateTask.mock.calls[0] as [
      string,
      {
        delivery: {
          channels: Array<{
            toolkit: string;
            toolSlug: string;
            arguments: Record<string, unknown>;
          }>;
        };
      },
    ];
    expect(request.delivery.channels).toHaveLength(1);
    expect(request.delivery.channels[0].toolkit).toBe("slack");
    expect(request.delivery.channels[0].toolSlug).toBe("SLACK_SEND_MESSAGE");
    expect(request.delivery.channels[0].arguments["text"]).toContain("{task}");
  });

  it("rejects invalid extra-arguments JSON without calling the backend", async () => {
    const current = task();
    useTaskStore.setState({ tasks: [current] });
    render(<DeliveryEditor task={current} />);
    fireEvent.click(screen.getByRole("button", { name: /notify somewhere else/i }));
    fireEvent.change(screen.getByLabelText(/service/i), { target: { value: "slack" } });
    fireEvent.change(screen.getByLabelText(/action/i), { target: { value: "x" } });
    fireEvent.change(screen.getByLabelText(/extra arguments/i), { target: { value: "{nope" } });
    fireEvent.click(screen.getByRole("button", { name: /add destination/i }));
    expect(await screen.findByText(/valid json/i)).toBeInTheDocument();
    expect(taskMock.updateTask).not.toHaveBeenCalled();
  });
});
