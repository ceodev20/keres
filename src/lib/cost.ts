/** One plain-language cost line for a run: tokens + billed amount. */

export interface UsageLike {
  inputTokens: number;
  outputTokens: number;
  modelCalls: number;
  unmeasuredCalls?: number | null;
}

export interface CostLike {
  /** Missing (old records predate tracking) — never throws, reports unknown. */
  usage?: UsageLike | null;
  /** Billed micro-dollars; null = model has no known price. */
  costMicroUsd?: number | null;
  /** False when approximate (marketplace route or unmeasured calls). */
  costExact?: boolean | null;
  model?: string | null;
}

/** 842 → "842", 1350 → "1.4k", 2_400_000 → "2.4M". */
export function formatTokens(count: number): string {
  if (count < 1000) return `${count}`;
  if (count < 1_000_000) {
    const k = count / 1000;
    return `${k >= 100 ? Math.round(k) : Math.round(k * 10) / 10}k`;
  }
  const m = count / 1_000_000;
  return `${m >= 100 ? Math.round(m) : Math.round(m * 10) / 10}M`;
}

/** Micro-dollars → "$0.0042" / "$1.25". Four decimals under a cent so tiny
 * runs never round to a misleading "$0.00". */
export function formatMicroUsd(micro: number): string {
  const dollars = micro / 1_000_000;
  return dollars < 0.01 ? `$${dollars.toFixed(4)}` : `$${dollars.toFixed(2)}`;
}

export interface CostLine {
  /** Short line for rows: "No AI calls" | "840 tok · $0.001" | "~1.2k tok". */
  line: string;
  /** Tooltip: full breakdown (in/out, calls, model, exactness). */
  title: string;
  /** True when the run spent nothing billable (free replay or local model). */
  free: boolean;
}

export interface UsageSliceLike {
  provider: string;
  model: string;
  usage: UsageLike;
}

/**
 * One spend line across a multi-slice run (human replays may rotate
 * models): totals tokens, sums known prices, bails to tokens-only when any
 * slice has no price. "840 tok · $0.001" | "free" | "1.2k tok".
 */
export function describeReplaySpend(
  slices: UsageSliceLike[] | null | undefined,
  costMicroUsd?: number | null,
  costExact?: boolean | null,
): string {
  // Old runs predate usage tracking: unknown spend, never a crash, and
  // never "no AI calls" (that would claim a run was free that may not be).
  if (!Array.isArray(slices)) return "cost not recorded";
  let input = 0;
  let output = 0;
  let calls = 0;
  let unmeasured = 0;
  for (const slice of slices) {
    // A slice without its usage block is a contract break, not a free run:
    // report unknown rather than crash or understate the bill.
    const usage = slice?.usage;
    if (!usage) return "cost not recorded";
    input += usage.inputTokens;
    output += usage.outputTokens;
    calls += usage.modelCalls;
    unmeasured += usage.unmeasuredCalls ?? 0;
  }
  if (calls === 0) return "no AI calls";
  const exact = (costExact ?? true) && unmeasured === 0;
  const tokens = `${exact ? "" : "~"}${formatTokens(input + output)} tok`;
  if (costMicroUsd == null) return tokens;
  if (costMicroUsd === 0) return `${tokens} · free`;
  return `${tokens} · ${exact ? "" : "~"}${formatMicroUsd(costMicroUsd)}`;
}

/**
 * One honest cost line. Never invents and never throws: zero calls →
 * "No AI calls"; missing usage (pre-tracking runs) → "cost not recorded";
 * unknown price → tokens only; anything approximate carries `~`.
 */
export function describeRunCost(cost: CostLike): CostLine {
  const usage = cost.usage;
  // Records written before per-run tracking have no usage object at all.
  // Report unknown — "No AI calls" would falsely claim those runs were free.
  if (!usage) {
    return {
      line: "cost not recorded",
      title:
        "This run finished before per-run usage tracking existed — its AI spend is unknown, not zero.",
      free: true,
    };
  }
  const unmeasured = usage.unmeasuredCalls ?? 0;
  const total = usage.inputTokens + usage.outputTokens;
  const exact = (cost.costExact ?? true) && unmeasured === 0;

  if (usage.modelCalls === 0) {
    return { line: "No AI calls", title: "This run made no model calls.", free: true };
  }

  const tokenPart = `${exact ? "" : "~"}${formatTokens(total)} tok`;
  const detail = [
    `${formatTokens(usage.inputTokens)} in / ${formatTokens(usage.outputTokens)} out`,
    `${usage.modelCalls} call${usage.modelCalls === 1 ? "" : "s"}`,
    cost.model ? `model ${cost.model}` : null,
    unmeasured > 0 ? `${unmeasured} call${unmeasured === 1 ? "" : "s"} reported no usage` : null,
    cost.costMicroUsd == null ? "no list price for this model" : null,
  ]
    .filter(Boolean)
    .join(" · ");

  if (cost.costMicroUsd == null) {
    return { line: tokenPart, title: `AI cost: ${detail}.`, free: false };
  }
  if (cost.costMicroUsd === 0) {
    return {
      line: `${tokenPart} · free`,
      title: `AI cost: ${detail} · on-device model, billed $0.`,
      free: true,
    };
  }
  const amount = `${exact ? "" : "~"}${formatMicroUsd(cost.costMicroUsd)}`;
  return {
    line: `${tokenPart} · ${amount}`,
    title: `AI cost: ${detail} · billed ${amount}.`,
    free: false,
  };
}
