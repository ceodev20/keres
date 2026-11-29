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
    const notifyButton = screen.getByRole("button", { name: /notify somewhere else/i });
    await waitFor(() => expect(notifyButton).not.toBeDisabled());
    fireEvent.click(notifyButton);
    fireEvent.change(screen.getByLabelText(/service/i), { target: { value: "slack" } });
    fireEvent.change(screen.getByLabelText(/channel/i), { target: { value: "#ops" } });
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
    expect(request.delivery.channels[0].arguments["channel"]).toBe("#ops");
    expect(request.delivery.channels[0].arguments["text"]).toContain("{task}");
  });

  it("requires a destination without calling the backend", async () => {
    const current = task();
    useTaskStore.setState({ tasks: [current] });
    render(<DeliveryEditor task={current} />);
    const notifyButton = screen.getByRole("button", { name: /notify somewhere else/i });
    await waitFor(() => expect(notifyButton).not.toBeDisabled());
    fireEvent.click(notifyButton);
    fireEvent.change(screen.getByLabelText(/service/i), { target: { value: "slack" } });
    fireEvent.click(screen.getByRole("button", { name: /add destination/i }));
    expect(await screen.findByText(/enter the channel/i)).toBeInTheDocument();
    expect(taskMock.updateTask).not.toHaveBeenCalled();
  });

  it("shows service names instead of tool slugs", async () => {
    const current = task({
      delivery: {
        channels: [
          {
            id: "ch_1",
            toolkit: "slack",
            toolSlug: "SLACK_SEND_MESSAGE",
            connectedAccountId: "ca_1",
            arguments: { channel: "#ops", text: "{task}" },
          },
        ],
      },
    });
    useTaskStore.setState({
      tasks: [current],
      deliveriesByTask: {
        task_1: [
          {
            deliveryId: "d1",
            taskId: "task_1",
            attemptId: "a1",
            channelId: "ch_1",
            toolSlug: "SLACK_SEND_MESSAGE",
            status: "delivered",
            attempts: 1,
            idempotencyKey: "k1",
            createdAtMs: 1,
          },
        ],
      },
    });

    render(<DeliveryEditor task={current} />);

    expect(await screen.findByTestId("delivery-history-task_1")).toBeInTheDocument();
    expect(screen.queryByText("SLACK_SEND_MESSAGE")).not.toBeInTheDocument();
    expect(screen.getAllByText("Slack").length).toBeGreaterThan(0);
  });
});
