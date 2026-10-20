import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SessionSection } from "./SessionSection";
import type { PageModel, RuntimeDescriptor, SessionDescriptor } from "../types";

const mock = vi.hoisted(() => {
  const runtime: RuntimeDescriptor = {
    runtimeId: "runtime_1",
    engine: "chromium",
    providerId: "dummy",
    version: "0.1.0",
    state: "RUNNING",
    processId: 4242,
    endpoint: {
      protocol: "cdp",
      host: "127.0.0.1",
      port: 9333,
      address: "http://127.0.0.1:9333",
    },
    startedAtMs: 1,
    startupDurationMs: null,
    createdAtMs: 0,
    capabilities: {
      automation: true,
      screenshots: true,
      snapshots: true,
      javascript: true,
      downloads: true,
      networkControl: true,
      protocol: "CDP",
    },
    health: {
      processAlive: true,
      endpointAvailable: true,
      state: "RUNNING",
      lastCheckAtMs: 1,
      lastError: null,
      uptimeMs: 60_000,
    },
    profileId: null,
  };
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
  const state: {
    sessions: SessionDescriptor[];
    pages: Record<string, PageModel[]>;
    loading: boolean;
    busy: string | null;
    error: string | null;
    load: ReturnType<typeof vi.fn>;
    loadPages: ReturnType<typeof vi.fn>;
    create: ReturnType<typeof vi.fn>;
    close: ReturnType<typeof vi.fn>;
    createPage: ReturnType<typeof vi.fn>;
    closePage: ReturnType<typeof vi.fn>;
    clearError: ReturnType<typeof vi.fn>;
  } = {
    sessions: [] as SessionDescriptor[],
    pages: {} as Record<string, PageModel[]>,
    loading: false,
    busy: null as string | null,
    error: null as string | null,
    load: vi.fn(),
    loadPages: vi.fn(),
    create: vi.fn(),
    close: vi.fn(),
    createPage: vi.fn(),
    closePage: vi.fn(),
    clearError: vi.fn(),
  };
  return { runtime, session, page, state };
});

vi.mock("../stores/sessionStore", () => ({
  useSessionStore: () => mock.state,
  initSessionEvents: vi.fn(),
}));

describe("SessionSection", () => {
  beforeEach(() => {
    mock.state.sessions = [];
    mock.state.pages = {};
    mock.state.loading = false;
    mock.state.busy = null;
    mock.state.error = null;
    mock.state.load.mockReset();
    mock.state.loadPages.mockReset();
    mock.state.create.mockReset();
    mock.state.close.mockReset();
    mock.state.createPage.mockReset();
    mock.state.closePage.mockReset();
    mock.state.clearError.mockReset();
    mock.state.load.mockResolvedValue(undefined);
  });

  it("renders the empty state", () => {
    render(<SessionSection runtimes={[]} />);
    expect(screen.getByText("No sessions yet.")).toBeInTheDocument();
  });

  it("creates a session for a running runtime", () => {
    mock.state.create.mockResolvedValue(mock.session);
    render(<SessionSection runtimes={[mock.runtime]} />);
    fireEvent.click(screen.getByRole("button", { name: "Create session" }));
    expect(mock.state.create).toHaveBeenCalledWith("runtime_1", {
      type: "user",
      id: null,
    });
  });

  it("marks a running runtime that already has a session", () => {
    mock.state.sessions = [mock.session];
    render(<SessionSection runtimes={[mock.runtime]} />);
    expect(screen.getByText("Session active")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Create session" })).not.toBeInTheDocument();
  });

  it("lists sessions with owner, state, and capabilities", () => {
    mock.state.sessions = [mock.session];
    render(<SessionSection runtimes={[mock.runtime]} />);
    expect(screen.getByText("Chromium session")).toBeInTheDocument();
    expect(screen.getByTestId("session-state-badge")).toHaveTextContent("ACTIVE");
    expect(screen.getByText(/user \(local\)/)).toBeInTheDocument();
    expect(screen.getByText(/CDP/)).toBeInTheDocument();
    expect(
      screen.getByText(/navigator\.webdriver = false \(clean browser default\)/),
    ).toBeInTheDocument();
  });

  it("expands pages and creates and closes a page", async () => {
    mock.state.sessions = [mock.session];
    mock.state.pages = { session_1: [mock.page] };
    mock.state.createPage.mockResolvedValue(mock.page);

    render(<SessionSection runtimes={[mock.runtime]} />);
    fireEvent.click(screen.getByRole("button", { name: "Pages" }));
    expect(mock.state.loadPages).toHaveBeenCalledWith("session_1");
    expect(screen.getByTestId("page-title")).toHaveTextContent("Example");
    expect(screen.getByText(/https:\/\/example\.com/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "New page" }));
    expect(mock.state.createPage).toHaveBeenCalledWith("session_1");
    await waitFor(() => expect(mock.state.createPage).toHaveBeenCalled());

    fireEvent.click(within(screen.getByTestId("page-row")).getByRole("button", { name: "Close" }));
    expect(mock.state.closePage).toHaveBeenCalledWith("session_1", "page_1");
  });

  it("closes a session", () => {
    mock.state.sessions = [mock.session];
    render(<SessionSection runtimes={[mock.runtime]} />);
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(mock.state.close).toHaveBeenCalledWith("session_1");
  });

  it("shows and dismisses the error banner", () => {
    mock.state.error = "SESSION_NOT_FOUND: unknown session";
    render(<SessionSection runtimes={[]} />);
    expect(screen.getByRole("alert")).toHaveTextContent("SESSION_NOT_FOUND");
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(mock.state.clearError).toHaveBeenCalled();
  });
});
