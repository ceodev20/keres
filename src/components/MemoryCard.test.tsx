import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { MemoryCard } from "./MemoryCard";
import { resetAgentStore, useAgentStore } from "../stores/agentStore";
import type { AgentDefinition, MemoryItem } from "../types";

const item = (overrides: Partial<MemoryItem> = {}): MemoryItem => ({
  id: "mem_1",
  agentId: "agent_1",
  kind: "preference",
  content: "Prefers concise replies",
  source: "agent",
  confidence: "inferred",
  importance: "normal",
  createdAtMs: 1_000,
  updatedAtMs: 1_000,
  lastAccessedAtMs: 1_000,
  version: 1,
  ...overrides,
});

const agent = (memoryPolicy?: AgentDefinition["memoryPolicy"]): AgentDefinition => ({
  id: "agent_1",
  name: "Assistant",
  description: "",
  profileId: "profile_1",
  providerId: "anthropic",
  model: "claude-sonnet-4-5",
  permissionPreset: "browse_and_interact",
  approvalPolicy: { preset: "balanced" },
  createdAtMs: 0,
  updatedAtMs: 0,
  limits: {
    maxSteps: 25,
    maxToolCalls: 100,
    maxRuntimeMs: 600_000,
    maxRetries: 2,
    retryDelayMs: 1_000,
  },
  observationLevel: "standard",
  memoryPolicy: memoryPolicy ?? ({ enabled: true, retention: "days_30" } as const),
});

describe("MemoryCard", () => {
  beforeEach(() => {
    resetAgentStore();
  });

  it("shows the disabled note when memory is off", () => {
    useAgentStore.setState({
      memoryByAgent: { agent_1: [] },
    });
    render(<MemoryCard agent={agent({ enabled: false, retention: "days_30" })} />);
    expect(screen.getByTestId("memory-disabled-note")).toHaveTextContent(/Memory is off/i);
    expect(screen.queryByTestId("memory-clear")).not.toBeInTheDocument();
  });

  it("renders saved items with kind and provenance metadata", async () => {
    useAgentStore.setState({
      memoryByAgent: {
        agent_1: [
          item(),
          item({
            id: "mem_2",
            source: "user",
            confidence: "explicit",
            kind: "fact",
            content: "Booking link",
          }),
        ],
      },
    });
    render(<MemoryCard agent={agent()} />);
    await waitFor(() => expect(screen.getAllByTestId(/^memory-item-/)).toHaveLength(2));
    expect(screen.getByText("Prefers concise replies")).toBeInTheDocument();
    expect(screen.getByTestId("memory-list")).toHaveTextContent("source: user · explicit");
  });

  it("shows an honest empty state when enabled with no items", () => {
    useAgentStore.setState({ memoryByAgent: { agent_1: [] } });
    render(<MemoryCard agent={agent()} />);
    expect(screen.getByTestId("memory-empty")).toHaveTextContent(/Nothing remembered yet/i);
    // The first note must be addable even with zero items; there is nothing
    // to forget yet.
    expect(screen.getByTestId("memory-add-toggle")).toBeInTheDocument();
    expect(screen.queryByTestId("memory-clear")).not.toBeInTheDocument();
  });

  it("deletes a single item through the store", async () => {
    const removeMemory = vi.fn(async () => true);
    useAgentStore.setState({
      memoryByAgent: { agent_1: [item()] },
      removeMemory,
    });
    render(<MemoryCard agent={agent()} />);
    fireEvent.click(screen.getByTestId(`memory-delete-mem_1`));
    await waitFor(() => expect(removeMemory).toHaveBeenCalledWith("agent_1", "mem_1"));
  });

  it("requires confirmation before forgetting everything", async () => {
    const clearMemory = vi.fn(async () => true);
    useAgentStore.setState({
      memoryByAgent: { agent_1: [item()] },
      clearMemory,
    });
    render(<MemoryCard agent={agent()} />);
    // Confirmation dialog is not open yet — the action has not fired.
    fireEvent.click(screen.getByTestId("memory-clear"));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toBeInTheDocument();
    expect(clearMemory).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: /Forget all/i }));
    await waitFor(() => expect(clearMemory).toHaveBeenCalledWith("agent_1"));
  });

  it("adds an explicit user note through the store", async () => {
    const addMemoryNote = vi.fn(async () => true);
    useAgentStore.setState({ memoryByAgent: { agent_1: [] }, addMemoryNote });
    render(<MemoryCard agent={agent()} />);
    fireEvent.click(screen.getByTestId("memory-add-toggle"));
    fireEvent.change(screen.getByTestId("memory-note-input"), {
      target: { value: "Always answer in English." },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(addMemoryNote).toHaveBeenCalledWith("agent_1", "Always answer in English."),
    );
  });

  it("loads memory for the agent on mount", async () => {
    const loadMemory = vi.fn(async () => {});
    useAgentStore.setState({ loadMemory });
    render(<MemoryCard agent={agent()} />);
    await waitFor(() => expect(loadMemory).toHaveBeenCalledWith("agent_1"));
  });

  it("keeps the add-note affordance hidden while memory is disabled", () => {
    useAgentStore.setState({ memoryByAgent: {} });
    render(<MemoryCard agent={agent({ enabled: false, retention: "permanent" })} />);
    expect(screen.queryByTestId("memory-add-toggle")).not.toBeInTheDocument();
  });
});
