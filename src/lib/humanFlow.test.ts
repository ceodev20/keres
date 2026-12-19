import { describe, expect, it } from "vitest";

import {
  collectStepVariables,
  findUnresolvedStepVariables,
  processDrainedEvents,
  suggestVarName,
} from "./humanFlow";
import type { HumanStep } from "../types";
import type { DrainedPageItem } from "./humanFlow";

describe("suggestVarName", () => {
  const variables = ["verification_link", "email"];
  it("names the near-miss saved value", () => {
    expect(suggestVarName("link", variables)).toBe("verification_link");
  });
  it("fixes case-only differences", () => {
    expect(suggestVarName("Email", variables)).toBe("email");
  });
  it("never guesses wildly", () => {
    expect(suggestVarName("spreadsheet", variables)).toBeNull();
    expect(suggestVarName("x", variables)).toBeNull();
    expect(suggestVarName("", variables)).toBeNull();
  });
});

describe("findUnresolvedStepVariables", () => {
  const step = (seq: number, value: string, variable: string | null = null): HumanStep =>
    ({ seq, kind: "ai", value, variable, meta: {} }) as unknown as HumanStep;

  it("names a value used before any step produces it", () => {
    const missing = findUnresolvedStepVariables([
      step(1, "Use {{username}} and {{password}}"),
      step(2, "done", "username"),
    ]);
    expect(missing).toEqual([
      { seq: 1, name: "username" },
      { seq: 1, name: "password" },
    ]);
  });

  it("accepts values produced by earlier Smart or AI steps", () => {
    const missing = findUnresolvedStepVariables([
      step(1, "generate", "username,password"),
      step(2, "Use {{username}} and {{password}}"),
    ]);
    expect(missing).toEqual([]);
  });
});

describe("collectStepVariables", () => {
  it("lists every mapped variable, not just the first", () => {
    const steps = [
      {
        variable: "username",
        meta: {
          columnMap: JSON.stringify({ username: "username", password: "password" }),
        },
      },
    ];
    expect(collectStepVariables(steps)).toEqual(["username", "password"]);
  });

  it("collects json maps, loop row vars, and comma lists", () => {
    const steps: Array<{ variable?: string | null; meta?: Record<string, string> | null }> = [
      { variable: "a, b", meta: { jsonMap: JSON.stringify({ k: "c" }) } },
      {
        variable: null,
        meta: {
          loopMode: "rows",
          columnMap: JSON.stringify({ col: "rowVar1" }),
          rowVar: "row",
        },
      },
    ];
    expect(collectStepVariables(steps)).toEqual(["a", "b", "c", "rowVar1", "row"]);
  });

  it("ignores junk without throwing", () => {
    expect(collectStepVariables([{ variable: null, meta: { columnMap: "nope" } }])).toEqual([]);
  });
});

describe("processDrainedEvents dynamic watch", () => {
  const click = (ts: number, text: string): DrainedPageItem => ({
    pageId: "p1",
    url: "https://example.test/feed",
    title: "Feed",
    visible: true,
    ev: {
      kind: "click",
      selector: `a.item[data-title="${text}"]`,
      tag: "a",
      role: "link",
      text,
      pageUrl: "https://example.test/feed",
      ts,
    },
  });

  it("binds the first click after Watch to the watched item", () => {
    const result = processDrainedEvents(
      [click(1, "One")],
      "p1",
      {},
      {
        containerSelector: "ul.feed",
        keyAttribute: "href",
      },
    );
    expect(result.usedDynamic).toBe(true);
    expect(result.built[0]?.dynamic).toMatchObject({
      containerSelector: "ul.feed",
      keyAttribute: "href",
      value: "{{event_key}}",
      matchMode: "attribute",
    });
  });

  it("binds only one click and only when a watch binding exists", () => {
    const none = processDrainedEvents([click(1, "One")], "p1", {});
    expect(none.usedDynamic).toBe(false);
    expect(none.built[0]?.dynamic).toBeUndefined();

    const two = processDrainedEvents(
      [click(1, "One"), click(2, "Two")],
      "p1",
      {},
      {
        containerSelector: "ul.feed",
        keyAttribute: "href",
      },
    );
    expect(two.usedDynamic).toBe(true);
    expect(two.built[0]?.dynamic).toBeTruthy();
    expect(two.built[1]?.dynamic).toBeUndefined();
  });

  it("matches by text when the container has no stable attribute", () => {
    const result = processDrainedEvents(
      [click(1, "One")],
      "p1",
      {},
      {
        containerSelector: "ul.feed",
        keyAttribute: "text",
        matchMode: "text",
      },
    );
    expect(result.built[0]?.dynamic?.matchMode).toBe("text");
  });
});
