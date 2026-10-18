import { describeRunCost, type CostLike } from "../lib/cost";

/** One muted cost fragment for run-history lines: " · 840 tok · $0.001". */
export function RunCost(cost: CostLike) {
  const { line, title } = describeRunCost(cost);
  return (
    <span title={title}>
      {" · "}
      {line}
    </span>
  );
}
