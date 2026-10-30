import { describe, expect, it } from "vitest";

import { fromGatewayError } from "../src/errors.js";
import { locatorJson, ops } from "../src/internal/operations.js";
import type { ActionResult } from "../src/internal/operations.js";

describe("locator serialization", () => {
  it("maps every strategy onto the AutomationOperation wire shape", () => {
    expect(locatorJson({ type: "css", selector: "#a" })).toEqual({
      type: "css",
      selector: "#a",
    });
    expect(locatorJson({ type: "xpath", expression: "//button[1]" })).toEqual({
      type: "xpath",
      expression: "//button[1]",
    });
    expect(locatorJson({ type: "text", text: "Sign in" })).toEqual({
      type: "text",
      text: "Sign in",
      exact: false,
    });
    expect(locatorJson({ type: "role", role: "button", name: "Sign in" })).toEqual({
      type: "role",
      role: "button",
      name: "Sign in",
    });
    expect(locatorJson({ type: "label", text: "Email" })).toEqual({
      type: "label",
      text: "Email",
    });
    expect(locatorJson({ type: "placeholder", text: "you@x.dev" })).toEqual({
      type: "placeholder",
      text: "you@x.dev",
    });
    expect(locatorJson({ type: "testId", id: "submit" })).toEqual({
      type: "testId",
      id: "submit",
    });
  });
});

describe("operation builders", () => {
  it("navigation maps waitUntil onto SCREAMING values incl the network_idle contract", () => {
    expect(ops.navigate("https://example.com")).toEqual({
      type: "navigate",
      url: "https://example.com",
    });
    expect(ops.navigate("https://example.com", { waitUntil: "domContentLoaded" })).toEqual({
      type: "navigate",
      url: "https://example.com",
      waitUntil: "DOM_CONTENT_LOADED",
    });
    expect(ops.navigate("https://example.com", { waitUntil: "networkIdle" })).toEqual({
      type: "navigate",
      url: "https://example.com",
      waitUntil: "network_idle",
    });
  });

  it("waits carry typed states and optional deadlines", () => {
    expect(ops.waitForSelector({ type: "css", selector: "#a" }, "visible", 5000)).toEqual({
      type: "waitForSelector",
      locator: { type: "css", selector: "#a" },
      state: "VISIBLE",
      timeoutMs: 5000,
    });
    expect(ops.waitForUrl({ glob: "https://x/*/pricing" }, 250)).toEqual({
      type: "waitForUrl",
      pattern: { type: "glob", value: "https://x/*/pricing" },
      timeoutMs: 250,
    });
    // Playwright accepts a plain string and a RegExp; both must work
    // (a RegExp used to be sent as an empty pattern and the gateway
    // answered "missing field `value`").
    expect(ops.waitForUrl("https://x/pricing")).toEqual({
      type: "waitForUrl",
      pattern: { type: "exact", value: "https://x/pricing" },
    });
    expect(ops.waitForUrl(/submitted/)).toEqual({
      type: "waitForUrl",
      pattern: { type: "contains", value: "submitted" },
    });
    expect(() => ops.waitForUrl({} as never)).toThrow(/waitForURL needs/);
    expect(ops.waitForLoadState("load")).toEqual({
      type: "waitForLoadState",
      state: "LOAD",
    });
  });

  it("screenshots map fullPage onto the FULL_PAGE mode", () => {
    expect(ops.screenshot({ mode: "viewport" })).toEqual({
      type: "screenshot",
      options: { mode: "VIEWPORT", format: "PNG", fullPage: false },
    });
    expect(ops.screenshot({ mode: "fullPage", format: "jpeg", quality: 80 })).toEqual({
      type: "screenshot",
      options: {
        mode: "FULL_PAGE",
        format: "JPEG",
        quality: 80,
        fullPage: true,
      },
    });
  });

  it("storage and cookies serialize engine-neutral shapes", () => {
    expect(ops.setStorage("session", "k", "v")).toEqual({
      type: "setStorage",
      storageType: "SESSION",
      key: "k",
      value: "v",
    });
    const cookie = ops.setCookie({
      name: "sid",
      value: "abc",
      url: "https://example.com/app",
    }) as { type: string; cookie: Record<string, unknown> };
    expect(cookie.type).toBe("setCookie");
    expect(cookie.cookie.domain).toBe("example.com");
    expect(cookie.cookie.path).toBe("/");
  });
});

describe("error translation", () => {
  const base = {
    message: "boom",
    category: "AUTOMATION",
  };

  it("maps stable codes to Playwright-familiar classes", () => {
    expect(fromGatewayError({ ...base, code: "NAVIGATION_TIMEOUT" }).name).toBe("TimeoutError");
    expect(fromGatewayError({ ...base, code: "CAPABILITY_UNSUPPORTED" }).name).toBe(
      "UnsupportedCapabilityError",
    );
    expect(fromGatewayError({ ...base, code: "ENGINE_VARIANT_UNAVAILABLE" }).name).toBe(
      "UnsupportedCapabilityError",
    );
    expect(fromGatewayError({ ...base, code: "GATEWAY_PERMISSION_DENIED" }).name).toBe(
      "PermissionDeniedError",
    );
    expect(fromGatewayError({ ...base, code: "PROFILE_NOT_FOUND" }).name).toBe("ProfileError");
    expect(fromGatewayError({ ...base, code: "SESSION_CLOSED" }).name).toBe("TargetClosedError");
    expect(fromGatewayError({ ...base, code: "GATEWAY_SERVER_BUSY" }).name).toBe("ServerBusyError");
    expect(fromGatewayError({ ...base, code: "SOMETHING_ELSE" }).name).toBe("KeresError");
  });

  it("preserves the structured Keres code on every error", () => {
    const error = fromGatewayError({ ...base, code: "PROFILE_LOCKED" });
    expect(error.code).toBe("PROFILE_LOCKED");
    expect(error.message).toBe("boom");
  });
});

describe("action result handling", () => {
  // execute() is exercised through Page tests; here we pin the shape.
  it("completed results carry actionId/status/data", () => {
    const result: ActionResult = {
      actionId: "action_1",
      status: "COMPLETED",
      durationMs: 12,
      data: { url: "https://example.com/" },
    };
    expect(result.status).toBe("COMPLETED");
  });
});
describe("stage12b operation builders", () => {
  it("composes frame-scoped targets through element actions", () => {
    const frame = {
      frame: { type: "css" as const, selector: "#payment" },
      locator: { type: "css" as const, selector: "input#cc" },
    };
    expect(ops.click(frame)).toEqual({
      type: "click",
      target: {
        type: "frame",
        frame: { type: "css", selector: "#payment" },
        locator: { type: "css", selector: "input#cc" },
      },
    });
    expect(ops.fill(frame, "4242")).toEqual({
      type: "fill",
      target: {
        type: "frame",
        frame: { type: "css", selector: "#payment" },
        locator: { type: "css", selector: "input#cc" },
      },
      value: "4242",
    });
  });

  it("serializes upload, storage-state, and route shapes", () => {
    expect(
      ops.setInputFiles({ type: "css", selector: "input[type=file]" }, ["C:\\tmp\\a.png"]),
    ).toEqual({
      type: "setInputFiles",
      target: { type: "locator", locator: { type: "css", selector: "input[type=file]" } },
      files: ["C:\\tmp\\a.png"],
    });
    expect(ops.addRoute({ glob: "**/*.png" }, { kind: "abort" })).toEqual({
      type: "addRoute",
      pattern: { type: "glob", value: "**/*.png" },
      action: { kind: "abort" },
    });
    expect(
      ops.addRoute({ contains: "/api" }, { kind: "fulfill", status: 200, body: "{}" }),
    ).toEqual({
      type: "addRoute",
      pattern: { type: "contains", value: "/api" },
      action: {
        kind: "fulfill",
        status: 200,
        bodyBase64: Buffer.from("{}", "utf-8").toString("base64"),
      },
    });
    expect(ops.clearRoutes()).toEqual({ type: "clearRoutes" });
    expect(ops.exportStorageState()).toEqual({ type: "exportStorageState" });
    expect(ops.importStorageState({ cookies: [], origins: [] })).toEqual({
      type: "importStorageState",
      state: { cookies: [], origins: [] },
    });
    expect(ops.batch([{ operation: { type: "reload" } }])).toEqual({
      type: "batch",
      actions: [{ operation: { type: "reload" } }],
    });
  });

  it("raw input and keyboard builders match the wire schema", () => {
    expect(ops.mouseMove(10, 20)).toEqual({ type: "mouseMove", x: 10, y: 20 });
    expect(ops.wheel(0, -120)).toEqual({ type: "wheel", deltaX: 0, deltaY: -120 });
    expect(ops.keyDown("Shift")).toEqual({ type: "keyDown", key: "Shift" });
    expect(ops.waitForFunction("() => true", 1500)).toEqual({
      type: "waitForFunction",
      script: "() => true",
      timeoutMs: 1500,
    });
    expect(ops.dialogInput("answer")).toEqual({ type: "dialogInput", text: "answer" });
    expect(ops.clearStorage("session")).toEqual({ type: "clearStorage", storageType: "SESSION" });
    expect(ops.screenshotElement({ type: "css", selector: "#hero" }, "jpeg")).toEqual({
      type: "screenshotElement",
      target: { type: "locator", locator: { type: "css", selector: "#hero" } },
      format: "JPEG",
    });
  });
});
