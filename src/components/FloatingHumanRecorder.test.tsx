import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { FloatingHumanRecorder } from "./FloatingHumanRecorder";
import type { ProfileDescriptor } from "../types";

const navigateMock = vi.fn();

vi.mock("react-router-dom", () => ({
  useNavigate: () => navigateMock,
}));

vi.mock("./HumanRecorder", () => ({
  HumanRecorder: () => <div data-testid="human-recorder" />,
}));

const overlayState = {
  open: true,
  profileId: null as string | null,
  minimized: false,
  position: { x: 24, y: 24 },
  openFor: vi.fn(),
  close: vi.fn(),
  toggleMinimize: vi.fn(),
  setPosition: vi.fn(),
};

vi.mock("../stores/humanRecorderOverlayStore", () => ({
  useHumanRecorderOverlay: (selector?: (s: typeof overlayState) => unknown) =>
    selector ? selector(overlayState) : overlayState,
}));

const profileState = {
  profiles: [] as ProfileDescriptor[],
  launch: vi.fn(async () => {}),
  busyId: null as string | null,
};

vi.mock("../stores/profileStore", () => ({
  useProfileStore: (selector?: (s: typeof profileState) => unknown) =>
    selector ? selector(profileState) : profileState,
}));

vi.mock("../stores/runtimeStore", () => ({
  useRuntimeStore: () => [],
}));

// Recorder session bootstrap: instant session + page, no backend.
vi.mock("../services/session", () => ({
  listSessions: vi.fn(async () => [{ sessionId: "sess_1", runtimeId: "runtime_live" }]),
  createSession: vi.fn(async () => ({ sessionId: "sess_1" })),
  listPages: vi.fn(async () => [{ pageId: "page_1" }]),
  createPage: vi.fn(async () => ({ pageId: "page_1" })),
}));

function profile(id: string, status: ProfileDescriptor["status"]): ProfileDescriptor {
  return {
    id,
    name: id,
    engine: "chromium",
    environment: "standard",
    status,
    runtimeId: status === "RUNNING" ? `runtime_${id}` : null,
    headless: false,
    network: { mode: "direct", proxy: null },
    createdAtMs: 0,
    updatedAtMs: 0,
  } as unknown as ProfileDescriptor;
}

describe("FloatingHumanRecorder profile entry", () => {
  beforeEach(() => {
    overlayState.open = true;
    overlayState.profileId = null;
    profileState.profiles = [];
    profileState.busyId = null;
    navigateMock.mockClear();
    overlayState.close.mockClear();
    profileState.launch.mockClear();
  });

  it("settles on the running profile without asking", async () => {
    profileState.profiles = [profile("stopped", "STOPPED"), profile("live", "RUNNING")];
    render(<FloatingHumanRecorder />);
    await waitFor(() => expect(screen.getByLabelText("Recording profile")).toHaveValue("live"));
    expect(await screen.findByTestId("human-recorder")).toBeInTheDocument();
  });

  it("offers profile creation when none exist", () => {
    render(<FloatingHumanRecorder />);
    expect(screen.getByTestId("recorder-no-profiles")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("recorder-create-profile"));
    expect(overlayState.close).toHaveBeenCalled();
    expect(navigateMock).toHaveBeenCalledWith("/profiles?new=1");
  });

  it("launches a stopped profile in one click", async () => {
    profileState.profiles = [profile("idle", "STOPPED")];
    render(<FloatingHumanRecorder />);
    const launch = await screen.findByTestId("recorder-launch-profile");
    fireEvent.click(launch);
    expect(profileState.launch).toHaveBeenCalledWith("idle");
  });
});
