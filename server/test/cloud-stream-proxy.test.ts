import { describe, expect, it } from "vitest";
import {
  fetchStreamUpstream,
  isStreamOriginAllowed,
  isTransientStreamStatus,
  streamTokenFromProtocols,
} from "../src/cloud/handlers.js";

function response(status: number, body = ""): Response {
  return new Response(body, { status });
}

describe("stream upstream retry", () => {
  it("recovers a stream token offered as a Selkies WebSocket subprotocol", () => {
    const token = "cloud-session-token_123";
    const encoded = Buffer.from(token)
      .toString("base64")
      .replace(/\+/g, "-")
      .replace(/\//g, "_")
      .replace(/=+$/, "");
    expect(streamTokenFromProtocols(`selkies, selkies.token.${encoded}`)).toBe(token);
    expect(streamTokenFromProtocols("selkies")).toBe("");
    expect(streamTokenFromProtocols(null)).toBe("");
    expect(streamTokenFromProtocols("selkies.token.not+base64url")).toBe("");
  });

  it("allows only same-origin browser stream requests", () => {
    expect(isStreamOriginAllowed(null, "https://api.example.test")).toBe(true);
    expect(isStreamOriginAllowed("https://api.example.test", "https://api.example.test")).toBe(
      true,
    );
    expect(isStreamOriginAllowed("https://evil.example", "https://api.example.test")).toBe(false);
    expect(isStreamOriginAllowed("http://api.example.test", "https://api.example.test")).toBe(false);
  });

  it("classifies Fly edge transient statuses", () => {
    for (const status of [502, 503, 504, 520, 521, 522, 523, 524]) {
      expect(isTransientStreamStatus(status)).toBe(true);
    }
    for (const status of [200, 301, 400, 401, 404, 500, 525]) {
      expect(isTransientStreamStatus(status)).toBe(false);
    }
  });

  it("retries transient stream responses until the stream is ready", async () => {
    const calls: string[] = [];
    const fetcher = (async (input: RequestInfo | URL) => {
      calls.push(String(input));
      return calls.length < 3 ? response(520, "edge booting") : response(200, "<html>selkies</html>");
    }) as typeof fetch;
    const result = await fetchStreamUpstream(
      "https://ws.example.test/stream/",
      "http://ws.example.test/stream/",
      { method: "GET" },
      false,
      fetcher,
      async () => undefined,
    );
    expect(result.status).toBe(200);
    expect(calls).toHaveLength(3);
  });

  it("retries websocket upgrades that hit a transient edge error", async () => {
    let attempts = 0;
    const fetcher = (async () => {
      attempts += 1;
      return (attempts === 1
        ? { status: 520, webSocket: null }
        : { status: 101, webSocket: {} }) as unknown as Response;
    }) as typeof fetch;
    const result = await fetchStreamUpstream(
      "https://ws.example.test/stream/",
      "http://ws.example.test/stream/",
      { method: "GET" },
      true,
      fetcher,
      async () => undefined,
    );
    expect(result.status).toBe(101);
    expect(attempts).toBe(2);
  });

  it("does not retry permanent responses or non-idempotent requests", async () => {
    const calls: string[] = [];
    const fetcher = (async (input: RequestInfo | URL) => {
      calls.push(String(input));
      return response(404, "missing");
    }) as typeof fetch;
    const result = await fetchStreamUpstream(
      "https://ws.example.test/stream/",
      "http://ws.example.test/stream/",
      { method: "GET" },
      false,
      fetcher,
      async () => undefined,
    );
    expect(result.status).toBe(404);
    expect(calls).toHaveLength(1);

    calls.length = 0;
    const postFetcher = (async (input: RequestInfo | URL) => {
      calls.push(String(input));
      return response(520, "edge booting");
    }) as typeof fetch;
    const post = await fetchStreamUpstream(
      "https://ws.example.test/stream/",
      "http://ws.example.test/stream/",
      { method: "POST" },
      false,
      postFetcher,
      async () => undefined,
    );
    expect(post.status).toBe(520);
    expect(calls).toHaveLength(1);
  });

  it("retries network errors for GET requests", async () => {
    let attempts = 0;
    const fetcher = (async () => {
      attempts += 1;
      if (attempts === 1) throw new Error("connect failed");
      return response(200, "ok");
    }) as typeof fetch;
    const result = await fetchStreamUpstream(
      "https://ws.example.test/stream/",
      "http://ws.example.test/stream/",
      { method: "GET" },
      false,
      fetcher,
      async () => undefined,
    );
    expect(result.status).toBe(200);
    expect(attempts).toBe(2);
  });

  it("uses a successful HTTP fallback after a transient HTTPS failure", async () => {
    const calls: string[] = [];
    const fetcher = (async (input: RequestInfo | URL) => {
      const url = String(input);
      calls.push(url);
      return url.startsWith("https://")
        ? response(520, "edge booting")
        : response(200, "ready");
    }) as typeof fetch;
    const result = await fetchStreamUpstream(
      "https://ws.example.test/stream/",
      "http://ws.example.test/stream/",
      { method: "GET" },
      false,
      fetcher,
      async () => undefined,
    );
    expect(result.status).toBe(200);
    expect(calls).toEqual([
      "https://ws.example.test/stream/",
      "http://ws.example.test/stream/",
    ]);
  });
});
