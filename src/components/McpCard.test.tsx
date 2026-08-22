import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { McpCard } from "./McpCard";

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
    mock.getMcpStatus.mockResolvedValue(runningStatus);
    mock.configureMcp.mockImplementation(async (updates) => ({
      ...runningStatus,
      ...updates,
    }));
  });

  it("renders the running status and endpoint", async () => {
    render(<McpCard />);
    await waitFor(() => expect(screen.getByTestId("mcp-status")).toHaveTextContent("Running"));
    expect(screen.getByText("http://127.0.0.1:9378/mcp")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /browse & interact/i })).toBeChecked();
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

  it("reveals and rotates the token", async () => {
    render(<McpCard />);
    await waitFor(() => expect(screen.getByText("Advanced")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Advanced"));
    await waitFor(() => expect(screen.getByText("Show token")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Show token"));
    await waitFor(() =>
      expect(screen.getByTestId("revealed-token")).toHaveTextContent("a".repeat(32)),
    );

    fireEvent.click(screen.getByText("Rotate"));
    await waitFor(() => expect(mock.rotateMcpToken).toHaveBeenCalled());
    // The revealed (now-dead) token is hidden after rotation.
    await waitFor(() => expect(screen.queryByTestId("revealed-token")).not.toBeInTheDocument());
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
