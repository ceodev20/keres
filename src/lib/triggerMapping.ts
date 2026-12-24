import type { HumanStep, TriggerSampleField } from "../types";

function normalize(value: string): string {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

/** Picks the event field most likely to fill a recorded step. Pure, so the
 * editor can use it for both the one-click action and unit tests. */
export function suggestTriggerField(
  step: Pick<HumanStep, "label" | "selector" | "name" | "text" | "value" | "kind">,
  fields: TriggerSampleField[],
): TriggerSampleField | null {
  if (fields.length === 0) return null;
  const haystack = normalize(
    [step.label, step.selector, step.name, step.text, step.value].filter(Boolean).join(" "),
  );
  if (!haystack) return fields[0];
  let best: TriggerSampleField | null = null;
  let bestScore = 0;
  for (const field of fields) {
    const fieldWords = normalize(`${field.label} ${field.path}`).split(" ").filter(Boolean);
    let score = 0;
    for (const word of fieldWords) {
      if (word.length > 2 && haystack.includes(word)) score += word.length;
    }
    const compactPath = normalize(field.path);
    if (compactPath && haystack.includes(compactPath)) score += compactPath.length * 2;
    if (score > bestScore) {
      bestScore = score;
      best = field;
    }
  }
  return bestScore > 0 ? best : null;
}

export function tokenFor(field: TriggerSampleField): string {
  return `{{${field.token}}}`;
}

/** Appends or replaces a step's dynamic input. Keeps existing static text
 * when it is a meaningful prefix; otherwise the token becomes the value. */
export function insertTriggerToken(current: string, token: string): string {
  const trimmed = current.trim();
  if (!trimmed) return token;
  if (trimmed.includes("{{")) return `${trimmed} ${token}`;
  return token;
}
