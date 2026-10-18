import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { FileKindIcon } from "./FileKindIcon";

vi.mock("../services/files", () => ({
  fileKind: (name: string) => {
    if (name.endsWith(".xlsx")) return "sheet";
    if (name.endsWith(".png")) return "image";
    return "file";
  },
}));

function iconClass(container: HTMLElement): string {
  return container.querySelector("svg")?.getAttribute("class") ?? "";
}

describe("FileKindIcon", () => {
  it("renders a distinct icon per file family", () => {
    const sheet = render(<FileKindIcon name="r.xlsx" isDir={false} />);
    const image = render(<FileKindIcon name="p.png" isDir={false} />);
    const plain = render(<FileKindIcon name="x.xyz" isDir={false} />);
    const folder = render(<FileKindIcon name="d" isDir />);
    const classes = new Set([
      iconClass(sheet.container),
      iconClass(image.container),
      iconClass(plain.container),
      iconClass(folder.container),
    ]);
    // sheet, image, generic file, and folder all differ.
    expect(classes.size).toBe(4);
  });
});
