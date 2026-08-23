import { Locator } from "./locator.js";
import { Page } from "./page.js";

/**
 * Web-first auto-retrying assertions (Playwright `expect` shape). Polling is
 * client-side over governed read operations — no new wire semantics.
 */

export interface ExpectOptions {
  timeoutMs?: number;
  intervalMs?: number;
}

/** Thrown when an assertion does not pass within its deadline. */
export class KeresExpectationError extends Error {
  readonly expected: string;
  readonly received: string;

  constructor(assertion: string, expected: string, received: string) {
    super(`expect(${assertion}) failed\n\nExpected: ${expected}\nReceived: ${received}`);
    this.name = "KeresExpectationError";
    this.expected = expected;
    this.received = received;
  }
}

async function pollUntil(
  assertion: string,
  expectedDescription: string,
  deadlineMs: number,
  intervalMs: number,
  probe: () => Promise<{ ok: boolean; received: string }>,
): Promise<void> {
  const started = Date.now();
  let last = { ok: false, received: "unknown" };
  while (Date.now() - started < deadlineMs) {
    last = await probe();
    if (last.ok) return;
    await new Promise((resolve) => setTimeout(resolve, intervalMs));
  }
  throw new KeresExpectationError(assertion, expectedDescription, last.received);
}

const DEFAULT_TIMEOUT_MS = 5_000;
const DEFAULT_INTERVAL_MS = 100;

/** Playwright-style entry point for web-first assertions. */
export function expect(locatorOrPage: Locator | Page): LocatorAssertions | PageAssertions {
  if (locatorOrPage instanceof Page) return new PageAssertions(locatorOrPage);
  return new LocatorAssertions(locatorOrPage);
}

export class LocatorAssertions {
  constructor(private readonly locator: Locator) {}

  toBeVisible(options?: ExpectOptions): Promise<void> {
    return pollUntil(
      "locator.toBeVisible",
      "visible",
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => ({
        ok: await this.locator.isVisible(),
        received: String(await this.locator.isVisible()),
      }),
    );
  }

  toBeHidden(options?: ExpectOptions): Promise<void> {
    return pollUntil(
      "locator.toBeHidden",
      "hidden",
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => {
        const visible = await this.locator.isVisible();
        return { ok: !visible, received: visible ? "visible" : "hidden" };
      },
    );
  }

  toBeEnabled(options?: ExpectOptions): Promise<void> {
    return pollUntil(
      "locator.toBeEnabled",
      "enabled",
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => ({
        ok: await this.locator.isEnabled(),
        received: String(await this.locator.isEnabled()),
      }),
    );
  }

  toBeChecked(expected = true, options?: ExpectOptions): Promise<void> {
    return pollUntil(
      "locator.toBeChecked",
      String(expected),
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => ({
        ok: (await this.locator.isChecked()) === expected,
        received: String(await this.locator.isChecked()),
      }),
    );
  }

  toBeEditable(options?: ExpectOptions): Promise<void> {
    return pollUntil(
      "locator.toBeEditable",
      "editable",
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => ({
        ok: await this.locator.isEditable(),
        received: String(await this.locator.isEditable()),
      }),
    );
  }

  toHaveText(text: string, options?: ExpectOptions & { exact?: boolean }): Promise<void> {
    const exact = options?.exact ?? true;
    return pollUntil(
      "locator.toHaveText",
      text,
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => {
        const actual = (await this.locator.textContent()) ?? "";
        const ok = exact ? actual === text : actual.includes(text);
        return { ok, received: actual };
      },
    );
  }

  toContainText(text: string, options?: ExpectOptions): Promise<void> {
    return this.toHaveText(text, { ...options, exact: false });
  }

  toHaveValue(value: string, options?: ExpectOptions): Promise<void> {
    return pollUntil(
      "locator.toHaveValue",
      value,
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => {
        const actual = String((await this.locator.getProperty("value")) ?? "");
        return { ok: actual === value, received: actual };
      },
    );
  }

  toHaveAttribute(name: string, value: string, options?: ExpectOptions): Promise<void> {
    return pollUntil(
      "locator.toHaveAttribute",
      `${name}="${value}"`,
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => {
        const actual = await this.locator.getAttribute(name);
        return { ok: actual === value, received: String(actual) };
      },
    );
  }
}

export class PageAssertions {
  constructor(private readonly page: Page) {}

  toHaveTitle(title: string, options?: ExpectOptions & { exact?: boolean }): Promise<void> {
    const exact = options?.exact ?? true;
    return pollUntil(
      "page.toHaveTitle",
      title,
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => {
        const actual = await this.page.title();
        const ok = exact ? actual === title : actual.includes(title);
        return { ok, received: actual };
      },
    );
  }

  toHaveURL(pattern: string, options?: ExpectOptions & { glob?: boolean }): Promise<void> {
    const glob = options?.glob ?? pattern.includes("*");
    const matcher = (candidate: string): boolean =>
      glob ? globMatch(pattern, candidate) : candidate === pattern;
    return pollUntil(
      "page.toHaveURL",
      pattern,
      options?.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      options?.intervalMs ?? DEFAULT_INTERVAL_MS,
      async () => {
        const actual = this.page.url();
        return { ok: matcher(actual), received: actual };
      },
    );
  }
}

function globMatch(pattern: string, text: string): boolean {
  const escaped = pattern.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*");
  return new RegExp(`^${escaped}$`).test(text);
}
