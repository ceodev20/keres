import { describe, expect, it } from "vitest";

import { redact } from "./redact";

describe("redact", () => {
  it("redacts key=value pairs", () => {
    expect(redact("password=supersecret")).toBe("password[REDACTED]");
    expect(redact("token: abc123")).toBe("token[REDACTED]");
  });

  it("redacts quoted values", () => {
    expect(redact('cookie="sessionid=abc"')).toBe("cookie[REDACTED]");
  });

  it("redacts values separated by spaces", () => {
    expect(redact("token = abc123")).toBe("token[REDACTED]");
  });

  it("redacts within surrounding text", () => {
    expect(redact("login failed, password=wrong and user=alice")).toBe(
      "login failed, password[REDACTED] and user=alice",
    );
  });

  it("does not redact ordinary words", () => {
    expect(redact("passwords are not logged here")).toBe("passwords are not logged here");
    expect(redact("the secret sauce recipe")).toBe("the secret sauce recipe");
  });

  it("redacts multiple occurrences", () => {
    expect(redact("password=a, password=b")).toBe("password[REDACTED], password[REDACTED]");
  });

  it("preserves non-ascii text", () => {
    expect(redact("café = 42, token = abc")).toBe("café = 42, token[REDACTED]");
  });

  it("returns empty input unchanged", () => {
    expect(redact("")).toBe("");
  });

  it("redacts proxy configuration values", () => {
    expect(redact("proxy_url=http://user:secret@proxy.example.com:8080")).toBe(
      "proxy_url[REDACTED]",
    );
    expect(redact("--proxy-server=socks5://user:secret@host:1080")).toBe(
      "--proxy-server[REDACTED]",
    );
    expect(redact("proxy_username=alice, password=hunter2")).toBe(
      "proxy_username[REDACTED], password[REDACTED]",
    );
  });
});
