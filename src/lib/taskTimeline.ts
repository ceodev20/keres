import type { HumanStepKind } from "../types";

export type TimelineStep = {
  seq: number;
  kind: HumanStepKind;
  label?: string | null;
  variable?: string | null;
};

export type TimelineItem =
  | { type: "actions"; key: string; steps: TimelineStep[] }
  | { type: "step"; key: string; step: TimelineStep };

/** Browser actions that read naturally as one captured block. */
export const TIMELINE_ACTION_KINDS: HumanStepKind[] = [
  "navigate",
  "click",
  "doubleClick",
  "fill",
  "type",
  "select",
  "press",
  "scroll",
  "hover",
  "tabOpen",
  "tabSwitch",
  "tabClose",
  "wait",
  "upload",
  "screenshot",
  "clipboardCopy",
  "clipboardPaste",
];

const ACTION_SET = new Set<HumanStepKind>(TIMELINE_ACTION_KINDS);

export function isTimelineAction(kind: HumanStepKind): boolean {
  return ACTION_SET.has(kind);
}

/**
 * Groups consecutive browser actions into one block so the default timeline
 * reads as intent, not a macro log. Smart/AI/condition/data steps break the
 * group and stay standalone.
 */
export function groupTimelineSteps(steps: TimelineStep[]): TimelineItem[] {
  const items: TimelineItem[] = [];
  let actions: TimelineStep[] = [];
  const flush = () => {
    if (actions.length === 0) return;
    items.push({
      type: "actions",
      key: `actions-${actions[0]?.seq ?? "x"}`,
      steps: actions,
    });
    actions = [];
  };
  for (const step of steps) {
    if (isTimelineAction(step.kind)) {
      actions.push(step);
      continue;
    }
    flush();
    items.push({ type: "step", key: `step-${step.seq}`, step });
  }
  flush();
  return items;
}

export function actionGroupSummary(
  steps: TimelineStep[],
  labelFor: (kind: HumanStepKind) => string,
): string {
  const first = steps[0];
  if (!first) return "Browser actions";
  const firstLabel = first.label?.trim() || labelFor(first.kind);
  if (steps.length === 1) return firstLabel;
  return `${firstLabel} and ${steps.length - 1} more action${steps.length === 2 ? "" : "s"}`;
}
