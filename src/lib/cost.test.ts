import { describe, expect, it } from "vitest";

import { describeReplaySpend, describeRunCost, formatMicroUsd, formatTokens } from "./cost";

describe("formatTokens", () => {
  it("keeps small counts exact and compacts large ones", () => {
    expect(formatTokens(0)).toBe("0");
    expect(formatTokens(842)).toBe("842");
    expect(formatTokens(1350)).toBe("1.4k");
    expect(formatTokens(12_000)).toBe("12k");
    expect(formatTokens(2_400_000)).toBe("2.4M");
  });
});

describe("formatMicroUsd", () => {
  it("never rounds tiny runs to a misleading $0.00", () => {
    expect(formatMicroUsd(135)).toBe("$0.0001");
    expect(formatMicroUsd(4200)).toBe("$0.0042");
    expect(formatMicroUsd(1_250_000)).toBe("$1.25");
  });
});

describe("describeRunCost", () => {
  it("calls a free replay free", () => {
    const line = describeRunCost({
      usage: { inputTokens: 0, outputTokens: 0, modelCalls: 0 },
    });
    expect(line.line).toBe("No AI calls");
    expect(line.free).toBe(true);
  });

  it("shows exact tokens + price when fully measured", () => {
    const line = describeRunCost({
      usage: { inputTokens: 10_000, outputTokens: 2_000, modelCalls: 3 },
      costMicroUsd: 60_000,
      costExact: true,
      model: "claude-sonnet-4-5",
    });
    expect(line.line).toBe("12k tok · $0.06");
    expect(line.free).toBe(false);
    expect(line.title).toContain("claude-sonnet-4-5");
  });

  it("marks approximate runs with ~", () => {
    const line = describeRunCost({
      usage: { inputTokens: 1000, outputTokens: 500, modelCalls: 2, unmeasuredCalls: 1 },
      costMicroUsd: 5_000,
      costExact: true,
    });
    expect(line.line.startsWith("~")).toBe(true);
    expect(line.title).toContain("reported no usage");
  });

  it("shows tokens only when the model has no price", () => {
    const line = describeRunCost({
      usage: { inputTokens: 800, outputTokens: 200, modelCalls: 1 },
      costMicroUsd: null,
    });
    expect(line.line).toBe("1k tok");
    expect(line.title).toContain("no list price");
  });

  it("marks on-device runs free with their tokens", () => {
    const line = describeRunCost({
      usage: { inputTokens: 50_000, outputTokens: 5_000, modelCalls: 4 },
      costMicroUsd: 0,
      costExact: true,
    });
    expect(line.line).toBe("55k tok · free");
    expect(line.free).toBe(true);
  });

  it("never throws on pre-tracking records — reports unknown, not free", () => {
    for (const usage of [undefined, null]) {
      const line = describeRunCost({ usage, costMicroUsd: null });
      expect(line.line).toBe("cost not recorded");
      expect(line.title).toContain("before per-run usage tracking");
    }
  });
});

describe("describeReplaySpend", () => {
  it("never throws on missing slices — reports unknown, not free", () => {
    expect(describeReplaySpend(null, null, true)).toBe("cost not recorded");
    expect(describeReplaySpend(undefined, null, true)).toBe("cost not recorded");
    expect(describeReplaySpend([], null, true)).toBe("no AI calls");
  });

  it("reports unknown on a malformed slice instead of crashing the row", () => {
    // The old flat wire shape: tokens beside provider, no nested usage.
    const flat = [{ provider: "anthropic", model: "m", inputTokens: 5 }] as unknown as Parameters<
      typeof describeReplaySpend
    >[0];
    expect(describeReplaySpend(flat, null, true)).toBe("cost not recorded");
  });
});
