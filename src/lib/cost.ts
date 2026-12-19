/** One plain-language usage line for a run: tokens only (provider dollars stay in details). */

export interface UsageLike {
  inputTokens: number;
  outputTokens: number;
  modelCalls: number;
  unmeasuredCalls?: number | null;
}

export interface CostLike {
  /** Missing (old records predate tracking) - never throws, reports unknown. */
  usage?: UsageLike | null;
  /** Legacy provider micro-dollar estimate; details only, never a primary row value. */
  costMicroUsd?: number | null;
  /** False when approximate (marketplace route or unmeasured calls). */
  costExact?: boolean | null;
  model?: string | null;
}

/** 842 -> "842", 1350 -> "1.4k", 2_400_000 -> "2.4M". */
export function formatTokens(count: number): string {
  if (count < 1000) return `${count}`;
  if (count < 1_000_000) {
    const k = count / 1000;
    return `${k >= 100 ? Math.round(k) : Math.round(k * 10) / 10}k`;
  }
  const m = count / 1_000_000;
  return `${m >= 100 ? Math.round(m) : Math.round(m * 10) / 10}M`;
}

/** Micro-dollars -> "$0.0042" / "$1.25". Used only for optional provider estimates. */
export function formatMicroUsd(micro: number): string {
  const dollars = micro / 1_000_000;
  return dollars < 0.01 ? `$${dollars.toFixed(4)}` : `$${dollars.toFixed(2)}`;
}

export interface CostLine {
  /** Short line for rows: "No AI calls" | "840 tok" | "~1.2k tok". */
  line: string;
  /** Tooltip/details: usage breakdown and optional BYO provider estimate. */
  title: string;
  /** True when the run made no billable model calls (free replay or local model). */
  free: boolean;
}

export interface UsageSliceLike {
  provider: string;
  model: string;
  usage: UsageLike;
}

/**
 * One usage line across a multi-slice run: totals tokens. Never shows a
 * provider dollar amount in the primary row - local BYO estimates belong in
 * Details, clearly labeled as a provider estimate.
 */
export function describeReplaySpend(
  slices: UsageSliceLike[] | null | undefined,
  _costMicroUsd?: number | null,
  _costExact?: boolean | null,
): string {
  void _costMicroUsd;
  void _costExact;
  // Old runs predate usage tracking: unknown usage, never a crash, and
  // never "no AI calls" (that would claim a run was free that may not be).
  if (!Array.isArray(slices)) return "usage not recorded";
  let input = 0;
  let output = 0;
  let calls = 0;
  let unmeasured = 0;
  for (const slice of slices) {
    // A slice without its usage block is a contract break, not a free run:
    // report unknown rather than crash or understate usage.
    const usage = slice?.usage;
    if (!usage) return "usage not recorded";
    input += usage.inputTokens;
    output += usage.outputTokens;
    calls += usage.modelCalls;
    unmeasured += usage.unmeasuredCalls ?? 0;
  }
  if (calls === 0) return "no AI calls";
  const exact = unmeasured === 0;
  return `${exact ? "" : "~"}${formatTokens(input + output)} tok`;
}

/**
 * One honest usage line. Never invents and never throws: zero calls ->
 * "No AI calls"; missing usage (pre-tracking runs) -> "usage not recorded";
 * primary line is always tokens only; provider dollar estimates stay in the
 * details title labeled as the user's provider estimate.
 */
export function describeRunCost(cost: CostLike): CostLine {
  const usage = cost.usage;
  // Records written before per-run tracking have no usage object at all.
  // Report unknown - "No AI calls" would falsely claim those runs were free.
  if (!usage) {
    return {
      line: "usage not recorded",
      title:
        "This run finished before per-run usage tracking existed - its token usage is unknown, not zero.",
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
  ]
    .filter(Boolean)
    .join(" - ");

  if (cost.costMicroUsd === 0) {
    return {
      line: `${tokenPart} - free`,
      title: `AI usage: ${detail}. On-device model.`,
      free: true,
    };
  }
  const estimate =
    cost.costMicroUsd == null
      ? null
      : `${exact ? "" : "~"}${formatMicroUsd(cost.costMicroUsd)}`;
  return {
    line: tokenPart,
    title: `AI usage: ${detail}.${estimate ? ` Your provider estimate: ${estimate}.` : ""}`,
    free: false,
  };
}
