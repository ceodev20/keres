import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AppShell } from "./AppShell";

const mock = vi.hoisted(() => ({
  state: {
    appInfo: {
      name: "Keres",
      version: "0.1.0",
      platform: {
        os: "windows",
        arch: "x86_64",
        family: "windows",
        runtimeDir: "C:\\data\\runtimes",
      },
    },
    health: null,
    paths: [],
    config: null as null | { developerAccess: { developerMode: boolean } },
    loading: false,
    error: null as string | null,
    load: vi.fn(),
  },
  runtimeState: {
    runtimes: [] as { state: string }[],
    loading: false,
    busyId: null,
    error: null,
    load: vi.fn(),
    create: vi.fn(),
    start: vi.fn(),
    stop: vi.fn(),
    restart: vi.fn(),
    clearError: vi.fn(),
  },
}));

vi.mock("../stores/appStore", () => ({
  useAppStore: (selector: (state: typeof mock.state) => unknown) => selector(mock.state),
}));

vi.mock("../stores/runtimeStore", () => ({
  useRuntimeStore: (selector: (state: typeof mock.runtimeState) => unknown) =>
    selector(mock.runtimeState),
  initRuntimeEvents: vi.fn(),
}));

vi.mock("../stores/activityStore", () => ({
  initActivityFeed: vi.fn(),
}));

vi.mock("../stores/profileStore", () => {
  const state = {
    profiles: [],
    busyId: null,
    error: null,
    cloudConflict: null,
    launch: vi.fn(),
    resolveCloudConflict: vi.fn(),
    dismissCloudConflict: vi.fn(),
    flushPendingCloudUploads: vi.fn(),
  };
  const hook = (selector?: (s: typeof state) => unknown) => (selector ? selector(state) : state);
  return { useProfileStore: hook, initProfileEvents: vi.fn() };
});

vi.mock("./ActivityRail", () => ({
  ActivityRail: ({ onCollapse }: { onCollapse: () => void }) => (
    <aside data-testid="activity-rail">
      <button type="button" data-testid="activity-rail-collapse" onClick={onCollapse}>
        collapse
      </button>
    </aside>
  ),
}));

vi.mock("../stores/agentStore", () => ({
  useAgentStore: () => [],
}));

vi.mock("../stores/taskStore", () => ({
  useTaskStore: () => [],
}));

vi.mock("../stores/humanRecorderOverlayStore", () => ({
  useHumanRecorderOverlay: () => vi.fn(),
}));

describe("AppShell", () => {
  beforeEach(() => {
    mock.state.error = null;
    mock.state.config = null;
    mock.runtimeState.runtimes = [];
  });

  function renderShell() {
    return render(
      <MemoryRouter>
        <AppShell />
      </MemoryRouter>,
    );
  }

  it("renders the agency-first navigation without developer entries", () => {
    renderShell();

    expect(screen.getByText("Home")).toBeInTheDocument();
    expect(screen.getByText("Profiles")).toBeInTheDocument();
    expect(screen.getByText("Browser engines")).toBeInTheDocument();
    expect(screen.getByText("Tasks")).toBeInTheDocument();
    expect(screen.queryByText("Guide")).not.toBeInTheDocument();
    expect(screen.getByText("Docs")).toBeInTheDocument();
    expect(screen.getByText("Contact")).toBeInTheDocument();
    expect(screen.queryByText("Activity")).not.toBeInTheDocument();
    // Settings is a normal-user surface, never filed under "Developer".
    expect(screen.getByText("Settings")).toBeInTheDocument();
    expect(screen.queryByText("Diagnostics")).not.toBeInTheDocument();
    expect(screen.queryByText("Developer")).not.toBeInTheDocument();
    expect(screen.queryByTestId("developer-nav")).not.toBeInTheDocument();
    expect(screen.getByText("Keres v0.1.0")).toBeInTheDocument();
  });

  it("reveals Diagnostics in an Advanced tools group when Developer Mode is on", () => {
    mock.state.config = { developerAccess: { developerMode: true } };

    renderShell();

    expect(screen.getByTestId("developer-nav")).toBeInTheDocument();
    expect(screen.getByText("Advanced tools")).toBeInTheDocument();
    expect(screen.getByText("Diagnostics")).toBeInTheDocument();
  });

  it("highlights Settings with the same active style as primary navigation", () => {
    render(
      <MemoryRouter initialEntries={["/settings"]}>
        <AppShell />
      </MemoryRouter>,
    );

    const link = screen.getByText("Settings").closest("a");
    expect(link?.className).toContain("bg-brand-gradient");
    expect(link?.className).toContain("text-white");
  });

  it("shows the activity rail by default and collapses it on demand", () => {
    window.localStorage.removeItem("keres.railOpen");
    renderShell();

    expect(screen.getByTestId("activity-rail")).toBeInTheDocument();
    expect(screen.queryByTestId("activity-rail-expand")).not.toBeInTheDocument();

    fireEvent.click(screen.getByTestId("activity-rail-collapse"));
    expect(screen.queryByTestId("activity-rail")).not.toBeInTheDocument();
    expect(screen.getByTestId("activity-rail-expand")).toBeInTheDocument();
    expect(window.localStorage.getItem("keres.railOpen")).toBe("0");
  });

  it("renders the theme switcher with system selected by default", () => {
    renderShell();

    const group = screen.getByRole("radiogroup", { name: "Theme" });
    expect(group).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Light theme" })).toHaveAttribute(
      "aria-checked",
      "false",
    );
    expect(screen.getByRole("radio", { name: "System theme" })).toBeVisible();
  });

  it("shows an error banner when the runtime reports an error", () => {
    mock.state.error = "storage failed";

    renderShell();

    expect(screen.getByRole("alert")).toHaveTextContent("storage failed");
  });

  it("shows a live-browser chip when a browser is running", () => {
    mock.runtimeState.runtimes = [{ state: "RUNNING" }];

    renderShell();

    expect(screen.getByText("1 live")).toBeInTheDocument();
  });

  it("opens the command bar from the top bar", async () => {
    renderShell();

    fireEvent.click(screen.getByTestId("command-bar-trigger"));
    await waitFor(() => expect(screen.getByTestId("command-input")).toHaveFocus());
    expect(screen.getByTestId("command-bar")).toBeInTheDocument();

    fireEvent.keyDown(screen.getByTestId("command-input"), { key: "Escape" });
    expect(screen.queryByTestId("command-bar")).not.toBeInTheDocument();
  });
});
