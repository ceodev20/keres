import { KIND_LABEL } from "./humanFlow";
import type { HumanRecording, HumanStep } from "../types";

function detail(step: HumanStep): string {
  if (step.kind === "navigate" && step.url) return ` ${step.url}`;
  if (step.dynamic) return ` ${step.dynamic.containerSelector} -> watched item`;
  if (step.selector) return ` ${step.selector}`;
  if (step.value) return ` ${step.value}`;
  return "";
}

/**
 * Read-only execution plan for a workflow. Native actions execute in the
 * interpreter (with healing/frames/tabs); Smart steps execute as verified
 * Rhai. This is a plan preview, not a standalone runnable script.
 */
export function renderWorkflowPlan(recording: HumanRecording): string {
  const lines: string[] = [
    `// Keres execution plan — ${recording.name || "workflow"}`,
    "// Native actions run in Keres's interpreter; Smart steps run as verified Rhai.",
    "// This preview is for review only; it is not a standalone script.",
    "",
  ];
  for (const step of recording.steps) {
    lines.push(`__step_start("${step.seq}")`);
    if (step.kind === "script" && step.script?.source) {
      lines.push(`// Smart step: ${step.label || "verified logic"}`);
      for (const sourceLine of step.script.source.split("\n")) {
        lines.push(`  ${sourceLine}`);
      }
    } else if (step.kind === "ai") {
      lines.push(`// AI step: ${step.value || step.label || "ask AI"}`);
    } else if (step.kind === "app") {
      const slug = step.meta?.["toolSlug"] ?? "app action";
      const inputs = step.meta?.["arguments"] ?? "{}";
      lines.push(`// App step: ${slug} ${inputs} (deterministic; no AI)`);
    } else if (step.kind === "if") {
      const branches = step.meta?.branches ? "branches" : "condition";
      lines.push(`// Conditions (${branches}): ${step.label || "if / otherwise"}`);
    } else if (step.kind === "extract") {
      lines.push(
        `// ${KIND_LABEL[step.kind]}${detail(step)}${step.variable ? ` -> {{${step.variable}}}` : ""}`,
      );
    } else {
      lines.push(`// ${KIND_LABEL[step.kind]}${detail(step)}`);
    }
    lines.push(`__step_end("${step.seq}")`);
    lines.push("");
  }
  return lines.join("\n");
}
