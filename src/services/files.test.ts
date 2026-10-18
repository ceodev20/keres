import { describe, expect, it } from "vitest";

import { fileKind, formatSize, joinRel, viewKind } from "./files";

describe("joinRel — workspace-relative paths", () => {
  it("joins onto a base or stands alone", () => {
    expect(joinRel("", "a.txt")).toBe("a.txt");
    expect(joinRel("docs", "a.txt")).toBe("docs/a.txt");
  });
});

describe("fileKind — per-type icons", () => {
  it("maps extensions to icon families", () => {
    expect(fileKind("report.xlsx")).toBe("sheet");
    expect(fileKind("data.CSV")).toBe("sheet");
    expect(fileKind("notes.docx")).toBe("doc");
    expect(fileKind("deck.pdf")).toBe("doc");
    expect(fileKind("photo.png")).toBe("image");
    expect(fileKind("song.mp3")).toBe("audio");
    expect(fileKind("clip.mp4")).toBe("video");
    expect(fileKind("backup.zip")).toBe("archive");
    expect(fileKind("config.json")).toBe("code");
    expect(fileKind("mystery.xyz")).toBe("file");
    expect(fileKind("noext")).toBe("file");
  });
});

describe("viewKind — how the Files page opens a file", () => {
  it("routes media, sheets, documents, text, and the rest", () => {
    expect(viewKind("photo.png")).toBe("media");
    expect(viewKind("song.mp3")).toBe("media");
    expect(viewKind("clip.mp4")).toBe("media");
    expect(viewKind("deck.pdf")).toBe("media");
    expect(viewKind("report.xlsx")).toBe("sheet");
    expect(viewKind("data.csv")).toBe("sheet");
    expect(viewKind("notes.docx")).toBe("docx");
    expect(viewKind("readme.md")).toBe("text");
    expect(viewKind("app.zip")).toBe("none");
    expect(viewKind("mystery.xyz")).toBe("none");
  });
});

describe("formatSize — human sizes", () => {
  it("formats bytes through megabytes", () => {
    expect(formatSize(0)).toBe("0 B");
    expect(formatSize(900)).toBe("900 B");
    expect(formatSize(2048)).toBe("2.0 KB");
    expect(formatSize(3 * 1024 * 1024)).toBe("3.0 MB");
  });
});
