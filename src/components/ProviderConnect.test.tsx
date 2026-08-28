import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ConnectProviderModal, ProviderGrid } from "./ProviderConnect";
import { resetAgentStore, useAgentStore } from "../stores/agentStore";
import type { AdapterStatus } from "../types";

const service = vi.hoisted(() => ({
  configureProvider: vi.fn(),
  setProviderBaseUrl: vi.fn(),
  testProvider: vi.fn(),
  disconnectProvider: vi.fn(),
  providerStatus: vi.fn(async () => [] as never[]),
}));

vi.mock("../services/agent", () => service);

function status(id: AdapterStatus["providerId"], configured = false): AdapterStatus {
  return {
    providerId: id,
    displayName: id,
    streaming: false,
    configured,
    models: configured
      ? [{ id: "m-1", supportsTools: true, contextWindow: null, vision: false }]
      : [],
    error: null,
  };
}

describe("ProviderGrid", () => {
  beforeEach(() => {
    resetAgentStore();
    Object.values(service).forEach((fn) => (fn as ReturnType<typeof vi.fn>).mockReset());
  });

  it("groups popular, local and custom choices with connection state", () => {
    useAgentStore.setState({
      providers: [status("openai", true), status("anthropic")],
    });
    render(<ProviderGrid selected={null} onSelect={() => undefined} />);
    expect(screen.getByTestId("provider-group-popular")).toBeInTheDocument();
    expect(screen.getByTestId("provider-group-on-this-machine")).toBeInTheDocument();
    // Connected providers show a saved-key badge…
    const openai = screen.getByTestId("provider-choice-openai");
    expect(openai).toHaveTextContent("key saved");
    // …unconfigured ones do not.
    expect(screen.getByTestId("provider-choice-anthropic")).not.toHaveTextContent("key saved");
  });

  it("filters by search across labels and taglines", () => {
    render(<ProviderGrid selected={null} onSelect={() => undefined} />);
    fireEvent.change(screen.getByTestId("provider-search"), {
      target: { value: "ollama" },
    });
    expect(screen.getByTestId("provider-choice-ollama_cloud")).toBeInTheDocument();
    expect(screen.getByTestId("provider-choice-ollama_local")).toBeInTheDocument();
    expect(screen.queryByTestId("provider-choice-openai")).not.toBeInTheDocument();
  });

  it("reports selection without saving anything", () => {
    const onSelect = vi.fn();
    render(<ProviderGrid selected={null} onSelect={onSelect} />);
    fireEvent.click(screen.getByTestId("provider-choice-groq"));
    expect(onSelect).toHaveBeenCalledWith("groq");
    expect(service.configureProvider).not.toHaveBeenCalled();
  });

  it("renders the detail slot directly beneath the selected tile", () => {
    render(
      <ProviderGrid
        selected="groq"
        onSelect={() => undefined}
        detail={(kind) => <p data-testid={`detail-${kind}`}>details for {kind}</p>}
      />,
    );
    const detail = screen.getByTestId("detail-groq");
    // Same group container as the selected tile: the panel is adjacent, not
    // pushed below the whole grid.
    const group = screen.getByTestId("provider-group-popular");
    expect(group).toContainElement(detail);
    expect(screen.queryByTestId("detail-openai")).not.toBeInTheDocument();
  });

  it("renders no detail slot when nothing is selected", () => {
    render(
      <ProviderGrid
        selected={null}
        onSelect={() => undefined}
        detail={(kind) => <p data-testid={`detail-${kind}`} />}
      />,
    );
    expect(screen.queryByTestId(/^detail-/)).not.toBeInTheDocument();
  });
});

describe("ConnectProviderModal", () => {
  beforeEach(() => {
    resetAgentStore();
    Object.values(service).forEach((fn) => (fn as ReturnType<typeof vi.fn>).mockReset());
  });

  it("walks choose → paste-one-key → connected for a cloud provider", async () => {
    render(<ConnectProviderModal open onClose={() => undefined} />);
    fireEvent.click(screen.getByTestId("provider-choice-openrouter"));
    const keyInput = await screen.findByTestId("connect-key-openrouter");
    fireEvent.change(keyInput, { target: { value: "sk-or-test" } });

    service.configureProvider.mockResolvedValue(undefined);
    service.testProvider.mockResolvedValue(["a", "b", "c"]);
    fireEvent.click(screen.getByTestId("connect-save-openrouter"));

    await waitFor(() =>
      expect(screen.getByTestId("connect-result-openrouter")).toHaveTextContent(
        /Connected · 3 models/,
      ),
    );
    expect(service.configureProvider).toHaveBeenCalledWith("openrouter", "sk-or-test");
    // No URL override is touched for a built-in endpoint.
    expect(service.setProviderBaseUrl).not.toHaveBeenCalled();
  });

  it("needs only a click for a local runtime — no key field at all", async () => {
    render(<ConnectProviderModal open initialKind="ollama_local" onClose={() => undefined} />);
    expect(screen.queryByTestId("connect-key-ollama_local")).not.toBeInTheDocument();
    expect(screen.getByTestId(/local-note-ollama_local/)).toHaveTextContent(/this machine/i);

    service.configureProvider.mockResolvedValue(undefined);
    service.setProviderBaseUrl.mockResolvedValue(undefined);
    service.testProvider.mockResolvedValue(["llama3"]);
    fireEvent.click(screen.getByTestId("connect-save-ollama_local"));

    await waitFor(() => expect(service.configureProvider).toHaveBeenCalledWith("ollama_local", ""));
    // Clears overrides so the built-in localhost endpoint applies.
    expect(service.setProviderBaseUrl).toHaveBeenCalledWith("ollama_local", null);
  });

  it("requires an endpoint URL before enabling save for custom endpoints", async () => {
    render(<ConnectProviderModal open initialKind="openai_compatible" onClose={() => undefined} />);
    const save = screen.getByTestId("connect-save-openai_compatible");
    expect(save).toBeDisabled();

    fireEvent.change(await screen.findByTestId("connect-url-openai_compatible"), {
      target: { value: "http://127.0.0.1:8080/v1" },
    });
    fireEvent.change(await screen.findByTestId("connect-key-openai_compatible"), {
      target: { value: "k" },
    });
    expect(save).toBeEnabled();

    service.configureProvider.mockResolvedValue(undefined);
    service.testProvider.mockRejectedValue({ code: "PROVIDER_NETWORK_ERROR", message: "refused" });
    fireEvent.click(save);
    await waitFor(() => expect(useAgentStore.getState().error).toMatch(/refused/i));
    // The key WAS stored — honest failure state, refresh happened.
    expect(service.configureProvider).toHaveBeenCalled();
  });

  it("keeps save disabled for a cloud provider until a key is pasted", () => {
    render(<ConnectProviderModal open initialKind="deepseek" onClose={() => undefined} />);
    const save = screen.getByTestId("connect-save-deepseek");
    expect(save).toBeDisabled();
    // Selecting DeepSeek alone must never attempt an empty-key connect.
    fireEvent.change(screen.getByTestId("connect-key-deepseek"), {
      target: { value: "sk-ds-abc123" },
    });
    expect(save).toBeEnabled();
  });

  it("shows an already-connected note and disconnects on request", async () => {
    useAgentStore.setState({ providers: [status("anthropic", true)] });
    render(<ConnectProviderModal open initialKind="anthropic" onClose={() => undefined} />);
    expect(screen.getByTestId("already-connected-note")).toBeInTheDocument();
    service.disconnectProvider.mockResolvedValue(undefined);
    fireEvent.click(screen.getByTestId("disconnect-provider"));
    await waitFor(() => expect(service.disconnectProvider).toHaveBeenCalledWith("anthropic"));
  });
});
