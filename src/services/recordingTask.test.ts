import { beforeEach, describe, expect, it, vi } from "vitest";

import type { AdapterStatus, AgentSummary } from "../types";
import { resolveAgentForProfile, resolveRecordingOwner } from "./recordingTask";

const mock = vi.hoisted(() => ({
  agents: [] as AgentSummary[],
  providers: [] as AdapterStatus[],
  createAgent: vi.fn(),
  load: vi.fn(async () => undefined),
  loadProviders: vi.fn(async () => undefined),
}));

vi.mock("./agent", () => ({
  createAgent: mock.createAgent,
}));

vi.mock("../stores/agentStore", () => {
  const state = () => ({
    agents: mock.agents,
    providers: mock.providers,
    load: mock.load,
    loadProviders: mock.loadProviders,
  });
  const hook = (selector: (value: ReturnType<typeof state>) => unknown) => selector(state());
  hook.getState = () => state();
  return { useAgentStore: hook };
});

vi.mock("../stores/taskStore", () => ({
  useTaskStore: { getState: () => ({}) },
}));
vi.mock("./cloud", () => ({ moveTaskToCloud: vi.fn() }));

const google: AdapterStatus = {
  providerId: "google",
  displayName: "Google Gemini",
  streaming: false,
  configured: true,
  models: [{ id: "gemini", supportsTools: true, contextWindow: null, vision: false }],
  selectedModel: null,
  isDefault: false,
  error: null,
};

const custom: AdapterStatus = {
  providerId: "openai_compatible",
  displayName: "Custom endpoint",
  streaming: true,
  configured: true,
  models: [{ id: "deepseek-v4.1", supportsTools: true, contextWindow: null, vision: false }],
  selectedModel: "deepseek-v4.1",
  isDefault: true,
  error: null,
};

const googleRunner: AgentSummary = {
  id: "agent_google",
  name: "Old runner",
  description: "",
  profileId: "profile_1",
  providerId: "google",
  model: "gemini",
  permissionPreset: "browse_and_interact",
  approvalPolicy: {},
  createdAtMs: 1,
  updatedAtMs: 1,
} as AgentSummary;

describe("recording task runners", () => {
  beforeEach(() => {
    mock.agents = [];
    mock.providers = [google, custom];
    mock.createAgent.mockReset();
    mock.load.mockClear();
    mock.loadProviders.mockClear();
  });

  it("binds a new Describe runner to the default provider and selected model", async () => {
    mock.agents = [googleRunner];
    mock.createAgent.mockResolvedValue({ id: "agent_custom" });

    const id = await resolveAgentForProfile("profile_1", "CSV summary");

    expect(id).toBe("agent_custom");
    expect(mock.createAgent).toHaveBeenCalledWith(
      expect.objectContaining({
        profileId: "profile_1",
        providerId: "openai_compatible",
        model: "deepseek-v4.1",
      }),
    );
  });

  it("reuses an existing runner only when provider and model match", async () => {
    mock.agents = [
      {
        ...googleRunner,
        id: "agent_custom",
        providerId: "openai_compatible",
        model: "deepseek-v4.1",
      },
    ];
    const id = await resolveAgentForProfile("profile_1", "CSV summary");
    expect(id).toBe("agent_custom");
    expect(mock.createAgent).not.toHaveBeenCalled();
  });

  it("uses the default provider for replay owners too", async () => {
    mock.createAgent.mockResolvedValue({ id: "agent_custom" });
    const id = await resolveRecordingOwner({
      recordingId: "rec_1",
      name: "CSV summary",
      profileId: "profile_1",
    } as never);
    expect(id).toBe("agent_custom");
    expect(mock.createAgent).toHaveBeenCalledWith(
      expect.objectContaining({ providerId: "openai_compatible", model: "deepseek-v4.1" }),
    );
  });
});
