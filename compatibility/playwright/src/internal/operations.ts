/**
 * Operation builders: the typed surface maps 1:1 onto the Keres
 * `AutomationOperation` wire schema (camelCase tagged enums). These builders
 * are the single place that knows the shapes — Page and Locator compose them.
 */

import type { AutomationTransport } from "../wsclient.js";
import { TimeoutError, fromGatewayError, type KeresErrorShape } from "../errors.js";
// --- locators -----------------------------------------------------------------

export type LocatorSpec =
  | { type: "css"; selector: string }
  | { type: "xpath"; expression: string }
  | { type: "text"; text: string; exact?: boolean }
  | { type: "role"; role: string; name?: string }
  | { type: "label"; text: string }
  | { type: "placeholder"; text: string }
  | { type: "testId"; id: string };

/** Serializes a locator spec into the exact `AutomationOperation` shape. */
export function locatorJson(spec: LocatorSpec): Record<string, unknown> {
  switch (spec.type) {
    case "css":
      return { type: "css", selector: spec.selector };
    case "xpath":
      return { type: "xpath", expression: spec.expression };
    case "text":
      return {
        type: "text",
        text: spec.text,
        exact: spec.exact ?? false,
      };
    case "role": {
      const json: Record<string, unknown> = { type: "role", role: spec.role };
      if (spec.name !== undefined) json.name = spec.name;
      return json;
    }
    case "label":
      return { type: "label", text: spec.text };
    case "placeholder":
      return { type: "placeholder", text: spec.text };
    case "testId":
      return { type: "testId", id: spec.id };
  }
}

function target(locator: LocatorSpec): Record<string, unknown> {
  return { type: "locator", locator: locatorJson(locator) };
}

/** A snapshot element reference usable as an operation target. */
export interface ElementRef {
  refId: string;
}

/** Frame-scoped composition: `frame` selects the iframe, `locator` the inner element. */
export interface FrameTargetSpec {
  frame: LocatorSpec;
  locator: LocatorSpec;
}

export type TargetSource = LocatorSpec | ElementRef | FrameTargetSpec;

function targetFrom(source: TargetSource): Record<string, unknown> {
  if ("refId" in source) return { type: "ref", refId: source.refId };
  if ("frame" in source) {
    return {
      type: "frame",
      frame: locatorJson(source.frame),
      locator: locatorJson(source.locator),
    };
  }
  return target(source);
}

// --- wait/navigation options ----------------------------------------------------

export type WaitUntil = "commit" | "domContentLoaded" | "load" | "networkIdle";

function waitUntilJson(waitUntil: WaitUntil): string {
  switch (waitUntil) {
    case "commit":
      return "COMMIT";
    case "domContentLoaded":
      return "DOM_CONTENT_LOADED";
    case "load":
      return "LOAD";
    case "networkIdle":
      // Reserved forward contract on the Rust side; spelled specially there.
      return "network_idle";
  }
}

export type WaitForSelectorState = "visible" | "hidden" | "attached" | "detached";

function selectorStateJson(state: WaitForSelectorState): string {
  switch (state) {
    case "visible":
      return "VISIBLE";
    case "hidden":
      return "HIDDEN";
    case "attached":
      return "ATTACHED";
    case "detached":
      return "DETACHED";
  }
}

export type LoadState = "domContentLoaded" | "load" | "networkIdle";

function loadStateJson(state: LoadState): string {
  switch (state) {
    case "domContentLoaded":
      return "DOM_CONTENT_LOADED";
    case "load":
      return "LOAD";
    case "networkIdle":
      return "NETWORK_IDLE";
  }
}

export interface UrlPattern {
  exact?: string;
  glob?: string;
  contains?: string;
}

/**
 * What a Playwright developer may pass to `waitForURL`.
 *
 * Playwright accepts a string, a RegExp, or a predicate. Keres matches URL
 * patterns by substring/exact/glob, so a string maps to `exact` and a
 * RegExp maps to `contains` over its literal source. Anything else is
 * refused HERE with a clear message — silently sending a malformed pattern
 * used to surface as a cryptic "missing field `value`" from the gateway.
 */
export type UrlPatternInput = UrlPattern | string | RegExp;

function urlPatternJson(pattern: UrlPatternInput): Record<string, unknown> {
  if (typeof pattern === "string") {
    return { type: "exact", value: pattern };
  }
  if (pattern instanceof RegExp) {
    // Keres has no regex URL matcher: use the pattern's literal source and
    // match it as a substring, which is what `/submitted/` means in practice.
    return { type: "contains", value: pattern.source };
  }
  if (pattern.exact !== undefined) {
    return { type: "exact", value: pattern.exact };
  }
  if (pattern.glob !== undefined) return { type: "glob", value: pattern.glob };
  if (pattern.contains !== undefined) {
    return { type: "contains", value: pattern.contains };
  }
  throw new TypeError("waitForURL needs a URL string, a RegExp, or { exact | glob | contains }");
}

// --- cookie/storage models --------------------------------------------------------

export interface CookieInput {
  name: string;
  value: string;
  domain?: string;
  path?: string;
  secure?: boolean;
  httpOnly?: boolean;
  sameSite?: "Strict" | "Lax" | "None";
  expiresMs?: number;
  url?: string;
}

function cookieJson(cookie: CookieInput): Record<string, unknown> {
  const json: Record<string, unknown> = {
    name: cookie.name,
    value: cookie.value,
  };
  if (cookie.domain !== undefined) json.domain = cookie.domain;
  if (cookie.path !== undefined) json.path = cookie.path;
  if (cookie.secure !== undefined) json.secure = cookie.secure;
  if (cookie.httpOnly !== undefined) json.httpOnly = cookie.httpOnly;
  if (cookie.sameSite !== undefined) json.sameSite = cookie.sameSite;
  if (cookie.expiresMs !== undefined) json.expiresMs = cookie.expiresMs;
  if (cookie.url !== undefined) {
    // Derive domain/path defaults from an URL form for convenience.
    try {
      const parsed = new URL(cookie.url);
      json.domain ??= parsed.hostname;
      json.path ??= "/";
    } catch {
      /* let the server validate instead */
    }
  }
  json.domain ??= "";
  json.path ??= "/";
  return json;
}

// --- execution ---------------------------------------------------------------------

/** The structured result every automation action returns. */
export interface ActionResult {
  actionId: string;
  status: "COMPLETED" | "FAILED" | "CANCELLED" | "TIMEOUT";
  durationMs: number;
  data?: unknown;
  error?: KeresErrorShape;
}

/**
 * Extra time the CLIENT waits beyond the operation's own timeout.
 *
 * The operation timeout is the SERVER's deadline: the server stops working
 * and answers with a structured ACTION_TIMEOUT. If the client used the same
 * number, the transport timeout would fire first and the caller would get a
 * generic "timed out" instead of the honest "the action timed out" — and,
 * worse, the operation was still running server-side.
 */
const CLIENT_TIMEOUT_GRACE_MS = 2_000;

/**
 * Executes one operation against a page. Action failures arrive as structured
 * results (status FAILED) rather than transport errors — translate both into
 * the typed error surface so callers only ever catch one hierarchy.
 */
export async function execute(
  connection: AutomationTransport,
  sessionId: string,
  pageId: string,
  operation: Record<string, unknown>,
  timeoutMs?: number,
): Promise<ActionResult> {
  const transportTimeout =
    timeoutMs === undefined ? undefined : timeoutMs + CLIENT_TIMEOUT_GRACE_MS;
  const result = (await connection.request(
    "automation.execute",
    {
      request: { sessionId, operation: { ...operation, pageId } },
    },
    transportTimeout,
  )) as ActionResult;
  if (result.status === "FAILED") {
    throw fromGatewayError(
      result.error ?? {
        code: "ACTION_FAILED",
        message: "the automation action failed",
        category: "AUTOMATION",
      },
    );
  }
  if (result.status === "TIMEOUT") {
    throw new TimeoutError({
      code: "ACTION_TIMEOUT",
      message: "the automation action timed out",
      category: "AUTOMATION",
    });
  }
  return result;
}

/** Unwraps `ActionResult.data` payloads produced by the engine adapters. */
export async function executeData<T>(
  connection: AutomationTransport,
  sessionId: string,
  pageId: string,
  operation: Record<string, unknown>,
  timeoutMs?: number,
): Promise<T> {
  const result = await execute(connection, sessionId, pageId, operation, timeoutMs);
  return result.data as T;
}

export function resultData(result: ActionResult): unknown {
  return result.data;
}

// --- concrete builders ----------------------------------------------------------------

export const ops = {
  navigate: (
    url: string,
    options?: { waitUntil?: WaitUntil; timeoutMs?: number },
  ): Record<string, unknown> => ({
    type: "navigate",
    url,
    ...(options?.waitUntil ? { waitUntil: waitUntilJson(options.waitUntil) } : {}),
  }),
  reload: (): Record<string, unknown> => ({ type: "reload" }),
  back: (): Record<string, unknown> => ({ type: "back" }),
  forward: (): Record<string, unknown> => ({ type: "forward" }),
  click: (source: TargetSource, clickCount?: number): Record<string, unknown> => ({
    type: "click",
    target: targetFrom(source),
    ...(clickCount !== undefined ? { clickCount } : {}),
  }),
  doubleClick: (source: TargetSource): Record<string, unknown> => ({
    type: "doubleClick",
    target: targetFrom(source),
  }),
  fill: (source: TargetSource, value: string): Record<string, unknown> => ({
    type: "fill",
    target: targetFrom(source),
    value,
  }),
  typeText: (source: TargetSource, text: string): Record<string, unknown> => ({
    type: "typeText",
    target: targetFrom(source),
    text,
  }),
  press: (source: TargetSource, key: string): Record<string, unknown> => ({
    type: "press",
    target: targetFrom(source),
    key,
  }),
  selectOption: (source: TargetSource, values: string[]): Record<string, unknown> => ({
    type: "selectOption",
    target: targetFrom(source),
    values,
  }),
  check: (source: TargetSource): Record<string, unknown> => ({
    type: "check",
    target: targetFrom(source),
  }),
  uncheck: (source: TargetSource): Record<string, unknown> => ({
    type: "uncheck",
    target: targetFrom(source),
  }),
  hover: (source: TargetSource): Record<string, unknown> => ({
    type: "hover",
    target: targetFrom(source),
  }),
  focus: (source: TargetSource): Record<string, unknown> => ({
    type: "focus",
    target: targetFrom(source),
  }),
  scroll: (x: number, y: number): Record<string, unknown> => ({
    type: "scroll",
    x,
    y,
  }),
  waitForSelector: (
    spec: LocatorSpec,
    state: WaitForSelectorState,
    timeoutMs?: number,
  ): Record<string, unknown> => ({
    type: "waitForSelector",
    locator: locatorJson(spec),
    state: selectorStateJson(state),
    ...(timeoutMs !== undefined ? { timeoutMs } : {}),
  }),
  waitForUrl: (pattern: UrlPatternInput, timeoutMs?: number): Record<string, unknown> => ({
    type: "waitForUrl",
    pattern: urlPatternJson(pattern),
    ...(timeoutMs !== undefined ? { timeoutMs } : {}),
  }),
  waitForLoadState: (state: LoadState, timeoutMs?: number): Record<string, unknown> => ({
    type: "waitForLoadState",
    state: loadStateJson(state),
    ...(timeoutMs !== undefined ? { timeoutMs } : {}),
  }),
  evaluate: (script: string): Record<string, unknown> => ({
    type: "evaluate",
    script,
  }),
  snapshot: (limits?: {
    maxElements?: number;
    maxTextLength?: number;
    interactiveOnly?: boolean;
    visibleOnly?: boolean;
  }): Record<string, unknown> => ({
    type: "snapshot",
    ...(limits ? { limits } : {}),
  }),
  screenshot: (options: {
    mode: "viewport" | "fullPage" | "element";
    format?: "png" | "jpeg";
    quality?: number;
    fullPage?: boolean;
  }): Record<string, unknown> => ({
    type: "screenshot",
    options: {
      mode:
        options.mode === "fullPage"
          ? "FULL_PAGE"
          : options.mode === "element"
            ? "ELEMENT"
            : "VIEWPORT",
      format: options.format === "jpeg" ? "JPEG" : "PNG",
      ...(options.quality !== undefined ? { quality: options.quality } : {}),
      fullPage: options.mode === "fullPage",
    },
  }),
  getText: (source: TargetSource): Record<string, unknown> => ({
    type: "getText",
    target: targetFrom(source),
  }),
  getAttribute: (source: TargetSource, name: string): Record<string, unknown> => ({
    type: "getAttribute",
    target: targetFrom(source),
    name,
  }),
  isVisible: (source: TargetSource): Record<string, unknown> => ({
    type: "isVisible",
    target: targetFrom(source),
  }),
  isEnabled: (source: TargetSource): Record<string, unknown> => ({
    type: "isEnabled",
    target: targetFrom(source),
  }),
  isChecked: (source: TargetSource): Record<string, unknown> => ({
    type: "isChecked",
    target: targetFrom(source),
  }),
  getCookies: (): Record<string, unknown> => ({ type: "getCookies" }),
  setCookie: (cookie: CookieInput): Record<string, unknown> => ({
    type: "setCookie",
    cookie: cookieJson(cookie),
  }),
  deleteCookie: (name: string, url: string): Record<string, unknown> => ({
    type: "deleteCookie",
    name,
    url,
  }),
  clearCookies: (): Record<string, unknown> => ({ type: "clearCookies" }),
  getStorage: (storageType: "local" | "session"): Record<string, unknown> => ({
    type: "getStorage",
    storageType: storageType === "local" ? "LOCAL" : "SESSION",
  }),
  setStorage: (
    storageType: "local" | "session",
    key: string,
    value: string,
  ): Record<string, unknown> => ({
    type: "setStorage",
    storageType: storageType === "local" ? "LOCAL" : "SESSION",
    key,
    value,
  }),
  removeStorage: (storageType: "local" | "session", key: string): Record<string, unknown> => ({
    type: "removeStorage",
    storageType: storageType === "local" ? "LOCAL" : "SESSION",
    key,
  }),
  listFrames: (): Record<string, unknown> => ({ type: "listFrames" }),
  listDownloads: (): Record<string, unknown> => ({ type: "listDownloads" }),
  dialogAccept: (): Record<string, unknown> => ({ type: "dialogAccept" }),
  dialogDismiss: (): Record<string, unknown> => ({ type: "dialogDismiss" }),
  // --- Stage 12B ---------------------------------------------------------------
  blur: (source: TargetSource): Record<string, unknown> => ({
    type: "blur",
    target: targetFrom(source),
  }),
  scrollIntoView: (source: TargetSource): Record<string, unknown> => ({
    type: "scrollIntoView",
    target: targetFrom(source),
  }),
  keyDown: (key: string): Record<string, unknown> => ({ type: "keyDown", key }),
  keyUp: (key: string): Record<string, unknown> => ({ type: "keyUp", key }),
  insertText: (text: string): Record<string, unknown> => ({ type: "insertText", text }),
  mouseMove: (x: number, y: number): Record<string, unknown> => ({
    type: "mouseMove",
    x,
    y,
  }),
  mouseClick: (x: number, y: number, clickCount?: number): Record<string, unknown> => ({
    type: "mouseClick",
    x,
    y,
    ...(clickCount !== undefined ? { clickCount } : {}),
  }),
  mouseDown: (): Record<string, unknown> => ({ type: "mouseDown" }),
  mouseUp: (): Record<string, unknown> => ({ type: "mouseUp" }),
  wheel: (deltaX: number, deltaY: number): Record<string, unknown> => ({
    type: "wheel",
    deltaX,
    deltaY,
  }),
  waitForFunction: (script: string, timeoutMs?: number): Record<string, unknown> => ({
    type: "waitForFunction",
    script,
    ...(timeoutMs !== undefined ? { timeoutMs } : {}),
  }),
  getProperty: (source: TargetSource, name: string): Record<string, unknown> => ({
    type: "getProperty",
    target: targetFrom(source),
    name,
  }),
  getHtml: (source: TargetSource): Record<string, unknown> => ({
    type: "getHtml",
    target: targetFrom(source),
  }),
  isEditable: (source: TargetSource): Record<string, unknown> => ({
    type: "isEditable",
    target: targetFrom(source),
  }),
  clearStorage: (storageType: "local" | "session"): Record<string, unknown> => ({
    type: "clearStorage",
    storageType: storageType === "local" ? "LOCAL" : "SESSION",
  }),
  dialogInput: (text: string): Record<string, unknown> => ({ type: "dialogInput", text }),
  listNetworkRequests: (): Record<string, unknown> => ({ type: "listNetworkRequests" }),
  batch: (
    actions: Array<{ actionId?: string; operation: Record<string, unknown> }>,
  ): Record<string, unknown> => ({
    type: "batch",
    actions: actions.map((action) => ({
      ...(action.actionId !== undefined ? { actionId: action.actionId } : {}),
      operation: action.operation,
    })),
  }),
  setInputFiles: (source: TargetSource, files: string[]): Record<string, unknown> => ({
    type: "setInputFiles",
    target: targetFrom(source),
    files,
  }),
  screenshotElement: (
    source: TargetSource,
    format?: "png" | "jpeg",
    quality?: number,
  ): Record<string, unknown> => ({
    type: "screenshotElement",
    target: targetFrom(source),
    format: format === "jpeg" ? "JPEG" : "PNG",
    ...(quality !== undefined ? { quality } : {}),
  }),
  exportStorageState: (): Record<string, unknown> => ({ type: "exportStorageState" }),
  importStorageState: (state: StorageStateDocument): Record<string, unknown> => ({
    type: "importStorageState",
    state,
  }),
  addRoute: (pattern: UrlPattern, action: RouteActionInput): Record<string, unknown> => ({
    type: "addRoute",
    pattern: urlPatternJson(pattern),
    action: routeActionJson(action),
  }),
  clearRoutes: (pattern?: UrlPattern): Record<string, unknown> => ({
    type: "clearRoutes",
    ...(pattern ? { pattern: urlPatternJson(pattern) } : {}),
  }),
};

/** Playwright `storageState` document shape. */
export interface StorageStateOrigin {
  origin: string;
  localStorage: Array<{ key: string; value: string }>;
  sessionStorage: Array<{ key: string; value: string }>;
}

export interface StorageStateDocument {
  cookies: Array<CookieInput & { sameSite?: string; expiresMs?: number }>;
  origins: StorageStateOrigin[];
}

/** Declarative route action: abort or fulfill (never a per-request callback). */
export type RouteActionInput =
  | { kind: "abort" }
  | {
      kind: "fulfill";
      status: number;
      headers?: Record<string, string>;
      bodyBase64?: string;
      body?: string;
    };

export function routeActionJson(action: RouteActionInput): Record<string, unknown> {
  if (action.kind === "abort") return { kind: "abort" };
  const json: Record<string, unknown> = {
    kind: "fulfill",
    status: action.status,
    ...(action.headers ? { headers: action.headers } : {}),
  };
  if (action.bodyBase64 !== undefined) {
    json.bodyBase64 = action.bodyBase64;
  } else if (action.body !== undefined) {
    json.bodyBase64 = Buffer.from(action.body, "utf-8").toString("base64");
  }
  return json;
}
