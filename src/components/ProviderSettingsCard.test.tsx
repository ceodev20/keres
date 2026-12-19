import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ProviderSettingsCard } from "./ProviderSettingsCard";
import { useAgentStore } from "../stores/agentStore";
import { useAuthStore } from "../stores/authStore";
import { useWorkspaceStore } from "../stores/workspaceStore";
import type { TenancyOrg } from "../services/tenancy";

vi.mock("../services/tenancy", () => ({
  listTenancy: vi.fn().mockResolvedValue([]),
  updateWorkspaceSettings: vi.fn().mockResolvedValue(undefined),
}));

const ORG: TenancyOrg = {
  org: { orgId: "org_1", name: "Agency", plan: "pro" },
  role: "owner",
  workspaces: [
    {
      workspaceId: "ws_1",
      orgId: "org_1",
      name: "Client A",
      status: "active",
      personal: false,
      availability: null,
      llmRoutingMode: "managed",
      role: "manager",
      createdAtMs: 1,
      updatedAtMs: 1,
    },
  ],
};

beforeEach(() => {
  useWorkspaceStore.setState({ orgs: [ORG], selectedWorkspaceId: "ws_1", loading: false });
  useAgentStore.setState({ providers: [], providersLoaded: true });
  useAuthStore.setState({
    status: {
      signedIn: true,
      plan: "pro",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: true,
    },
  });
});

describe("ProviderSettingsCard", () => {
  it("offers only Managed AI and My own key", () => {
    render(<ProviderSettingsCard />);
    expect(screen.getByTestId("ai-mode-managed")).toHaveAttribute("aria-checked", "true");
    expect(screen.getByTestId("ai-mode-byok")).toHaveAttribute("aria-checked", "false");
    expect(screen.getByTestId("ai-managed-note")).toHaveTextContent(/no provider key/i);
    expect(screen.queryByText(/private ai/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/zero retention/i)).not.toBeInTheDocument();
  });

  it("opens the provider modal when My own key has no provider", () => {
    render(<ProviderSettingsCard />);
    fireEvent.click(screen.getByTestId("ai-mode-byok"));
    expect(screen.getByTestId("ai-byok-panel")).toBeInTheDocument();
    expect(screen.getByTestId("provider-grid")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("provider-choice-openai"));
    expect(screen.getByTestId("provider-manage-panel-openai")).toBeInTheDocument();
  });

  it("shows connected providers and never requires reconnecting", () => {
    useAgentStore.setState({
      providers: [
        {
          providerId: "openai",
          displayName: "OpenAI",
          streaming: true,
          configured: true,
          models: [],
          selectedModel: "gpt-test",
          error: null,
        },
      ],
      providersLoaded: true,
    });
    render(<ProviderSettingsCard />);
    fireEvent.click(screen.getByTestId("ai-mode-byok"));
    expect(screen.getByTestId("setting-provider-openai")).toHaveTextContent(/connected and ready/i);
    expect(screen.queryByTestId("setting-add-provider")).toBeInTheDocument();
  });
});
