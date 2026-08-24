import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { McpCard } from "./McpCard";
import { useMcpStore } from "../stores/mcpStore";

const mock = vi.hoisted(() => ({
  getMcpStatus: vi.fn(),
  configureMcp: vi.fn(),
  rotateMcpToken: vi.fn().mockResolvedValue(undefined),
  revealMcpToken: vi.fn().mockResolvedValue("a".repeat(32)),
}));

vi.mock("../services/mcp", () => mock);

const runningStatus = {
  enabled: true,
  running: true,
  port: 9378,
  url: "http://127.0.0.1:9378/mcp",
  defaultPreset: "browse_and_interact" as const,
  connections: 2,
};

describe("McpCard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    // The real store keeps revealed tokens across tests in this file.
    useMcpStore.setState({ revealedToken: null, status: null, error: null });
    mock.getMcpStatus.mockResolvedValue(runningStatus);
    mock.configureMcp.mockImplementation(async (updates) => ({
      ...runningStatus,
      ...updates,
    }));
  });

  function stubClipboard() {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    return writeText;
  }

  it("renders the running status and endpoint", async () => {
    render(<McpCard />);
    await waitFor(() => expect(screen.getByTestId("mcp-status")).toHaveTextContent("Running"));
    expect(screen.getByText("http://127.0.0.1:9378/mcp")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /browse & interact/i })).toBeChecked();
  });

  it("shows the AI setup assistant when enabled and defaults to the agent path", async () => {
    render(<McpCard />);
    await waitFor(() => expect(screen.getByTestId("mcp-setup-assistant")).toBeInTheDocument());
    expect(screen.getByTestId("mcp-agent-pane")).toBeInTheDocument();
    expect(screen.getByTestId("mcp-prompt-preview")).toHaveTextContent("http://127.0.0.1:9378/mcp");
    expect(screen.getByTestId("mcp-prompt-preview")).toHaveTextContent("Browse & interact");
  });

  it("copies the setup prompt with the live token filled in", async () => {
    const writeText = stubClipboard();
    render(<McpCard />);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Copy setup prompt" })).toBeInTheDocument(),
    );

    fireEvent.click(screen.getByRole("button", { name: "Copy setup prompt" }));

    await waitFor(() => expect(mock.revealMcpToken).toHaveBeenCalled());
    await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1));
    const prompt = writeText.mock.calls[0][0] as string;
    expect(prompt).toContain("Connect to my Keres browser automation server");
    expect(prompt).toContain("http://127.0.0.1:9378/mcp");
    // The token fetched during the copy action lands in the clipboard text.
    expect(prompt).toContain(`Access token: ${"a".repeat(32)}`);
    expect(prompt).toContain('"Browse & interact"');
  });

  it("switches to the manual pane with a copyable client config", async () => {
    const writeText = stubClipboard();
    render(<McpCard />);
    await waitFor(() => expect(screen.getByTestId("mcp-tab-manual")).toBeInTheDocument());
    // Token auto-reveals before any user action.
    await waitFor(() =>
      expect(screen.getByTestId("revealed-token")).toHaveTextContent(`a${"a".repeat(31)}`),
    );

    fireEvent.click(screen.getByTestId("mcp-tab-manual"));
    expect(screen.getByTestId("mcp-manual-pane")).toBeInTheDocument();
    // The snippet carries the live token, not a placeholder.
    await waitFor(() =>
      expect(screen.getByTestId("mcp-http-snippet")).toHaveTextContent(`Bearer ${"a".repeat(32)}`),
    );
    expect(screen.getByTestId("mcp-http-snippet")).toHaveTextContent("http://127.0.0.1:9378/mcp");

    fireEvent.click(screen.getByRole("button", { name: "Copy config" }));
    await waitFor(() => expect(writeText).toHaveBeenCalled());
    expect(writeText.mock.calls[0][0]).toContain('"mcpServers"');
  });

  it("hides the assistant while AI access is disabled", async () => {
    mock.getMcpStatus.mockResolvedValue({ ...runningStatus, enabled: false });
    render(<McpCard />);
    await waitFor(() => expect(screen.getByTestId("mcp-status")).toBeInTheDocument());
    expect(screen.queryByTestId("mcp-setup-assistant")).not.toBeInTheDocument();
  });

  it("applies a permission preset through the service", async () => {
    render(<McpCard />);
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: /observe only/i })).toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole("radio", { name: /observe only/i }));
    await waitFor(() => expect(mock.configureMcp).toHaveBeenCalledWith({ preset: "observe_only" }));
  });

  it("toggles the server off", async () => {
    render(<McpCard />);
    await waitFor(() => expect(screen.getByLabelText("Enable AI access")).toBeChecked());
    fireEvent.click(screen.getByLabelText("Enable AI access"));
    await waitFor(() => expect(mock.configureMcp).toHaveBeenCalledWith({ enabled: false }));
  });

  it("shows the access token by default with copy and rotate - no Advanced drawer", async () => {
    render(<McpCard />);
    // Visible without any click: it belongs to this machine.
    await waitFor(() =>
      expect(screen.getByTestId("revealed-token")).toHaveTextContent("a".repeat(32)),
    );
    expect(screen.queryByText("Advanced")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Show token" })).not.toBeInTheDocument();

    stubClipboard();
    fireEvent.click(screen.getByTestId("copy-token"));
    await waitFor(() => expect(screen.getByText("Copied!")).toBeInTheDocument());

    fireEvent.click(screen.getByRole("button", { name: "New token" }));
    await waitFor(() => expect(mock.rotateMcpToken).toHaveBeenCalled());
    // Rotation re-fetches and keeps a token on screen.
    await waitFor(() =>
      expect(screen.getByTestId("revealed-token")).toHaveTextContent("a".repeat(32)),
    );
  });

  it("surfaces load errors with a dismissible banner", async () => {
    mock.getMcpStatus.mockRejectedValue({
      code: "MCP_TRANSPORT_ERROR",
      category: "MCP",
      message: "listener unavailable",
      context: null,
      recoverable: true,
    });
    render(<McpCard />);
    await waitFor(() =>
      expect(screen.getByRole("alert")).toHaveTextContent("listener unavailable"),
    );
    fireEvent.click(screen.getByText("Dismiss"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
