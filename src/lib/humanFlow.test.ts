import { describe, expect, it } from "vitest";

import { collectStepVariables, suggestVarName } from "./humanFlow";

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
