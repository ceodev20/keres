import { afterEach, describe, expect, it } from "vitest";

import { Browser } from "../src/browser.js";
import { Locator } from "../src/locator.js";
import type { AutomationTransport, EventChannel } from "../src/wsclient.js";
import type { ActionResult } from "../src/internal/operations.js";

/** Records every request and answers with scripted results. */
class FakeTransport implements AutomationTransport {
  readonly requests: Array<{
    method: string;
    params: Record<string, unknown>;
  }> = [];
  private handler?: (channel: EventChannel, payload: unknown) => void;
  /** Scripted response per method; last value repeats. */
  readonly scripted = new Map<string, unknown>();

  async request<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
    this.requests.push({ method, params });
    const result = this.scripted.get(method);
    return structuredClone(result) as T;
  }

  onEvent(handler: (channel: EventChannel, payload: unknown) => void) {
    this.handler = handler;
    return () => undefined;
  }

  async close(): Promise<void> {}

  emit(channel: EventChannel, payload: Record<string, unknown>): void {
    this.handler?.(channel, payload);
  }
}

function completed(data?: unknown): ActionResult {
  return {
    actionId: "action_1",
    status: "COMPLETED",
    durationMs: 5,
    data,
  };
}

function makeBrowser(transport: FakeTransport): Browser {
  transport.scripted.set("connect", {
    attached: false,
    session: { sessionId: "s1", engine: "chromium" },
    pages: [{ pageId: "p1", url: "about:blank", title: "" }],
  });
  return new Browser(transport as never, {
    attached: false,
    session: { sessionId: "s1", engine: "chromium" },
    pages: [{ pageId: "p1", url: "about:blank", title: "" }],
  });
}

let transport: FakeTransport;
let browser: Browser;

afterEach(() => {
  browser?.close().catch(() => {});
});

describe("browser/session mapping", () => {
  it("tracks pages delivered at connect and reuses the first one", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    const page = await browser.newPage();
    expect(page.id).toBe("p1");
    // newPage again returns the same tracked page (session auto-created one).
    const again = await browser.newPage();
    expect(again.id).toBe("p1");
    expect(transport.requests.filter((r) => r.method === "page.create")).toHaveLength(0);
  });

  it("capabilities surface through the connection", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    transport.scripted.set("automation.capabilities", {
      capabilities: [
        { name: "navigation", support: "Supported" },
        { name: "network.observe", support: "Unsupported", note: "chromium only" },
      ],
    });
    const capabilities = await browser.capabilities();
    expect(capabilities).toHaveLength(2);
    expect(transport.requests.some((r) => r.method === "automation.capabilities")).toBe(true);
  });
});

describe("page operations", () => {
  it("goto sends the navigate operation with session+page ids", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    transport.scripted.set(
      "automation.execute",
      completed({
        url: "https://example.com/",
        title: "Example",
        status: "COMPLETED",
      }),
    );
    const page = await browser.newPage();
    const outcome = await page.goto("https://example.com/");
    expect(outcome.url).toBe("https://example.com/");
    const request = transport.requests.at(-1)!;
    expect(request.method).toBe("automation.execute");
    expect(request.params.request).toEqual({
      sessionId: "s1",
      operation: {
        type: "navigate",
        pageId: "p1",
        url: "https://example.com/",
      },
    });
    expect(page.url()).toBe("https://example.com/");
  });

  it("locator actions resolve through typed targets", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    transport.scripted.set("automation.execute", completed({ value: "Signed in" }));
    const page = await browser.newPage();
    await page.getByRole("button", { name: "Sign in" }).click({ clickCount: 1 });
    const request = transport.requests.at(-1)!.params.request as Record<string, unknown>;
    expect(request.operation).toEqual({
      type: "click",
      pageId: "p1",
      target: {
        type: "locator",
        locator: { type: "role", role: "button", name: "Sign in" },
      },
      clickCount: 1,
    });
    await page.locator("#email").fill("a@b.dev");
    const fillRequest = transport.requests.at(-1)!.params.request as Record<string, unknown>;
    expect(fillRequest.operation).toEqual({
      type: "fill",
      pageId: "p1",
      target: {
        type: "locator",
        locator: { type: "css", selector: "#email" },
      },
      value: "a@b.dev",
    });
  });

  it("snapshot refs work as targets via Locator.fromRef", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    transport.scripted.set("automation.execute", completed());
    const page = await browser.newPage();
    const refLocator = Locator.fromRef(page, "el_42");
    await refLocator.click();
    const operation = transport.requests.at(-1)!.params.request as Record<string, unknown>;
    expect(operation.operation).toEqual({
      type: "click",
      pageId: "p1",
      target: { type: "ref", refId: "el_42" },
    });
  });

  it("screenshots decode base64 payloads into buffers", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    const pngBase64 = Buffer.from("png-bytes").toString("base64");
    transport.scripted.set(
      "automation.execute",
      completed({
        format: "PNG",
        mime: "image/png",
        base64: pngBase64,
        width: 4,
        height: 4,
      }),
    );
    const page = await browser.newPage();
    const shot = await page.screenshot();
    expect(shot.toString()).toBe("png-bytes");
    const operation = transport.requests.at(-1)!.params.request as Record<string, unknown>;
    expect(operation.operation).toEqual({
      type: "screenshot",
      pageId: "p1",
      options: { mode: "VIEWPORT", format: "PNG", fullPage: false },
    });
  });

  it("failed actions throw the mapped error type", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    transport.scripted.set("automation.execute", {
      actionId: "action_9",
      status: "FAILED",
      durationMs: 3,
      error: {
        code: "CAPABILITY_UNSUPPORTED",
        message: "network observation is chromium-only",
        category: "AUTOMATION",
      },
    } satisfies ActionResult);
    const page = await browser.newPage();
    await expect(page.evaluate("1")).rejects.toMatchObject({
      name: "UnsupportedCapabilityError",
      code: "CAPABILITY_UNSUPPORTED",
    });
  });

  it("timed-out actions surface as TimeoutError", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    transport.scripted.set("automation.execute", {
      actionId: "action_10",
      status: "TIMEOUT",
      durationMs: 30000,
    } satisfies ActionResult);
    const page = await browser.newPage();
    await expect(page.reload()).rejects.toMatchObject({ name: "TimeoutError" });
  });
});

describe("events", () => {
  it("automation events for this page reach page.on handlers", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    const page = await browser.newPage();
    const seen: string[] = [];
    page.on("console", (payload) => seen.push(payload.text));
    transport.emit("automation", {
      type: "CONSOLE_MESSAGE",
      pageId: "p1",
      level: "warn",
      text: "careful",
    });
    transport.emit("automation", {
      type: "CONSOLE_MESSAGE",
      pageId: "other-page",
      level: "error",
      text: "not mine",
    });
    expect(seen).toEqual(["careful"]);
  });

  it("navigation events keep page.url() fresh", async () => {
    transport = new FakeTransport();
    browser = makeBrowser(transport);
    const page = await browser.newPage();
    transport.emit("automation", {
      type: "NAVIGATION_COMPLETED",
      pageId: "p1",
      url: "https://example.com/pricing",
    });
    expect(page.url()).toBe("https://example.com/pricing");
  });
});
