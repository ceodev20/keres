import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  ConnectProviderFields,
  ConnectProviderModal,
  ProviderGrid,
  ProviderManagePanel,
} from "./ProviderConnect";
import { resetAgentStore, useAgentStore } from "../stores/agentStore";
import type { AdapterStatus } from "../types";

const service = vi.hoisted(() => ({
  configureProvider: vi.fn(),
  setProviderBaseUrl: vi.fn(),
  setProviderModel: vi.fn(),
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
    selectedModel: null,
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

  it("marks a saved-but-unreachable runtime as not reachable, never connected", () => {
    // Ollama "connected" with no server running: placeholder saved, live
    // probe refused. The grid must not claim a saved key, let alone a
    // connection.
    useAgentStore.setState({
      providers: [
        { ...status("ollama_local", true), error: "connection refused by localhost:11434" },
      ],
    });
    render(<ProviderGrid selected={null} onSelect={() => undefined} />);
    const tile = screen.getByTestId("provider-choice-ollama_local");
    expect(tile).toHaveTextContent("not reachable");
    expect(tile).not.toHaveTextContent("key saved");
  });
});

describe("ConnectProviderModal", () => {
  beforeEach(() => {
    resetAgentStore();
    Object.values(service).forEach((fn) => (fn as ReturnType<typeof vi.fn>).mockReset());
  });

  it("manages a cloud provider: save key, then test separately", async () => {
    render(<ConnectProviderModal open onClose={() => undefined} />);
    fireEvent.click(screen.getByTestId("provider-choice-openrouter"));
    const keyInput = await screen.findByTestId("provider-key-openrouter");
    const save = screen.getByTestId("provider-save-openrouter");
    expect(save).toBeDisabled();
    fireEvent.change(keyInput, { target: { value: "sk-or-test" } });
    expect(save).toBeEnabled();

    service.configureProvider.mockResolvedValue(undefined);
    service.providerStatus.mockResolvedValue([]);
    fireEvent.click(save);

    await waitFor(() =>
      expect(service.configureProvider).toHaveBeenCalledWith("openrouter", "sk-or-test"),
    );
    expect(await screen.findByText(/Test the connection below/i)).toBeInTheDocument();
    // No URL override is touched for a built-in endpoint.
    expect(service.setProviderBaseUrl).not.toHaveBeenCalled();
  });

  it("needs only a click for a local runtime — no key field at all", async () => {
    render(<ConnectProviderModal open initialKind="ollama_local" onClose={() => undefined} />);
    expect(screen.queryByTestId("provider-key-ollama_local")).not.toBeInTheDocument();
    expect(screen.getByTestId("provider-manage-panel-ollama_local")).toHaveTextContent(
      /this machine/i,
    );

    service.configureProvider.mockResolvedValue(undefined);
    service.providerStatus.mockResolvedValue([]);
    fireEvent.click(screen.getByTestId("provider-save-ollama_local"));

    await waitFor(() => expect(service.configureProvider).toHaveBeenCalledWith("ollama_local", ""));
  });

  it("requires URL and key before enabling save for custom endpoints", async () => {
    render(<ConnectProviderModal open initialKind="openai_compatible" onClose={() => undefined} />);
    const save = screen.getByTestId("provider-save-openai_compatible");
    expect(save).toBeDisabled();

    fireEvent.change(await screen.findByTestId("provider-url-openai_compatible"), {
      target: { value: "http://127.0.0.1:8080/v1" },
    });
    expect(save).toBeDisabled();
    fireEvent.change(screen.getByTestId("provider-key-openai_compatible"), {
      target: { value: "k" },
    });
    expect(save).toBeEnabled();

    service.configureProvider.mockResolvedValue(undefined);
    service.setProviderBaseUrl.mockResolvedValue(undefined);
    service.providerStatus.mockResolvedValue([]);
    fireEvent.click(save);
    await waitFor(() =>
      expect(service.configureProvider).toHaveBeenCalledWith("openai_compatible", "k"),
    );
    expect(service.setProviderBaseUrl).toHaveBeenCalledWith(
      "openai_compatible",
      "http://127.0.0.1:8080/v1",
    );
  });
});

describe("ProviderManagePanel", () => {
  beforeEach(() => {
    resetAgentStore();
    Object.values(service).forEach((fn) => (fn as ReturnType<typeof vi.fn>).mockReset());
  });

  function renderPanel() {
    useAgentStore.setState({ providers: [status("anthropic", true)] });
    return render(<ProviderManagePanel status={status("anthropic", true)} />);
  }

  it("replaces the saved key with explicit feedback", async () => {
    renderPanel();
    expect(screen.getByTestId("provider-connected-note-anthropic")).toBeInTheDocument();
    fireEvent.change(screen.getByTestId("provider-key-anthropic"), {
      target: { value: "sk-new-key" },
    });
    service.configureProvider.mockResolvedValue(undefined);
    service.providerStatus.mockResolvedValue([]);
    fireEvent.click(screen.getByTestId("provider-save-anthropic"));
    await waitFor(() =>
      expect(service.configureProvider).toHaveBeenCalledWith("anthropic", "sk-new-key"),
    );
    expect(await screen.findByText(/replaces the previous key/i)).toBeInTheDocument();
  });

  it("tests the saved connection as a separate step", async () => {
    renderPanel();
    service.testProvider.mockResolvedValue(["a", "b"]);
    fireEvent.click(screen.getByTestId("provider-test-anthropic"));
    await waitFor(() => expect(service.testProvider).toHaveBeenCalledWith("anthropic"));
    expect(await screen.findByTestId("provider-test-result-anthropic")).toHaveTextContent(
      /Connection ready/,
    );
  });

  it("disconnects only after confirmation", async () => {
    renderPanel();
    service.disconnectProvider.mockResolvedValue(undefined);
    fireEvent.click(screen.getByTestId("provider-disconnect-anthropic"));
    expect(service.disconnectProvider).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Yes, disconnect" }));
    await waitFor(() => expect(service.disconnectProvider).toHaveBeenCalledWith("anthropic"));
  });

  it("saves the chosen model so runs stop guessing from the catalog", async () => {
    const many = status("openrouter", true);
    many.models = [
      { id: "flagship", supportsTools: true, contextWindow: null, vision: false },
      { id: "cheap", supportsTools: true, contextWindow: null, vision: false },
    ];
    useAgentStore.setState({ providers: [many] });
    render(<ProviderManagePanel status={many} />);
    fireEvent.change(screen.getByTestId("provider-model-openrouter"), {
      target: { value: "cheap" },
    });
    service.setProviderModel.mockResolvedValue(undefined);
    service.providerStatus.mockResolvedValue([]);
    fireEvent.click(screen.getByTestId("provider-save-model-openrouter"));
    await waitFor(() =>
      expect(service.setProviderModel).toHaveBeenCalledWith("openrouter", "cheap"),
    );
  });

  it("shows the stored choice as the selected model", () => {
    const chosen = status("openrouter", true);
    chosen.models = [{ id: "cheap", supportsTools: true, contextWindow: null, vision: false }];
    chosen.selectedModel = "cheap";
    useAgentStore.setState({ providers: [chosen] });
    render(<ProviderManagePanel status={chosen} />);
    expect(screen.getByTestId("provider-model-openrouter")).toHaveValue("cheap");
  });

  it("never shows the Connected note for a saved-but-unreachable runtime", () => {
    const dead = status("ollama_local", true);
    dead.error = "connection refused by localhost:11434 — is Ollama running?";
    useAgentStore.setState({ providers: [dead] });
    render(<ProviderManagePanel status={dead} />);
    expect(screen.queryByTestId("provider-connected-note-ollama_local")).not.toBeInTheDocument();
    expect(screen.getByTestId("provider-unreachable-note-ollama_local")).toHaveTextContent(
      /can't reach it/,
    );
    // The probe error itself is still shown so the user knows why.
    expect(screen.getByText(/is Ollama running/)).toBeInTheDocument();
  });
});

describe("ConnectProviderFields", () => {
  beforeEach(() => {
    resetAgentStore();
    Object.values(service).forEach((fn) => (fn as ReturnType<typeof vi.fn>).mockReset());
  });

  it("walks paste-one-key → connected for a cloud provider (wizard inline path)", async () => {
    render(<ConnectProviderFields kind="openrouter" />);
    const save = screen.getByTestId("connect-save-openrouter");
    expect(save).toBeDisabled();
    fireEvent.change(screen.getByTestId("connect-key-openrouter"), {
      target: { value: "sk-or-test" },
    });

    service.configureProvider.mockResolvedValue(undefined);
    service.testProvider.mockResolvedValue(["a", "b", "c"]);
    fireEvent.click(save);

    await waitFor(() =>
      expect(screen.getByTestId("connect-result-openrouter")).toHaveTextContent(
        /Connected · 3 models/,
      ),
    );
    expect(service.configureProvider).toHaveBeenCalledWith("openrouter", "sk-or-test");
    // No URL override is touched for a built-in endpoint.
    expect(service.setProviderBaseUrl).not.toHaveBeenCalled();
  });

  it("keeps save disabled for a cloud provider until a key is pasted", () => {
    render(<ConnectProviderFields kind="deepseek" />);
    const save = screen.getByTestId("connect-save-deepseek");
    expect(save).toBeDisabled();
    // Selecting DeepSeek alone must never attempt an empty-key connect.
    fireEvent.change(screen.getByTestId("connect-key-deepseek"), {
      target: { value: "sk-ds-abc123" },
    });
    expect(save).toBeEnabled();
  });
});
