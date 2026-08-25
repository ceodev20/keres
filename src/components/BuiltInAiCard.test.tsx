import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { BuiltInAiCard } from "./BuiltInAiCard";
import type { SidecarStatus } from "../services/agent";

const service = vi.hoisted(() => ({
  sidecarStatus: vi.fn(),
  installSidecar: vi.fn(),
  startSidecar: vi.fn(),
  stopSidecar: vi.fn(),
}));

vi.mock("../services/agent", () => service);

const idleStatus: SidecarStatus = {
  binaryInstalled: false,
  sidecarTag: null,
  models: [
    {
      id: "qwen2.5-0.5b-instruct-q4_k_m",
      label: "Qwen2.5 0.5B Instruct",
      installed: false,
      sizeBytes: 400_000_000,
    },
    {
      id: "qwen2.5-1.5b-instruct-q4_k_m",
      label: "Qwen2.5 1.5B Instruct",
      installed: false,
      sizeBytes: 1_100_000_000,
    },
  ],
  runtimeState: "idle",
  port: null,
  loadedModel: null,
};

function readyStatus(): SidecarStatus {
  return {
    ...idleStatus,
    binaryInstalled: true,
    models: idleStatus.models.map((model) => ({ ...model, installed: model.id.includes("0.5b") })),
  };
}

describe("BuiltInAiCard", () => {
  beforeEach(() => {
    Object.values(service).forEach((fn) => (fn as ReturnType<typeof vi.fn>).mockReset());
  });

  it("offers the runtime install and model downloads when nothing is installed", async () => {
    service.sidecarStatus.mockResolvedValue(idleStatus);
    render(<BuiltInAiCard />);
    expect(await screen.findByTestId("builtin-ai-card")).toBeInTheDocument();
    expect(screen.getByTestId("install-sidecar-binary")).toBeInTheDocument();
    expect(screen.getByTestId("model-install-qwen2.5-0.5b-instruct-q4_k_m")).toBeInTheDocument();
    expect(screen.getByTestId("model-install-qwen2.5-1.5b-instruct-q4_k_m")).toBeInTheDocument();
    expect(screen.queryByTestId("sidecar-toggle")).not.toBeInTheDocument();
  });

  it("shows installed badges and a Start toggle once artifacts exist", async () => {
    service.sidecarStatus.mockResolvedValue(readyStatus());
    render(<BuiltInAiCard />);
    expect(
      await screen.findByTestId("model-installed-qwen2.5-0.5b-instruct-q4_k_m"),
    ).toBeInTheDocument();
    expect(
      screen.queryByTestId("model-install-qwen2.5-0.5b-instruct-q4_k_m"),
    ).not.toBeInTheDocument();
    expect(screen.getByTestId("model-install-qwen2.5-1.5b-instruct-q4_k_m")).toBeInTheDocument();
    expect(screen.getByTestId("sidecar-toggle")).toBeInTheDocument();
  });

  it("starts the sidecar on demand", async () => {
    service.sidecarStatus
      .mockResolvedValueOnce(readyStatus())
      .mockResolvedValueOnce({ ...readyStatus(), runtimeState: "ready", port: 45231 });
    service.startSidecar.mockResolvedValue("http://127.0.0.1:45231/v1");
    render(<BuiltInAiCard />);
    fireEvent.click(await screen.findByTestId("sidecar-toggle"));
    expect(await screen.findByTestId("sidecar-running-note")).toBeInTheDocument();
    expect(service.startSidecar).toHaveBeenCalled();
  });
});
