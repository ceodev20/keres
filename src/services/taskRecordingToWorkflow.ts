import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";
import { useHumanRecorderOverlay } from "../stores/humanRecorderOverlayStore";
import { newStep, type DraftStep } from "../lib/humanFlow";
import type { HumanStepKind, RecordingStep, TaskRecording } from "../types";

export interface TaskRecordingConversion {
  steps: DraftStep[];
  skipped: number;
}

function argsOf(step: RecordingStep): Record<string, unknown> {
  const value = step.arguments;
  return value && typeof value === "object" ? (value as Record<string, unknown>) : {};
}

function selectorOf(step: RecordingStep): string | null {
  const args = argsOf(step);
  if (typeof args.selector === "string" && args.selector.trim()) return args.selector;
  const ref = typeof args.ref === "string" ? args.ref : "";
  const found = step.refSelectors.find((entry) => entry.refId === ref) ?? step.refSelectors[0];
  return found?.selector?.trim() ? found.selector : null;
}

function textOf(value: unknown): string | null {
  return typeof value === "string" && value.trim().length > 0 ? value : null;
}

function numberText(value: unknown, fallback: number): string {
  return String(typeof value === "number" && Number.isFinite(value) ? value : fallback);
}

/**
 * Convert a completed agent recording into editable workflow steps (ADR-073).
 *
 * This is deliberately a **draft**: deterministic browser calls become native
 * steps; planning-only calls (snapshot/find/list_tabs) are skipped; anything
 * with no faithful human-step equivalent is skipped and counted so the UI can
 * say so. The user reviews the timeline before saving.
 */
export function convertTaskRecording(recording: TaskRecording): TaskRecordingConversion {
  const base = Date.now();
  const steps: DraftStep[] = [];
  let skipped = 0;

  const push = (kind: HumanStepKind, overrides: Partial<DraftStep> = {}) => {
    steps.push({ ...newStep(kind, overrides), seq: base + steps.length });
  };

  for (const step of recording.steps) {
    if (step.status !== "completed") {
      skipped += 1;
      continue;
    }
    const args = argsOf(step);
    const selector = selectorOf(step);
    switch (step.tool) {
      case "navigate": {
        const url = textOf(args.url);
        if (!url) skipped += 1;
        else push("navigate", { url });
        break;
      }
      case "click":
      case "double_click":
      case "hover": {
        if (!selector) {
          skipped += 1;
          break;
        }
        push(
          step.tool === "double_click" ? "doubleClick" : step.tool === "hover" ? "hover" : "click",
          {
            selector,
          },
        );
        break;
      }
      case "fill": {
        const value = textOf(args.text) ?? textOf(args.value);
        if (!selector || value === null) {
          skipped += 1;
          break;
        }
        push("fill", { selector, value });
        break;
      }
      case "press_key": {
        const key = textOf(args.key);
        if (!key) {
          skipped += 1;
          break;
        }
        push("press", { selector, key });
        break;
      }
      case "select_option": {
        const value =
          textOf(args.value) ??
          textOf(args.label) ??
          (args.index !== undefined ? String(args.index) : null);
        if (!selector || value === null) {
          skipped += 1;
          break;
        }
        push("select", { selector, value });
        break;
      }
      case "scroll":
        push("scroll", {
          value: numberText(args.pixels ?? args.deltaY ?? args.y, 400),
        });
        break;
      case "wait": {
        const seconds =
          typeof args.seconds === "number"
            ? args.seconds
            : typeof args.ms === "number"
              ? args.ms / 1000
              : 1;
        push("wait", { value: numberText(seconds, 1) });
        break;
      }
      case "get_text": {
        if (!selector) {
          skipped += 1;
          break;
        }
        push("extract", { selector, variable: `text_${step.seq}`, attribute: "text" });
        break;
      }
      case "get_html": {
        if (!selector) {
          skipped += 1;
          break;
        }
        push("extract", { selector, variable: `html_${step.seq}`, attribute: "html" });
        break;
      }
      case "get_attribute": {
        const attribute = textOf(args.name) ?? textOf(args.attribute);
        if (!selector || !attribute) {
          skipped += 1;
          break;
        }
        push("extract", {
          selector,
          variable: `attr_${step.seq}`,
          attribute,
        });
        break;
      }
      default:
        // Planning reads, tab plumbing, file tools and Composio discovery have
        // no faithful native-step equivalent; skip rather than guess.
        skipped += 1;
        break;
    }
  }

  return { steps, skipped };
}

/** Convert and open the recorder with the draft so the user can review/edit. */
export function openTaskRecordingAsWorkflow(recording: TaskRecording): TaskRecordingConversion {
  const conversion = convertTaskRecording(recording);
  if (conversion.steps.length === 0) {
    throw new Error("This recording produced no editable browser steps.");
  }
  const draft = useHumanRecorderDraft.getState();
  draft.clear();
  draft.setProfile(recording.profileId || null);
  draft.setName(recording.goal.trim() || recording.agentName || "Workflow");
  draft.setSteps(conversion.steps);
  useHumanRecorderOverlay.getState().openFor(recording.profileId || null);
  return conversion;
}
