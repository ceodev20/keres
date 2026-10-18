import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AutomationConsole } from "./AutomationConsole";
import type { PageModel, PageSnapshot, SessionDescriptor } from "../types";

const mock = vi.hoisted(() => {
  const session: SessionDescriptor = {
    sessionId: "session_1",
    runtimeId: "runtime_1",
    profileId: null,
    engine: "chromium",
    state: "ACTIVE",
    owner: { type: "user", id: null },
    capabilities: {
      engine: "chromium",
      protocol: "cdp",
      pageOps: true,
      navigationEvents: true,
      webdriverDisclosure: false,
      webdriverValue: false,
    },
    pageCount: 1,
    createdAtMs: 0,
    startedAtMs: 1,
    lastActivityAtMs: 2,
  };
  const page: PageModel = {
    pageId: "page_1",
    sessionId: "session_1",
    nativeId: "target-1",
    url: "https://example.com",
    title: "Example",
    state: "READY",
    createdAtMs: 1,
  };
  const snapshot: PageSnapshot = {
    pageId: "page_1",
    url: "https://example.com",
    title: "Example",
    truncated: false,
    elements: [
      {
        refId: "el_1",
        tag: "input",
        role: "textbox",
        name: null,
        text: null,
        value: null,
        states: { visible: true, enabled: true, checked: false, editable: true },
        attributes: { placeholder: "Search" },
        selector: "body > input:nth-of-type(1)",
        children: [],
      },
      {
        refId: "el_2",
        tag: "button",
        role: "button",
        name: "Go",
        text: "Go",
        value: null,
        states: { visible: true, enabled: true, checked: false, editable: false },
        attributes: {},
        selector: "body > button:nth-of-type(1)",
        children: [],
      },
    ],
  };
  const state: {
    capabilities: Record<
      string,
      {
        engine: string;
        protocol: string;
        capabilities: { name: string; support: string; note: string | null }[];
      }
    >;
    snapshots: Record<string, PageSnapshot | null>;
    screenshots: Record<string, { mime: string; base64: string } | null>;
    lastResult: Record<string, unknown>;
    busy: string | null;
    error: string | null;
    loadCapabilities: ReturnType<typeof vi.fn>;
    execute: ReturnType<typeof vi.fn>;
    navigate: ReturnType<typeof vi.fn>;
    reload: ReturnType<typeof vi.fn>;
    snapshot: ReturnType<typeof vi.fn>;
    screenshot: ReturnType<typeof vi.fn>;
    clickRef: ReturnType<typeof vi.fn>;
    fillRef: ReturnType<typeof vi.fn>;
    evaluate: ReturnType<typeof vi.fn>;
    clearError: ReturnType<typeof vi.fn>;
  } = {
    capabilities: {},
    snapshots: {},
    screenshots: {},
    lastResult: {},
    busy: null,
    error: null,
    loadCapabilities: vi.fn(),
    execute: vi.fn(),
    navigate: vi.fn(),
    reload: vi.fn(),
    snapshot: vi.fn(),
    screenshot: vi.fn(),
    clickRef: vi.fn(),
    fillRef: vi.fn(),
    evaluate: vi.fn(),
    clearError: vi.fn(),
  };
  return { session, page, snapshot, state };
});

vi.mock("../stores/automationStore", () => ({
  useAutomationStore: () => mock.state,
  initAutomationEvents: vi.fn(),
}));

function openConsole() {
  render(<AutomationConsole session={mock.session} page={mock.page} />);
  fireEvent.click(screen.getByRole("button", { name: "Open" }));
  expect(mock.state.loadCapabilities).toHaveBeenCalledWith("session_1");
}

describe("AutomationConsole", () => {
  beforeEach(() => {
    mock.state.capabilities = {
      session_1: {
        engine: "chromium",
        protocol: "cdp",
        capabilities: [
          { name: "automation.navigation", support: "supported", note: null },
          { name: "automation.snapshots", support: "supported", note: null },
          { name: "automation.screenshots", support: "supported", note: null },
          { name: "automation.evaluation", support: "supported", note: null },
        ],
      },
    };
    mock.state.snapshots = {};
    mock.state.screenshots = {};
    mock.state.lastResult = {};
    mock.state.busy = null;
    mock.state.error = null;
    mock.state.loadCapabilities.mockReset();
    mock.state.navigate.mockReset();
    mock.state.reload.mockReset();
    mock.state.snapshot.mockReset();
    mock.state.screenshot.mockReset();
    mock.state.clickRef.mockReset();
    mock.state.fillRef.mockReset();
    mock.state.evaluate.mockReset();
    mock.state.clearError.mockReset();
    mock.state.loadCapabilities.mockResolvedValue(undefined);
    mock.state.navigate.mockResolvedValue({ status: "COMPLETED" });
  });

  it("navigates when the user submits a URL", () => {
    openConsole();
    const input = screen.getByLabelText("URL");
    fireEvent.change(input, { target: { value: "https://example.com/pricing" } });
    fireEvent.click(screen.getByRole("button", { name: "Go" }));
    expect(mock.state.navigate).toHaveBeenCalledWith(
      "session_1",
      "page_1",
      "https://example.com/pricing",
    );
  });

  it("requests a snapshot and renders actionable elements", async () => {
    mock.state.snapshots = { page_1: mock.snapshot };
    openConsole();
    fireEvent.click(screen.getByRole("button", { name: "Snapshot" }));
    expect(mock.state.snapshot).toHaveBeenCalledWith("session_1", "page_1");
    await waitFor(() => expect(screen.getByTestId("snapshot-list")).toBeInTheDocument());
    expect(screen.getByTestId("snapshot-url")).toHaveTextContent("https://example.com");
    expect(screen.getAllByRole("button", { name: "Click" }).length).toBe(2);
  });

  it("clicks an element ref", async () => {
    mock.state.snapshots = { page_1: mock.snapshot };
    openConsole();
    fireEvent.click(screen.getByRole("button", { name: "Snapshot" }));
    await waitFor(() => expect(screen.getAllByRole("button", { name: "Click" }).length).toBe(2));
    fireEvent.click(screen.getAllByRole("button", { name: "Click" })[0]);
    expect(mock.state.clickRef).toHaveBeenCalledWith("session_1", "page_1", "el_1");
  });

  it("renders a screenshot preview when available", async () => {
    mock.state.screenshots = { page_1: { mime: "image/png", base64: "aGVsbG8=" } };
    openConsole();
    fireEvent.click(screen.getByRole("button", { name: "Screenshot" }));
    expect(mock.state.screenshot).toHaveBeenCalledWith("session_1", "page_1");
    await waitFor(() => expect(screen.getByTestId("screenshot-preview")).toBeInTheDocument());
    expect(screen.getByTestId("screenshot-preview")).toHaveAttribute(
      "src",
      "data:image/png;base64,aGVsbG8=",
    );
  });

  it("evaluates a script and shows the result", async () => {
    mock.state.evaluate.mockResolvedValue({
      status: "COMPLETED",
      actionId: "action_1",
      durationMs: 5,
      data: "Example Domain",
      error: null,
    });
    openConsole();
    fireEvent.change(screen.getByLabelText("Evaluate script"), {
      target: { value: "document.title" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Evaluate" }));
    expect(mock.state.evaluate).toHaveBeenCalledWith("session_1", "page_1", "document.title");
    await waitFor(() => expect(screen.getByText('"Example Domain"')).toBeInTheDocument());
  });

  it("shows and dismisses the error banner", () => {
    mock.state.error = "CAPABILITY_UNSUPPORTED: not supported";
    openConsole();
    expect(screen.getByRole("alert")).toHaveTextContent("CAPABILITY_UNSUPPORTED");
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(mock.state.clearError).toHaveBeenCalled();
  });
});
