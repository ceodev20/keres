import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { CommandBar } from "./CommandBar";

const mock = vi.hoisted(() => ({
  appState: {
    config: null as null | { developerAccess: { developerMode: boolean } },
  },
  profileState: {
    profiles: [],
    launch: vi.fn(),
    busyId: null as string | null,
  },
}));

vi.mock("../stores/appStore", () => ({
  useAppStore: (selector: (state: typeof mock.appState) => unknown) => selector(mock.appState),
}));

vi.mock("../stores/profileStore", () => ({
  useProfileStore: (selector: (state: typeof mock.profileState) => unknown) =>
    selector(mock.profileState),
}));

function renderBar() {
  return render(
    <MemoryRouter>
      <CommandBar open onClose={() => {}} />
    </MemoryRouter>,
  );
}

describe("CommandBar", () => {
  beforeEach(() => {
    mock.appState.config = null;
  });

  it("omits developer commands by default", () => {
    renderBar();

    expect(screen.getByText("Go to Home")).toBeInTheDocument();
    expect(screen.getByText("Go to Browser engines")).toBeInTheDocument();
    expect(screen.queryByText("Go to Diagnostics")).not.toBeInTheDocument();
  });

  it("includes Diagnostics when Developer Mode is on", () => {
    mock.appState.config = { developerAccess: { developerMode: true } };

    renderBar();

    expect(screen.getByText("Go to Diagnostics")).toBeInTheDocument();
  });
});
