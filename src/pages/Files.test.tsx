import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Files } from "./Files";

const filesMock = vi.hoisted(() => ({
  entries: [] as Array<{ name: string; isDir: boolean; size: number; modifiedMs: number }>,
  listFiles: vi.fn(async () => ({ rel: "", entries: filesMock.entries })),
  mkdir: vi.fn(async () => ({ rel: "", entries: filesMock.entries })),
  renameFile: vi.fn(async () => ({ rel: "", entries: filesMock.entries })),
  deleteFile: vi.fn(async () => ({ rel: "", entries: [] as unknown[] })),
  copyFile: vi.fn(async () => ({ rel: "docs", entries: filesMock.entries })),
  moveFile: vi.fn(async () => ({ rel: "docs", entries: filesMock.entries })),
  readTextFile: vi.fn(async () => ({ content: "hello", truncated: false })),
  readBytesFile: vi.fn(async () => ({ mime: "image/png", base64: "" })),
  readSheetPreview: vi.fn(async () => ({ headers: [], rows: [], totalRows: 0, truncated: false })),
  readDocxText: vi.fn(async () => ({ content: "", truncated: false })),
  workspaceAbspath: vi.fn(async (rel: string) => `/data/ai_files/${rel}`),
  fileKind: (name: string) => (name.endsWith(".txt") ? "doc" : "file"),
  viewKind: () => "text",
}));

vi.mock("../services/files", () => ({
  joinRel: (base: string, name: string) => (base ? `${base}/${name}` : name),
  formatSize: (n: number) => `${n} B`,
  listFiles: filesMock.listFiles,
  mkdir: filesMock.mkdir,
  renameFile: filesMock.renameFile,
  deleteFile: filesMock.deleteFile,
  copyFile: filesMock.copyFile,
  moveFile: filesMock.moveFile,
  readTextFile: filesMock.readTextFile,
  readBytesFile: filesMock.readBytesFile,
  readSheetPreview: filesMock.readSheetPreview,
  readDocxText: filesMock.readDocxText,
  workspaceAbspath: filesMock.workspaceAbspath,
  fileKind: filesMock.fileKind,
  viewKind: filesMock.viewKind,
}));

vi.mock("../services/humanRecording", () => ({
  stageUploadFile: vi.fn(async () => ({ name: "x.txt", bytes: 1 })),
}));

describe("Files page", () => {
  beforeEach(() => {
    filesMock.entries.splice(
      0,
      filesMock.entries.length,
      { name: "docs", isDir: true, size: 0, modifiedMs: 0 },
      { name: "a.txt", isDir: false, size: 3, modifiedMs: 0 },
    );
    filesMock.deleteFile.mockClear();
  });

  it("lists folders and files", async () => {
    render(<Files />);
    await waitFor(() => expect(screen.getByText("docs")).toBeTruthy());
    expect(screen.getByText("a.txt")).toBeTruthy();
  });

  it("verifies before deleting", async () => {
    render(<Files />);
    await waitFor(() => expect(screen.getByText("a.txt")).toBeTruthy());
    fireEvent.click(screen.getByTestId("files-delete-a.txt"));
    expect(screen.getByText("Delete a.txt?")).toBeTruthy();
    expect(filesMock.deleteFile).not.toHaveBeenCalled();
  });

  it("moves a file through the folder picker", async () => {
    render(<Files />);
    await waitFor(() => expect(screen.getByText("a.txt")).toBeTruthy());
    fireEvent.click(screen.getByTestId("files-move-a.txt"));
    await waitFor(() => expect(screen.getByText("Move a.txt to…")).toBeTruthy());
    fireEvent.click(screen.getByRole("button", { name: "Use this folder" }));
    await waitFor(() => expect(filesMock.moveFile).toHaveBeenCalledWith("a.txt", ""));
  });
});
