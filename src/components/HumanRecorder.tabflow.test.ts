import { describe, expect, it } from "vitest";

import {
  assistSummary,
  evaluateFailure,
  formatLocator,
  isPrivilegedPage,
  moveStepInList,
  parseEvaluateData,
  processDrainedEvents,
  repeatWrapCheck,
  resilienceBadge,
  semanticLocator,
  splitCsvLine,
  splitVarToken,
  type DrainedPageItem,
} from "../lib/humanFlow";

function item(
  partial: Partial<DrainedPageItem> & { pageId: string; ev?: Record<string, unknown> },
): DrainedPageItem {
  return {
    url: "",
    title: "",
    visible: false,
    ev: {},
    ...partial,
  } as DrainedPageItem;
}

function ev(kind: string, overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return { kind, ts: Date.now(), ...overrides };
}

function stepsOf(
  items: DrainedPageItem[],
  activePageId: string | null = "tab1",
  tabNames: Record<string, string> = {},
) {
  const result = processDrainedEvents(items, activePageId, tabNames);
  return {
    kinds: result.built.map((s) => s.kind),
    values: result.built.map((s) => s.value),
    result,
  };
}

describe("processDrainedEvents — tab following", () => {
  it("captures steps on the active page without a switch step", () => {
    const { kinds } = stepsOf(
      [
        item({
          pageId: "tab1",
          visible: true,
          ev: ev("click", { selector: "a.login", href: "https://x/login" }),
        }),
      ],
      "tab1",
    );
    expect(kinds).toEqual(["click"]);
  });

  it("does not yet switch to visible page without events (waits for interaction)", () => {
    const { kinds, result } = stepsOf([], "tab1");
    expect(kinds).toEqual([]);
    expect(result.followedPageId).toBeNull();
  });

  it("follows visible page when it has events (manual switch with interaction)", () => {
    const { kinds, result } = stepsOf(
      [
        item({
          pageId: "tab2",
          url: "https://b/page",
          title: "B",
          visible: true,
          ev: ev("click", { selector: "a" }),
        }),
      ],
      "tab1",
    );
    expect(kinds).toEqual(["tabSwitch", "click"]);
    expect(result.followedPageId).toBe("tab2");
  });

  it("second new tab: visible page differs from followed — switch + its steps", () => {
    const { kinds, result } = stepsOf(
      [
        item({
          pageId: "tab3",
          url: "https://c/page",
          title: "C",
          visible: true,
          ev: ev("fill", { selector: "input.q", value: "hello" }),
        }),
        item({
          pageId: "tab2",
          url: "https://b/page",
          title: "B",
          visible: false,
          ev: ev("scroll", { value: "120" }),
        }),
      ],
      "tab2",
      { tab2: "tab2", tab3: "tab3" },
    );
    expect(kinds).toEqual(["tabSwitch", "fill"]);
    expect(result.built[0].kind).toBe("tabSwitch");
    expect(result.built[0].meta["target"]).toBe("tab3");
    expect(result.built[0].meta["targetUrl"]).toBe("https://c/page");
    expect(result.followedPageId).toBe("tab3");
  });

  it("ignores background-tab events while a visible tab is known", () => {
    const { kinds, result } = stepsOf(
      [
        item({ pageId: "tab1", visible: true, ev: ev("click", { selector: "button.go" }) }),
        item({ pageId: "tab2", visible: false, ev: ev("fill", { selector: "input", value: "x" }) }),
      ],
      "tab1",
    );
    expect(kinds).toEqual(["click"]);
    expect(result.followedPageId).toBeNull();
  });

  it("falls back to event-order following when no page reports visible", () => {
    const { kinds, result } = stepsOf(
      [item({ pageId: "tab2", visible: false, ev: ev("click", { selector: "a.next" }) })],
      "tab1",
    );
    expect(kinds).toEqual(["tabSwitch", "click"]);
    expect(result.followedPageId).toBe("tab2");
  });

  it("does not double-insert a switch when active page is already followed", () => {
    const { kinds } = stepsOf(
      [item({ pageId: "tab2", visible: true, ev: ev("click", { selector: "a.next" }) })],
      "tab2",
    );
    expect(kinds).toEqual(["click"]);
  });

  it("records the click and drops the navigation it caused (no conflict prompt)", () => {
    const ts = Date.now();
    const { kinds, result } = stepsOf(
      [
        item({
          pageId: "tab1",
          visible: true,
          ev: ev("click", { selector: "a.link", href: "https://x/nav", ts }),
        }),
        item({
          pageId: "tab1",
          visible: true,
          ev: ev("navigate", { url: "https://x/nav", ts: ts + 10 }),
        }),
      ],
      "tab1",
    );
    expect(kinds).toEqual(["click"]);
    expect(result.followedPageId).toBeNull();
  });

  it("drops every captured navigate — clicks drive navigation, even slow ones", () => {
    // A navigate landing seconds after its click (slow SPA transition, or a
    // drain boundary between click and pushState) must not become a second
    // step: replaying the click reproduces the navigation, while a frozen
    // navigate URL goes stale on dynamic links.
    const ts = Date.now();
    const slow = stepsOf(
      [
        item({
          pageId: "tab1",
          visible: true,
          ev: ev("click", { selector: "a.link", href: "https://x/nav", ts }),
        }),
        item({
          pageId: "tab1",
          visible: true,
          ev: ev("navigate", { url: "https://x/nav", ts: ts + 9000 }),
        }),
      ],
      "tab1",
    );
    expect(slow.kinds).toEqual(["click"]);
    // And a lone navigate with no click at all is dropped too — capture
    // never emits them anymore; manual Navigate steps bypass this path.
    const lone = stepsOf(
      [item({ pageId: "tab1", visible: true, ev: ev("navigate", { url: "https://x/other", ts }) })],
      "tab1",
    );
    expect(lone.kinds).toEqual([]);
    expect(lone.result.followedPageId).toBeNull();
  });
});

describe("resilienceBadge — quiet by default", () => {
  it("shows nothing for default steps", () => {
    expect(resilienceBadge({ resilience: null })).toBeNull();
    expect(resilienceBadge({ resilience: undefined })).toBeNull();
    expect(resilienceBadge({ resilience: {} })).toBeNull();
  });

  it("names the non-default option", () => {
    expect(resilienceBadge({ resilience: { skipIfMissing: true } })).toBe("optional");
    expect(resilienceBadge({ resilience: { onStuck: "stop" } })).toBe("strict");
    expect(resilienceBadge({ resilience: { onStuck: "noAi" } })).toBe("no AI");
    expect(resilienceBadge({ resilience: { settleBeforeMs: 2000 } })).toBe("settles");
  });

  it("prefers the skip badge when several options are set", () => {
    expect(resilienceBadge({ resilience: { skipIfMissing: true, onStuck: "stop" } })).toBe(
      "optional",
    );
  });
});

describe("assistSummary — replay help in one line", () => {
  it("is empty when nothing intervened", () => {
    expect(assistSummary({})).toBe("");
    expect(assistSummary({ aiFixes: [] })).toBe("");
    expect(assistSummary({ aiFixes: null })).toBe("");
  });

  it("reports repairs and skips plainly", () => {
    expect(assistSummary({ aiFixes: [{ kind: "repaired" }] })).toBe(" (AI fixed 1 step)");
    expect(
      assistSummary({ aiFixes: [{ kind: "repaired" }, { kind: "repaired" }, { kind: "skipped" }] }),
    ).toBe(" (AI fixed 2 steps; skipped 1 optional step)");
  });

  it("reports restarts plainly", () => {
    expect(assistSummary({ aiFixes: [], restarts: 1 })).toBe(" (restarted 1×)");
    expect(assistSummary({ aiFixes: [{ kind: "skipped" }], restarts: 2 })).toBe(
      " (skipped 1 optional step; restarted 2×)",
    );
  });
});

describe("semanticLocator — semantic over strict CSS", () => {
  it("prefers role + accessible name", () => {
    expect(
      semanticLocator({ tag: "button", role: "button", name: "Buy now", text: "Buy now" }),
    ).toEqual({
      type: "role",
      role: "button",
      name: "Buy now",
    });
  });

  it("uses short link/button text when no accessible name", () => {
    expect(semanticLocator({ tag: "a", text: "Sign in" })).toEqual({
      type: "text",
      text: "Sign in",
      exact: false,
    });
  });

  it("keeps CSS for everything else (never worse than before)", () => {
    expect(semanticLocator({ tag: "div", text: "x".repeat(200) })).toBeNull();
    expect(semanticLocator({ tag: "input" })).toBeNull();
    expect(semanticLocator({})).toBeNull();
    // one-letter names are noise, not identity
    expect(semanticLocator({ tag: "button", role: "button", name: "x" })).toBeNull();
  });

  it("qualifies implicit roles with placeholder names (plain inputs)", () => {
    // What the capture script now reports for <input placeholder="Search products">.
    expect(semanticLocator({ tag: "input", role: "textbox", name: "Search products" })).toEqual({
      type: "role",
      role: "textbox",
      name: "Search products",
    });
  });

  it("prefers test ids over everything (most stable)", () => {
    expect(
      semanticLocator({
        tag: "input",
        role: "textbox",
        name: "Search products",
        testId: "search-box",
      }),
    ).toEqual({ type: "testId", id: "search-box" });
  });

  it("uses exact placeholder for fields without a usable name", () => {
    expect(semanticLocator({ tag: "input", placeholder: "Search products" })).toEqual({
      type: "placeholder",
      text: "Search products",
    });
  });

  it("carries capture testId/placeholder fields through the drain", () => {
    const { built } = processDrainedEvents(
      [
        item({
          pageId: "p1",
          ev: {
            kind: "fill",
            selector: "html > body > input",
            tag: "input",
            role: "textbox",
            name: "Search products",
            testId: "search-box",
            placeholder: "Search products",
            value: "hello",
            pageUrl: "https://x",
            ts: 1,
          },
        }),
      ],
      "p1",
      {},
    );
    expect(built).toHaveLength(1);
    expect(built[0].locator).toEqual({ type: "testId", id: "search-box" });
    expect(built[0].selector).toBe("html > body > input");
  });
});

describe("formatLocator — semantic first in the editor", () => {
  it("reads role, text, test id, and placeholder locators", () => {
    expect(formatLocator({ locator: { type: "role", role: "button", name: "Go" } })).toBe(
      'button "Go"',
    );
    expect(formatLocator({ locator: { type: "text", text: "Learn more", exact: false } })).toBe(
      '"Learn more"',
    );
    expect(formatLocator({ locator: { type: "testId", id: "search-box" } })).toBe(
      "test id search-box",
    );
    expect(formatLocator({ locator: { type: "placeholder", text: "Search" } })).toBe(
      'field "Search"',
    );
  });

  it("falls back to the recorded CSS selector", () => {
    expect(formatLocator({ selector: "input.q" })).toBe("input.q");
    expect(formatLocator({})).toBe("element");
  });
});

describe("parseEvaluateData — engine result shapes", () => {
  it("peels nested JSON strings (BiDi envelope)", () => {
    expect(parseEvaluateData(JSON.stringify(JSON.stringify({ events: [] })))).toEqual({
      events: [],
    });
  });

  it("passes parsed values through (CDP shape)", () => {
    expect(parseEvaluateData({ events: [1] })).toEqual({ events: [1] });
  });

  it("returns junk strings as-is", () => {
    expect(parseEvaluateData("not json")).toBe("not json");
    expect(parseEvaluateData(null)).toBeNull();
  });
});

describe("evaluateFailure — never silently deaf", () => {
  it("is null on success", () => {
    expect(evaluateFailure({ status: "COMPLETED", error: null }, null)).toBeNull();
  });

  it("prefers the thrown error, then the Failed payload", () => {
    expect(evaluateFailure(null, new Error("boom"))).toBe("boom");
    expect(evaluateFailure({ status: "FAILED", error: { message: "no such page" } }, null)).toBe(
      "no such page",
    );
    expect(evaluateFailure({ status: "TIMEOUT", error: null }, null)).toBe("TIMEOUT");
  });
});

describe("isPrivilegedPage — script-less pages", () => {
  it("filters about/blank/browser pages", () => {
    expect(isPrivilegedPage("about:blank")).toBe(true);
    expect(isPrivilegedPage("about:newtab")).toBe(true);
    expect(isPrivilegedPage(null)).toBe(true);
    expect(isPrivilegedPage("https://example.com")).toBe(false);
  });
});

describe("moveStepInList — drag reorder", () => {
  const steps = [{ seq: 1 }, { seq: 2 }, { seq: 3 }];
  it("moves to the target index", () => {
    expect(moveStepInList(steps, 1, 2).map((s) => s.seq)).toEqual([2, 3, 1]);
    expect(moveStepInList(steps, 3, 0).map((s) => s.seq)).toEqual([3, 1, 2]);
  });

  it("clamps and ignores unknown seqs", () => {
    expect(moveStepInList(steps, 2, 99).map((s) => s.seq)).toEqual([1, 3, 2]);
    expect(moveStepInList(steps, 9, 0)).toEqual(steps);
  });
});

describe("repeatWrapCheck — select-to-repeat", () => {
  it("accepts plain and balanced spans", () => {
    expect(repeatWrapCheck(["click", "fill"])).toEqual({ ok: true });
    expect(repeatWrapCheck(["click", "loop", "fill", "loopEnd", "click"])).toEqual({ ok: true });
    expect(repeatWrapCheck(["click"])).toEqual({ ok: true });
  });

  it("refuses spans that cut a block in half", () => {
    expect(repeatWrapCheck(["click", "loopEnd"]).ok).toBe(false);
    expect(repeatWrapCheck(["loop", "click"]).ok).toBe(false);
    expect(repeatWrapCheck(["loopEnd"]).ok).toBe(false);
  });
});

describe("splitCsvLine — quote-aware headers", () => {
  it("splits plain lines", () => {
    expect(splitCsvLine("name,email,price")).toEqual(["name", "email", "price"]);
  });

  it("keeps quoted commas inside one field", () => {
    expect(splitCsvLine('a,"b,c",d')).toEqual(["a", "b,c", "d"]);
  });

  it("unescapes doubled quotes and trims", () => {
    expect(splitCsvLine(' "x""y" , z ')).toEqual(['x"y', "z"]);
  });
});

describe("splitVarToken — picker over syntax", () => {
  it("restores single tokens as choices", () => {
    expect(splitVarToken("{{Email}}")).toEqual({ selectedVar: "Email", value: "" });
    expect(splitVarToken("{{ Email }}")).toEqual({ selectedVar: "Email", value: "" });
  });

  it("keeps mixed content as free text", () => {
    expect(splitVarToken("hello {{Name}}")).toEqual({ selectedVar: "", value: "hello {{Name}}" });
    expect(splitVarToken("plain")).toEqual({ selectedVar: "", value: "plain" });
  });
});
