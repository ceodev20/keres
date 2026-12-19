import { describe, expect, it } from "vitest";

import { normalizeWatchUrl } from "./url";

describe("normalizeWatchUrl", () => {
  it("turns a bare domain into HTTPS", () => {
    expect(normalizeWatchUrl("nairaland.com")).toBe("https://nairaland.com");
    expect(normalizeWatchUrl("  example.com/inbox  ")).toBe("https://example.com/inbox");
  });

  it("keeps local development addresses usable", () => {
    expect(normalizeWatchUrl("localhost:3000")).toBe("https://localhost:3000");
    expect(normalizeWatchUrl("127.0.0.1:8080/feed")).toBe("https://127.0.0.1:8080/feed");
    expect(normalizeWatchUrl("[::1]:3000")).toBe("https://[::1]:3000");
  });

  it("preserves HTTP and HTTPS addresses", () => {
    expect(normalizeWatchUrl("https://example.com")).toBe("https://example.com");
    expect(normalizeWatchUrl("HTTP://example.com/feed")).toBe("http://example.com/feed");
    expect(normalizeWatchUrl("//example.com/feed")).toBe("https://example.com/feed");
  });

  it("leaves unsupported schemes for backend validation", () => {
    expect(normalizeWatchUrl("ftp://example.com/file")).toBe("ftp://example.com/file");
    expect(normalizeWatchUrl("javascript:alert(1)")).toBe("javascript:alert(1)");
    expect(normalizeWatchUrl("/local/path")).toBe("/local/path");
    expect(normalizeWatchUrl("   ")).toBe("");
  });
});
