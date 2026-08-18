import { render, screen } from "@testing-library/react";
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
    config: null,
    loading: false,
    error: null as string | null,
    load: vi.fn(),
  },
}));

vi.mock("../stores/appStore", () => ({
  useAppStore: (selector: (state: typeof mock.state) => unknown) => selector(mock.state),
}));

describe("AppShell", () => {
  beforeEach(() => {
    mock.state.error = null;
    mock.state.appInfo = {
      name: "Keres",
      version: "0.1.0",
      platform: {
        os: "windows",
        arch: "x86_64",
        family: "windows",
        runtimeDir: "C:\\data\\runtimes",
      },
    };
  });

  it("renders navigation and version badge", () => {
    render(
      <MemoryRouter>
        <AppShell />
      </MemoryRouter>,
    );

    expect(screen.getByText("Dashboard")).toBeInTheDocument();
    expect(screen.getByText("Settings")).toBeInTheDocument();
    expect(screen.getByText("Keres v0.1.0")).toBeInTheDocument();
  });

  it("shows an error banner when the runtime reports an error", () => {
    mock.state.error = "storage failed";

    render(
      <MemoryRouter>
        <AppShell />
      </MemoryRouter>,
    );

    expect(screen.getByRole("alert")).toHaveTextContent("storage failed");
  });
});
