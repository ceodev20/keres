import type {
  ElementRef,
  FrameTargetSpec,
  LocatorSpec,
  TargetSource,
} from "./internal/operations.js";
import { ops } from "./internal/operations.js";
import type { Page } from "./page.js";

/**
 * A lazy handle to one element-matching rule, resolved at action time by the
 * Keres engine adapters (never a stale client-side element id). Optionally
 * scoped to an `<iframe>` (frame-scoped locators).
 */
export class Locator {
  private readonly page: Page;
  private readonly spec: LocatorSpec;
  private readonly ref?: ElementRef;
  private readonly frame?: LocatorSpec;

  constructor(page: Page, spec: LocatorSpec, frame?: LocatorSpec) {
    this.page = page;
    this.spec = spec;
    this.frame = frame;
  }

  /** Resolves via an explicit snapshot ref instead of a locator (power users). */
  static fromRef(page: Page, refId: string): Locator {
    const instance = new Locator(page, { type: "css", selector: "__ref__" });
    (instance as unknown as { ref?: ElementRef }).ref = { refId };
    return instance;
  }

  /** @internal The composed operation target for this locator. */
  get source(): TargetSource {
    if (this.ref) return this.ref;
    if (this.frame) {
      const composed: FrameTargetSpec = { frame: this.frame, locator: this.spec };
      return composed;
    }
    return this.spec;
  }

  async click(options?: { clickCount?: number; timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.click(this.source, options?.clickCount), options?.timeoutMs);
  }

  async dblclick(options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.doubleClick(this.source), options?.timeoutMs);
  }

  async fill(value: string, options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.fill(this.source, value), options?.timeoutMs);
  }

  /** Types like a keyboard (per-key events); use `fill` for direct value set. */
  async type(text: string, options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.typeText(this.source, text), options?.timeoutMs);
  }

  async press(key: string, options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.press(this.source, key), options?.timeoutMs);
  }

  async selectOption(values: string | string[], options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(
      ops.selectOption(this.source, Array.isArray(values) ? values : [values]),
      options?.timeoutMs,
    );
  }

  async check(options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.check(this.source), options?.timeoutMs);
  }

  async uncheck(options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.uncheck(this.source), options?.timeoutMs);
  }

  async hover(options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.hover(this.source), options?.timeoutMs);
  }

  async focus(options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.focus(this.source), options?.timeoutMs);
  }

  async blur(options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.blur(this.source), options?.timeoutMs);
  }

  async scrollIntoViewIfNeeded(options?: { timeoutMs?: number }): Promise<void> {
    await this.page.run(ops.scrollIntoView(this.source), options?.timeoutMs);
  }

  /**
   * Sets the files of an `<input type="file">`. Paths must be absolute; the
   * browser reads them — Keres never opens local files.
   */
  async setInputFiles(files: string | string[], options?: { timeoutMs?: number }): Promise<void> {
    const list = Array.isArray(files) ? files : [files];
    await this.page.run(ops.setInputFiles(this.source, list), options?.timeoutMs);
  }

  async screenshot(options?: {
    format?: "png" | "jpeg";
    quality?: number;
    timeoutMs?: number;
  }): Promise<Buffer> {
    interface ElementScreenshotData {
      base64: string;
    }
    const result = await this.page.runData<ElementScreenshotData>(
      ops.screenshotElement(this.source, options?.format, options?.quality),
      options?.timeoutMs,
    );
    return Buffer.from(result.base64, "base64");
  }

  async textContent(options?: { timeoutMs?: number }): Promise<string | null> {
    return this.page.runData<string | null>(ops.getText(this.source), options?.timeoutMs);
  }

  async getAttribute(name: string, options?: { timeoutMs?: number }): Promise<string | null> {
    return this.page.runData<string | null>(
      ops.getAttribute(this.source, name),
      options?.timeoutMs,
    );
  }

  async getProperty(name: string, options?: { timeoutMs?: number }): Promise<unknown> {
    return this.page.runData(ops.getProperty(this.source, name), options?.timeoutMs);
  }

  async innerHTML(options?: { timeoutMs?: number }): Promise<string | null> {
    return this.page.runData<string | null>(ops.getHtml(this.source), options?.timeoutMs);
  }

  async isVisible(): Promise<boolean> {
    return (await this.page.runData<boolean>(ops.isVisible(this.source))) === true;
  }

  async isEnabled(): Promise<boolean> {
    return (await this.page.runData<boolean>(ops.isEnabled(this.source))) === true;
  }

  async isChecked(): Promise<boolean> {
    return (await this.page.runData<boolean>(ops.isChecked(this.source))) === true;
  }

  async isEditable(): Promise<boolean> {
    return (await this.page.runData<boolean>(ops.isEditable(this.source))) === true;
  }

  /**
   * Waits until the selector satisfies `state`. Auto-waiting is delegated to
   * the Keres Automation API's wait engine — the package builds no second
   * waiting implementation.
   */
  async waitFor(options?: {
    state?: "visible" | "hidden" | "attached" | "detached";
    timeoutMs?: number;
  }): Promise<void> {
    await this.page.waitForSelector(this.spec, options);
  }
}
