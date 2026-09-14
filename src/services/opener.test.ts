import { describe, expect, it } from "vitest";

import { tryOpenExternalUrl } from "./opener";

describe("tryOpenExternalUrl", () => {
  it("refuses non-https links without touching the OS opener", async () => {
    const result = await tryOpenExternalUrl("http://insecure.example/sign-in");
    expect(result.ok).toBe(false);
    expect(result.error).toMatch(/https/i);
  });
});
