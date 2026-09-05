import { describe, expect, it } from "vitest";

import { processDrainedEvents, type DrainedPageItem } from "../lib/humanFlow";

function item(partial: Partial<DrainedPageItem> & { pageId: string; ev?: Record<string, unknown> }): DrainedPageItem {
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

function stepsOf(items: DrainedPageItem[], activePageId: string | null = "tab1", tabNames: Record<string, string> = {}) {
  const result = processDrainedEvents(items, activePageId, tabNames);
  return { kinds: result.built.map((s) => s.kind), values: result.built.map((s) => s.value), result };
}

describe("processDrainedEvents — tab following", () => {
  it("captures steps on the active page without a switch step", () => {
    const { kinds } = stepsOf([
      item({ pageId: "tab1", visible: true, ev: ev("click", { selector: "a.login", href: "https://x/login" }) }),
    ], "tab1");
    expect(kinds).toEqual(["click"]);
  });

  it("does not yet switch to visible page without events (waits for interaction)", () => {
    const { kinds, result } = stepsOf([], "tab1");
    expect(kinds).toEqual([]);
    expect(result.followedPageId).toBeNull();
  });

  it("follows visible page when it has events (manual switch with interaction)", () => {
    const { kinds, result } = stepsOf([
      item({ pageId: "tab2", url: "https://b/page", title: "B", visible: true, ev: ev("click", { selector: "a" }) }),
    ], "tab1");
    expect(kinds).toEqual(["tabSwitch", "click"]);
    expect(result.followedPageId).toBe("tab2");
  });

  it("second new tab: visible page differs from followed — switch + its steps", () => {
    const { kinds, result } = stepsOf([
      item({ pageId: "tab3", url: "https://c/page", title: "C", visible: true, ev: ev("fill", { selector: "input.q", value: "hello" }) }),
      item({ pageId: "tab2", url: "https://b/page", title: "B", visible: false, ev: ev("scroll", { value: "120" }) }),
    ], "tab2", { tab2: "tab2", tab3: "tab3" });
    expect(kinds).toEqual(["tabSwitch", "fill"]);
    expect(result.built[0].kind).toBe("tabSwitch");
    expect(result.built[0].meta["target"]).toBe("tab3");
    expect(result.built[0].meta["targetUrl"]).toBe("https://c/page");
    expect(result.followedPageId).toBe("tab3");
  });

  it("ignores background-tab events while a visible tab is known", () => {
    const { kinds, result } = stepsOf([
      item({ pageId: "tab1", visible: true, ev: ev("click", { selector: "button.go" }) }),
      item({ pageId: "tab2", visible: false, ev: ev("fill", { selector: "input", value: "x" }) }),
    ], "tab1");
    expect(kinds).toEqual(["click"]);
    expect(result.followedPageId).toBeNull();
  });

  it("falls back to event-order following when no page reports visible", () => {
    const { kinds, result } = stepsOf([
      item({ pageId: "tab2", visible: false, ev: ev("click", { selector: "a.next" }) }),
    ], "tab1");
    expect(kinds).toEqual(["tabSwitch", "click"]);
    expect(result.followedPageId).toBe("tab2");
  });

  it("does not double-insert a switch when active page is already followed", () => {
    const { kinds } = stepsOf([
      item({ pageId: "tab2", visible: true, ev: ev("click", { selector: "a.next" }) }),
    ], "tab2");
    expect(kinds).toEqual(["click"]);
  });

  it("records the click and drops the navigation it caused (no conflict prompt)", () => {
    const ts = Date.now();
    const { kinds, result } = stepsOf([
      item({ pageId: "tab1", visible: true, ev: ev("click", { selector: "a.link", href: "https://x/nav", ts }) }),
      item({ pageId: "tab1", visible: true, ev: ev("navigate", { url: "https://x/nav", ts: ts + 10 }) }),
    ], "tab1");
    expect(kinds).toEqual(["click"]);
    expect(result.followedPageId).toBeNull();
  });

  it("keeps a navigate that is not the direct result of a click", () => {
    const ts = Date.now();
    const { kinds, result } = stepsOf([
      item({ pageId: "tab1", visible: true, ev: ev("navigate", { url: "https://x/other", ts }) }),
    ], "tab1");
    expect(kinds).toEqual(["navigate"]);
    expect(result.followedPageId).toBeNull();
  });
});
