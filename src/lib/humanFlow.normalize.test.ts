import { describe, expect, it } from "vitest";

import { normalizeHttpUrl, normalizeStepsForIpc } from "./humanFlow";
import type { HumanStep } from "../types";

function step(seq: number, kind: HumanStep["kind"] = "click"): HumanStep {
  return { seq, kind, meta: {} };
}

describe("normalizeStepsForIpc", () => {
  it("renumbers timestamp-like editor ids to contiguous u32-safe steps", () => {
    const raw = [step(1_795_703_523_475), step(1_795_703_524_001, "fill")];
    const normalized = normalizeStepsForIpc(raw);
    expect(normalized.map((item) => item.seq)).toEqual([1, 2]);
    expect(normalized.map((item) => item.kind)).toEqual(["click", "fill"]);
    expect(raw.map((item) => item.seq)).toEqual([1_795_703_523_475, 1_795_703_524_001]);
  });

  it("normalizes nested If/then-do actions too", () => {
    const branch = JSON.stringify([step(1_795_703_523_475, "fill"), step(1_795_703_524_001)]);
    const raw: HumanStep[] = [
      step(1_795_703_523_999, "if"),
      {
        ...step(1_795_703_524_777, "wait"),
        condition: {
          source: "constant",
          operator: "equals",
          expected: "yes",
          timeoutMs: 0,
          thenDo: branch,
        },
      },
    ];
    const normalized = normalizeStepsForIpc(raw);
    expect(normalized.map((item) => item.seq)).toEqual([1, 2]);
    const nested = JSON.parse(normalized[1].condition?.thenDo ?? "[]") as HumanStep[];
    expect(nested.map((item) => item.seq)).toEqual([1, 2]);
  });

  it("leaves unreadable nested JSON alone", () => {
    const raw: HumanStep[] = [
      {
        ...step(999, "if"),
        condition: {
          source: "constant",
          operator: "equals",
          expected: "yes",
          timeoutMs: 0,
          thenDo: "not json",
        },
      },
    ];
    expect(normalizeStepsForIpc(raw)[0].condition?.thenDo).toBe("not json");
  });
});

describe("normalizeHttpUrl", () => {
  it("adds https and accepts path URLs", () => {
    expect(normalizeHttpUrl("example.com/login")).toBe("https://example.com/login");
    expect(normalizeHttpUrl(" https://example.com ")).toBe("https://example.com/");
  });

  it("rejects privileged, empty, and malformed URLs", () => {
    expect(normalizeHttpUrl("")).toBeNull();
    expect(normalizeHttpUrl("chrome://newtab")).toBeNull();
    expect(normalizeHttpUrl("javascript:alert(1)")).toBeNull();
    expect(normalizeHttpUrl("not a url")).toBeNull();
  });
});
