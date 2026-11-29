import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { CloudFilesPanel } from "./CloudFilesPanel";

const cloudMock = vi.hoisted(() => ({
  listCloudFiles: vi.fn(async () => ({
    path: "",
    entries: [
      {
        name: "docs",
        path: "docs",
        isDir: true,
        size: 0,
        updatedMs: 0,
        contentType: null,
      },
      {
        name: "brief.txt",
        path: "brief.txt",
        isDir: false,
        size: 12,
        updatedMs: 0,
        contentType: "text/plain",
      },
    ],
    usageBytes: 12,
    quotaBytes: 1024,
  })),
  createCloudFolder: vi.fn(),
  deleteCloudFile: vi.fn(),
  downloadCloudFile: vi.fn(),
  moveCloudFile: vi.fn(),
  uploadCloudFile: vi.fn(),
}));

vi.mock("../services/cloud", () => cloudMock);
vi.mock("../services/files", () => ({
  formatSize: (bytes: number) => `${bytes} B`,
  fileKind: (name: string) => (name.endsWith(".txt") ? "doc" : "file"),
}));

describe("CloudFilesPanel", () => {
  it("shows cloud folders, files, and storage usage", async () => {
    render(<CloudFilesPanel />);
    await waitFor(() => expect(screen.getByText("docs")).toBeTruthy());
    expect(screen.getByText("brief.txt")).toBeTruthy();
    expect(screen.getByText("12 B of 1024 B")).toBeTruthy();
  });
});
