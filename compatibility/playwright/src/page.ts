import { fromGatewayError, type KeresErrorShape } from "./errors.js";
import {
  execute,
  executeData,
  ops,
  type CookieInput,
  type LoadState,
  type LocatorSpec,
  type StorageStateDocument,
  type UrlPattern,
  type UrlPatternInput,
  type WaitUntil,
  type WaitForSelectorState,
} from "./internal/operations.js";
import { Locator } from "./locator.js";
import type { AutomationTransport, EventChannel } from "./wsclient.js";

export interface SnapshotElement {
  refId: string;
  tag: string;
  role?: string;
  name?: string;
  text?: string;
  value?: string;
  states: {
    visible: boolean;
    enabled: boolean;
    checked: boolean;
    editable: boolean;
  };
  selector?: string;
  children: SnapshotElement[];
}

export interface PageSnapshot {
  pageId: string;
  url: string;
  title: string;
  elements: SnapshotElement[];
  truncated: boolean;
}

interface ScreenshotData {
  format: string;
  mime: string;
  base64: string;
  width: number;
  height: number;
}

/** Playwright-style typed event emitter (subset). */
type PageEventMap = {
  console: { level: string; text: string };
  dialog: { kind: string; message: string };
  download: { url: string; filename: string };
  pageerror: { text: string };
  request: { url: string; method: string };
  response: { url: string; status?: number };
};

interface NetworkRequestSummaryView {
  requestId: string;
  url: string;
  method: string;
  resourceType?: string;
  status?: number;
  failed: boolean;
}

export class Page {
  /** Keres page id — stable identifier used by every operation. */
  readonly id: string;

  constructor(
    private readonly connection: AutomationTransport,
    readonly sessionId: string,
    pageId: string,
    private state: { url: string; title: string },
    private readonly onClose?: (pageId: string) => void,
  ) {
    this.id = pageId;
    this.unsubscribeEvents = connection.onEvent((channel, payload) => {
      if (channel !== ("automation" satisfies EventChannel)) return;
      this.onAutomationEvent(payload as Record<string, unknown>);
    });
    const run = (operation: Record<string, unknown>, timeoutMs?: number): Promise<unknown> =>
      this.run(operation, timeoutMs);
    this.keyboard = {
      down: (key: string) => run(ops.keyDown(key)).then(() => undefined),
      up: (key: string) => run(ops.keyUp(key)).then(() => undefined),
      insertText: (text: string) => run(ops.insertText(text)).then(() => undefined),
      press: async (key: string, timeoutMs?: number) =>
        void (await this.runBatch(
          [{ operation: ops.keyDown(key) }, { operation: ops.keyUp(key) }],
          timeoutMs,
        )),
    };
    this.mouse = {
      move: (x: number, y: number) => run(ops.mouseMove(x, y)).then(() => undefined),
      click: (x: number, y: number, options?: { clickCount?: number }) =>
        run(ops.mouseClick(x, y, options?.clickCount)).then(() => undefined),
      down: () => run(ops.mouseDown()).then(() => undefined),
      up: () => run(ops.mouseUp()).then(() => undefined),
      wheel: (deltaX: number, deltaY: number) =>
        run(ops.wheel(deltaX, deltaY)).then(() => undefined),
    };
  }

  private readonly unsubscribeEvents: () => void;
  private closed = false;

  /** Playwright-shaped keyboard namespace over governed key operations. */
  readonly keyboard: {
    down(key: string): Promise<void>;
    up(key: string): Promise<void>;
    insertText(text: string): Promise<void>;
    press(key: string, timeoutMs?: number): Promise<void>;
  };

  /** Playwright-shaped mouse namespace over governed mouse operations. */
  readonly mouse: {
    move(x: number, y: number): Promise<void>;
    click(x: number, y: number, options?: { clickCount?: number }): Promise<void>;
    down(): Promise<void>;
    up(): Promise<void>;
    wheel(deltaX: number, deltaY: number): Promise<void>;
  };

  private listeners = new Map<string, Set<(payload: never) => void>>();

  /** Subscribes to a page event ('console' | 'dialog' | 'download' | ...). */
  on<K extends keyof PageEventMap>(
    event: K,
    handler: (payload: PageEventMap[K]) => void,
  ): () => void {
    const set = this.listeners.get(event) ?? new Set();
    set.add(handler as (payload: never) => void);
    this.listeners.set(event, set);
    return () => set.delete(handler as (payload: never) => void);
  }

  private emit<K extends keyof PageEventMap>(event: K, payload: PageEventMap[K]) {
    for (const handler of this.listeners.get(event) ?? []) {
      (handler as (p: PageEventMap[K]) => void)(payload);
    }
  }

  private onAutomationEvent(payload: Record<string, unknown>): void {
    if (payload["pageId"] !== undefined && payload["pageId"] !== this.id) return;
    switch (payload["type"]) {
      case "NAVIGATION_COMPLETED":
      case "NAVIGATION_STARTED":
        if (typeof payload["url"] === "string") this.state.url = payload["url"];
        break;
      case "CONSOLE_MESSAGE":
        this.emit("console", {
          level: String(payload["level"] ?? "log"),
          text: String(payload["text"] ?? ""),
        });
        break;
      case "DIALOG_OPENED":
        this.emit("dialog", {
          kind: String(payload["kind"] ?? "alert"),
          message: String(payload["message"] ?? ""),
        });
        break;
      case "DOWNLOAD_STARTED":
        this.emit("download", {
          url: String(payload["url"] ?? ""),
          filename: String(payload["filename"] ?? ""),
        });
        break;
      case "PAGE_ERROR":
        this.emit("pageerror", { text: String(payload["text"] ?? "") });
        break;
      case "NETWORK_REQUEST":
        this.emit("request", {
          url: String(payload["url"] ?? ""),
          method: String(payload["method"] ?? "GET"),
        });
        break;
      case "NETWORK_RESPONSE":
        this.emit("response", {
          url: String(payload["url"] ?? ""),
          status: typeof payload["status"] === "number" ? (payload["status"] as number) : undefined,
        });
        break;
      default:
        break;
    }
  }

  // --- execution core -------------------------------------------------------

  /** @internal Runs one operation against this page and unwraps results. */
  run<T = unknown>(operation: Record<string, unknown>, timeoutMs?: number): Promise<T> {
    this.assertOpen();
    return execute(this.connection, this.sessionId, this.id, operation, timeoutMs) as Promise<T>;
  }

  /**
   * @internal Runs one operation and unwraps `ActionResult.data` — every
   * engine adapter stores its operation-specific payload there.
   */
  /** @internal */
  runData<T>(operation: Record<string, unknown>, timeoutMs?: number): Promise<T> {
    this.assertOpen();
    return executeData<T>(this.connection, this.sessionId, this.id, operation, timeoutMs);
  }

  private assertOpen(): void {
    if (this.closed) {
      throw fromGatewayError({
        code: "PAGE_CLOSED",
        message: "the page has been closed",
        category: "SESSION",
      } satisfies KeresErrorShape);
    }
  }

  // --- navigation -------------------------------------------------------------

  async goto(
    url: string,
    options?: { waitUntil?: WaitUntil; timeoutMs?: number },
  ): Promise<{ url: string; status: string }> {
    const result = await this.runData<{
      url: string;
      title?: string | null;
      status: string;
    }>(ops.navigate(url, options), options?.timeoutMs);
    this.state.url = result.url;
    if (result.title) this.state.title = result.title;
    return { url: result.url, status: result.status };
  }

  async reload(options?: { timeoutMs?: number }): Promise<void> {
    await this.run(ops.reload(), options?.timeoutMs);
  }

  async back(options?: { timeoutMs?: number }): Promise<void> {
    const result = await this.runData<string>(ops.back(), options?.timeoutMs);
    // The server reports where the history navigation landed; without it
    // `page.url()` would keep showing the pre-navigation address.
    if (result) this.state.url = result;
  }

  async forward(options?: { timeoutMs?: number }): Promise<void> {
    const result = await this.runData<string>(ops.forward(), options?.timeoutMs);
    if (result) this.state.url = result;
  }

  /** Last known URL (updated by navigation operations and events). */
  url(): string {
    return this.state.url;
  }

  async title(options?: { timeoutMs?: number }): Promise<string> {
    const snapshot = await this.snapshot({ maxElements: 0 }, options?.timeoutMs);
    this.state.title = snapshot.title;
    return snapshot.title;
  }

  // --- locators ------------------------------------------------------------------

  locator(selector: string): Locator {
    return new Locator(this, cssLike(selector));
  }

  $(selector: string): Locator {
    return this.locator(selector);
  }

  getByRole(role: string, options?: { name?: string }): Locator {
    return new Locator(this, {
      type: "role",
      role,
      ...(options?.name !== undefined ? { name: options.name } : {}),
    });
  }

  getByText(text: string, options?: { exact?: boolean }): Locator {
    return new Locator(this, {
      type: "text",
      text,
      exact: options?.exact ?? false,
    });
  }

  getByLabel(text: string): Locator {
    return new Locator(this, { type: "label", text });
  }

  getByPlaceholder(text: string): Locator {
    return new Locator(this, { type: "placeholder", text });
  }

  getByTestId(id: string): Locator {
    return new Locator(this, { type: "testId", id });
  }

  /**
   * Scopes subsequent locators inside the `<iframe>` matched by `selector`.
   * Cross-origin safe: resolution happens engine-side.
   */
  frameLocator(selector: string): FrameLocator {
    return new FrameLocator(this, cssLike(selector));
  }

  // --- waits ------------------------------------------------------------------------

  async waitForSelector(
    spec: LocatorSpec,
    options?: { state?: WaitForSelectorState; timeoutMs?: number },
  ): Promise<void> {
    await this.run(
      ops.waitForSelector(spec, options?.state ?? "visible", options?.timeoutMs),
      options?.timeoutMs,
    );
  }

  async waitForURL(pattern: UrlPatternInput, options?: { timeoutMs?: number }): Promise<void> {
    const result = await this.runData<{ url?: string }>(
      ops.waitForUrl(pattern, options?.timeoutMs),
      options?.timeoutMs,
    );
    // A click that submits a form navigates without the client seeing it.
    // The wait reports where the page ended up, so the cached URL stays
    // truthful — `page.url()` must never show a stale address.
    if (result?.url) this.state.url = result.url;
  }

  async waitForLoadState(state?: LoadState, options?: { timeoutMs?: number }): Promise<void> {
    await this.run(ops.waitForLoadState(state ?? "load", options?.timeoutMs), options?.timeoutMs);
  }

  async waitForFunction(script: string, options?: { timeoutMs?: number }): Promise<void> {
    await this.run(ops.waitForFunction(script, options?.timeoutMs), options?.timeoutMs);
  }

  async waitForTimeout(ms: number): Promise<void> {
    await this.run({ type: "waitForTimeout", ms });
  }

  // --- inspection ----------------------------------------------------------------------

  async snapshot(
    limits?: {
      maxElements?: number;
      maxTextLength?: number;
      interactiveOnly?: boolean;
      visibleOnly?: boolean;
    },
    timeoutMs?: number,
  ): Promise<PageSnapshot> {
    const result = await this.runData<PageSnapshot>(ops.snapshot(limits), timeoutMs);
    this.state.url = result.url;
    this.state.title = result.title;
    return result;
  }

  async screenshot(options?: {
    fullPage?: boolean;
    format?: "png" | "jpeg";
    quality?: number;
    timeoutMs?: number;
  }): Promise<Buffer> {
    const mode = options?.fullPage === true ? "fullPage" : ("viewport" as const);
    const result = await this.runData<ScreenshotData>(
      ops.screenshot({
        mode,
        format: options?.format,
        quality: options?.quality,
      }),
      options?.timeoutMs,
    );
    return Buffer.from(result.base64, "base64");
  }

  async evaluate<T = unknown>(script: string, timeoutMs?: number): Promise<T> {
    return this.runData<T>(ops.evaluate(script), timeoutMs);
  }

  // --- cookies & storage ---------------------------------------------------------

  async cookies(timeoutMs?: number): Promise<Array<Record<string, unknown>>> {
    return this.runData<Array<Record<string, unknown>>>(ops.getCookies(), timeoutMs);
  }

  async addCookie(cookie: CookieInput, timeoutMs?: number): Promise<void> {
    await this.run(ops.setCookie(cookie), timeoutMs);
  }

  async clearCookies(timeoutMs?: number): Promise<void> {
    await this.run(ops.clearCookies(), timeoutMs);
  }

  async storage(
    kind: "local" | "session",
    timeoutMs?: number,
  ): Promise<Array<{ key: string; value: string }>> {
    return this.runData<Array<{ key: string; value: string }>>(ops.getStorage(kind), timeoutMs);
  }

  async clearStorage(kind: "local" | "session", timeoutMs?: number): Promise<void> {
    await this.run(ops.clearStorage(kind), timeoutMs);
  }

  /**
   * Exports a Playwright-compatible storage state: session cookies plus the
   * local/session storage of THIS page's origin (documented Stage 12B scope).
   */
  async storageState(timeoutMs?: number): Promise<StorageStateDocument> {
    return this.runData<StorageStateDocument>(ops.exportStorageState(), timeoutMs);
  }

  /**
   * Imports a storage state: cookies apply browser-wide; origin entries apply
   * when this page already sits on their origin. Never navigates.
   */
  async setState(
    state: StorageStateDocument,
    timeoutMs?: number,
  ): Promise<{
    cookiesSet: number;
    originsApplied: number;
    originsSkipped: string[];
  }> {
    return this.runData(ops.importStorageState(state), timeoutMs);
  }

  // --- frames / network / downloads -----------------------------------------------

  async frames(
    timeoutMs?: number,
  ): Promise<Array<{ frameId: string; parentId?: string; url: string; name?: string }>> {
    return this.runData(ops.listFrames(), timeoutMs);
  }

  async listNetworkRequests(timeoutMs?: number): Promise<NetworkRequestSummaryView[]> {
    return this.runData(ops.listNetworkRequests(), timeoutMs);
  }

  async downloads(timeoutMs?: number): Promise<
    Array<{
      id: string;
      url: string;
      filename: string;
      state: string;
    }>
  > {
    return this.runData(ops.listDownloads(), timeoutMs);
  }

  // --- dialogs ----------------------------------------------------------------------------

  async dialogAccept(timeoutMs?: number): Promise<void> {
    await this.run(ops.dialogAccept(), timeoutMs);
  }

  async dialogDismiss(timeoutMs?: number): Promise<void> {
    await this.run(ops.dialogDismiss(), timeoutMs);
  }

  async dialogInput(text: string, timeoutMs?: number): Promise<void> {
    await this.run(ops.dialogInput(text), timeoutMs);
  }

  // --- routes & batches ---------------------------------------------------------------

  /**
   * Registers a declarative route. Requests matching the glob are aborted or
   * fulfilled per the action; everything else continues untouched.
   */
  async route(
    globOrPattern: string | UrlPattern,
    action: Parameters<typeof ops.addRoute>[1],
    timeoutMs?: number,
  ): Promise<void> {
    const pattern = typeof globOrPattern === "string" ? { glob: globOrPattern } : globOrPattern;
    await this.run(ops.addRoute(pattern, action), timeoutMs);
  }

  async unroute(globOrPattern?: string | UrlPattern, timeoutMs?: number): Promise<void> {
    const pattern =
      globOrPattern === undefined
        ? undefined
        : typeof globOrPattern === "string"
          ? { glob: globOrPattern }
          : globOrPattern;
    await this.run(ops.clearRoutes(pattern), timeoutMs);
  }

  /** Runs ordered sub-operations; execution stops at the first failure. */
  async runBatch(
    actions: Array<{ actionId?: string; operation: Record<string, unknown> }>,
    timeoutMs?: number,
  ): Promise<{
    completed: number;
    failed: boolean;
    remaining: number;
    results: Array<Record<string, unknown>>;
  }> {
    return this.runData(ops.batch(actions), timeoutMs);
  }

  // --- lifecycle --------------------------------------------------------------------------

  /** Closes this page through Keres. The session and profile stay alive. */
  async close(): Promise<void> {
    this.closed = true;
    this.unsubscribeEvents();
    try {
      await this.connection.request("page.close", {
        sessionId: this.sessionId,
        pageId: this.id,
      });
    } finally {
      this.onClose?.(this.id);
    }
  }
}

/**
 * A locator factory scoped to an `<iframe>` selected by CSS. Mirrors
 * Playwright's frameLocator composition without exposing native ids.
 */
export class FrameLocator {
  constructor(
    private readonly page: Page,
    private readonly frame: LocatorSpec,
  ) {}

  locator(selector: string): Locator {
    return new Locator(this.page, cssLike(selector), this.frame);
  }

  getByText(text: string, options?: { exact?: boolean }): Locator {
    return new Locator(
      this.page,
      { type: "text", text, exact: options?.exact ?? false },
      this.frame,
    );
  }
}

/**
 * Accepts CSS selectors directly and falls back to `xpath=` / `text=` prefixed
 * forms, mirroring common Playwright convenience without duplicating its full
 * selector parser.
 */
function cssLike(selector: string): LocatorSpec {
  if (selector.startsWith("xpath=")) {
    return { type: "xpath", expression: selector.slice("xpath=".length) };
  }
  if (selector.startsWith("text=")) {
    return { type: "text", text: selector.slice("text=".length) };
  }
  return { type: "css", selector };
}
