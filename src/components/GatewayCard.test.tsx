import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { GatewayCard } from "./GatewayCard";

const mock = vi.hoisted(() => ({
  getGatewayStatus: vi.fn(),
  configureGateway: vi.fn(),
  rotateGatewayToken: vi.fn().mockResolvedValue(undefined),
  revealGatewayToken: vi.fn().mockResolvedValue("g".repeat(32)),
  configureDevAccess: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("../services/gateway", () => mock);

const runningStatus = {
  enabled: true,
  running: true,
  port: 9379,
  url: "ws://127.0.0.1:9379/gateway",
  connections: 1,
};

describe("GatewayCard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mock.getGatewayStatus.mockResolvedValue(runningStatus);
    mock.configureGateway.mockImplementation(async (updates) => ({
      ...runningStatus,
      ...updates,
    }));
  });

  it("renders the running status and endpoint", async () => {
    render(<GatewayCard />);
    await waitFor(() => expect(screen.getByTestId("gateway-status")).toHaveTextContent("Running"));
    expect(screen.getByText("ws://127.0.0.1:9379/gateway")).toBeInTheDocument();
    expect(screen.getByTestId("gateway-status")).toHaveTextContent("1 active connection");
  });

  it("toggles the gateway off", async () => {
    render(<GatewayCard />);
    await waitFor(() => expect(screen.getByLabelText("Enable developer automation")).toBeChecked());
    fireEvent.click(screen.getByLabelText("Enable developer automation"));
    await waitFor(() => expect(mock.configureGateway).toHaveBeenCalledWith({ enabled: false }));
  });

  it("reveals and rotates the token", async () => {
    render(<GatewayCard />);
    await waitFor(() => expect(screen.getByText("Advanced")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Advanced"));
    await waitFor(() => expect(screen.getByText("Show token")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Show token"));
    await waitFor(() =>
      expect(screen.getByTestId("revealed-gateway-token")).toHaveTextContent("g".repeat(32)),
    );

    fireEvent.click(screen.getByText("Rotate"));
    await waitFor(() => expect(mock.rotateGatewayToken).toHaveBeenCalled());
    // The revealed (now-dead) token is hidden after rotation.
    await waitFor(() =>
      expect(screen.queryByTestId("revealed-gateway-token")).not.toBeInTheDocument(),
    );
  });

  it("discloses the developer-access toggle with an honest warning", async () => {
    render(<GatewayCard />);
    await waitFor(() => expect(screen.getByText("Advanced")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Advanced"));
    const section = await waitFor(() => screen.getByTestId("dev-access-section"));
    expect(section).toHaveTextContent(/bypass Keres sessions/i);

    fireEvent.click(screen.getByLabelText("Show raw protocol endpoints on runtimes"));
    await waitFor(() => expect(mock.configureDevAccess).toHaveBeenCalledWith(true));
  });

  it("surfaces load errors with a dismissible banner", async () => {
    mock.getGatewayStatus.mockRejectedValue({
      code: "GATEWAY_TRANSPORT_ERROR",
      category: "GATEWAY",
      message: "listener unavailable",
      context: null,
      recoverable: true,
    });
    render(<GatewayCard />);
    await waitFor(() =>
      expect(screen.getByRole("alert")).toHaveTextContent("listener unavailable"),
    );
    fireEvent.click(screen.getByText("Dismiss"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
