import { Page } from "./page.js";
import type { AutomationTransport } from "./wsclient.js";

interface SessionSummary {
  sessionId: string;
  engine: string;
}

interface PageSummary {
  pageId: string;
  url: string;
  title: string;
}

export interface ConnectResult {
  attached: boolean;
  session: SessionSummary;
  pages: PageSummary[];
}

/**
 * The Playwright-facing browser handle. Maps onto ONE Keres session bound to
 * the profile chosen at connect time — never a new browser process.
 *
 * `close()` disconnects the automation client only; Keres owns the session
 * and profile lifecycle (stage11.md §48 semantics).
 */
export class Browser {
  readonly sessionId: string;
  readonly engine: string;
  /** True when an existing API-client-owned session was reused. */
  readonly attached: boolean;

  private pages = new Map<string, Page>();

  constructor(
    private readonly connection: AutomationTransport,
    result: ConnectResult,
  ) {
    this.sessionId = result.session.sessionId;
    this.engine = result.session.engine;
    this.attached = result.attached;
    for (const page of result.pages) {
      this.trackPage(page);
    }
  }

  /** The single default context view over this Keres session. */
  contexts(): [Context] {
    return [new Context(this)];
  }

  /** Creates (or returns) a page within the session. */
  async newPage(): Promise<Page> {
    const existing = [...this.pages.values()];
    if (existing.length > 0 && !this.attached) {
      // Playwright's newPage creates a fresh page; Keres sessions already
      // auto-created one at connect — reuse it exactly once.
      return existing[0];
    }
    if (existing.length > 0) {
      return existing[0];
    }
    const page = (await this.connection.request("page.create", {
      sessionId: this.sessionId,
    })) as PageSummary;
    return this.trackPage(page);
  }

  /** All currently tracked pages of this session. */
  pagesList(): Page[] {
    return [...this.pages.values()];
  }

  async closePage(pageId: string): Promise<void> {
    const page = this.pages.get(pageId);
    if (page) {
      await page.close();
      return;
    }
    await this.connection.request("page.close", {
      sessionId: this.sessionId,
      pageId,
    });
  }

  /** Disconnects the client. The Keres session/profile remain running. */
  async close(): Promise<void> {
    this.pages.clear();
    await this.connection.close();
  }

  /** Typed capability report for this session's engine. */
  async capabilities(): Promise<Array<{ name: string; support: string; note?: string }>> {
    const result = (await this.connection.request("automation.capabilities", {
      sessionId: this.sessionId,
    })) as { capabilities?: Array<{ name: string; support: string; note?: string }> };
    return result.capabilities ?? [];
  }

  internalConnection(): AutomationTransport {
    return this.connection;
  }

  internalSessionId(): string {
    return this.sessionId;
  }

  trackPage(summary: PageSummary): Page {
    if (this.pages.has(summary.pageId)) {
      return this.pages.get(summary.pageId)!;
    }
    const connection = this.connection;
    const page = new Page(
      connection,
      this.sessionId,
      summary.pageId,
      {
        url: summary.url,
        title: summary.title,
      },
      (pageId) => this.pages.delete(pageId),
    );
    this.pages.set(summary.pageId, page);
    return page;
  }

  /** Lists server-side pages and refreshes local tracking. */
  async refreshPages(): Promise<Page[]> {
    const result = (await this.connection.request("pages.list", {
      sessionId: this.sessionId,
    })) as { pages: PageSummary[] };
    for (const summary of result.pages) {
      if (!this.pages.has(summary.pageId)) {
        this.trackPage(summary);
      } else {
        const page = this.pages.get(summary.pageId)!;
        (page as unknown as { state: { url: string; title: string } }).state = {
          url: summary.url,
          title: summary.title,
        };
      }
    }
    return this.pagesList();
  }
}

/** Playwright BrowserContext view over the same Keres session. Profile ≠ Context: the persistent identity stays with the Keres profile. */
export class Context {
  constructor(private readonly browser: Browser) {}

  pages(): Page[] {
    return this.browser.pagesList();
  }

  async newPage(): Promise<Page> {
    return this.browser.newPage();
  }

  async cookies(timeoutMs?: number) {
    const pages = this.browser.pagesList();
    if (pages.length === 0) return [];
    return pages[0].cookies(timeoutMs);
  }
}
