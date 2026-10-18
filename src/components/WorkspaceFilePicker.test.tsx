import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { WorkspaceFilePicker } from "./WorkspaceFilePicker";

const filesMock = vi.hoisted(() => ({
  entries: [] as Array<{ name: string; isDir: boolean; size: number; modifiedMs: number }>,
  listFiles: vi.fn(async () => ({ rel: "", entries: filesMock.entries })),
  workspaceAbspath: vi.fn(async (rel: string) => `/data/ai_files/${rel}`),
}));

vi.mock("../services/files", () => ({
  joinRel: (base: string, name: string) => (base ? `${base}/${name}` : name),
  listFiles: filesMock.listFiles,
  workspaceAbspath: filesMock.workspaceAbspath,
  fileKind: () => "file",
}));

describe("WorkspaceFilePicker", () => {
  beforeEach(() => {
    filesMock.entries.splice(0, filesMock.entries.length);
    filesMock.listFiles.mockClear();
    filesMock.workspaceAbspath.mockClear();
  });

  it("navigates into folders", async () => {
    filesMock.entries.push({ name: "docs", isDir: true, size: 0, modifiedMs: 0 });
    render(<WorkspaceFilePicker onPick={() => undefined} onClose={() => undefined} />);
    await waitFor(() => expect(screen.getByText("docs")).toBeTruthy());
    fireEvent.click(screen.getByTestId("workspace-pick-docs"));
    await waitFor(() => expect(filesMock.listFiles).toHaveBeenCalledWith("docs"));
  });

  it("resolves a file pick to its sandboxed path", async () => {
    filesMock.entries.push({ name: "a.txt", isDir: false, size: 3, modifiedMs: 0 });
    const onPick = vi.fn();
    render(<WorkspaceFilePicker onPick={onPick} onClose={() => undefined} />);
    await waitFor(() => expect(screen.getByText("a.txt")).toBeTruthy());
    fireEvent.click(screen.getByTestId("workspace-pick-a.txt"));
    await waitFor(() => expect(onPick).toHaveBeenCalledWith("/data/ai_files/a.txt"));
  });

  it("picks the open folder in folders-only mode", async () => {
    filesMock.entries.push({ name: "docs", isDir: true, size: 0, modifiedMs: 0 });
    filesMock.entries.push({ name: "a.txt", isDir: false, size: 3, modifiedMs: 0 });
    const onPick = vi.fn();
    const onPickRel = vi.fn();
    render(
      <WorkspaceFilePicker
        foldersOnly
        onPick={onPick}
        onPickRel={onPickRel}
        onClose={() => undefined}
      />,
    );
    await waitFor(() => expect(screen.getByText("docs")).toBeTruthy());
    // Files are hidden in folder mode; the open dir is picked instead.
    expect(screen.queryByText("a.txt")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Use this folder" }));
    await waitFor(() => expect(onPick).toHaveBeenCalledWith("/data/ai_files/."));
    expect(onPickRel).toHaveBeenCalledWith("");
  });
});
