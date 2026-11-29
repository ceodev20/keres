import { describe, expect, it } from "vitest";

import { cloudFilesQuota, normalizeCloudPath } from "../src/cloud/files.js";

describe("cloud file paths", () => {
  it("normalizes slashes and trims the root", () => {
    expect(normalizeCloudPath("")).toBe("");
    expect(normalizeCloudPath("/")).toBe("");
    expect(normalizeCloudPath("/docs//reports/")).toBe("docs/reports");
    expect(normalizeCloudPath("docs\\reports")).toBe("docs/reports");
  });

  it("rejects traversal, empty segments, and control characters", () => {
    for (const path of ["../secret", "docs/../secret", "docs/\u0000file"]) {
      expect(() => normalizeCloudPath(path)).toThrow();
    }
  });

  it("uses a 10 GiB default quota and honors a configured value", () => {
    expect(cloudFilesQuota(undefined)).toBe(10 * 1024 * 1024 * 1024);
    expect(cloudFilesQuota("12345")).toBe(12345);
    expect(cloudFilesQuota("nope")).toBe(10 * 1024 * 1024 * 1024);
  });
});
