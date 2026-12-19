import { writeBytesFile } from "../services/files";
import type { WorkflowDefinition, WorkflowPlan } from "../types";

const URL_PATTERN = /\b((?:https?:\/\/)?(?:[a-z0-9-]+\.)+[a-z]{2,}(?:\/[^\s,;)\]]*)?)/gi;

/** Candidate page URLs mentioned in a plain-English task. Email domains
 * preceded by @ are skipped. Returned values are deduped and https-normalized. */
export function extractPromptUrls(prompt: string): string[] {
  const found: string[] = [];
  for (const match of prompt.matchAll(URL_PATTERN)) {
    const raw = match[1]?.replace(/[).,;!?]+$/, "") ?? "";
    if (!raw) continue;
    if (/^[^/]+\.(json|txt|csv|pdf|md|html?|png|jpe?g|gif|webp|xlsx?|docx?|zip)$/i.test(raw)) {
      continue;
    }
    const index = match.index ?? 0;
    if (index > 0 && prompt[index - 1] === "@") continue;
    const url = /^https?:\/\//i.test(raw) ? raw : `https://${raw}`;
    if (!found.some((entry) => entry.toLowerCase() === url.toLowerCase())) {
      found.push(url);
    }
    if (found.length >= 4) break;
  }
  return found;
}

export function workflowGuide(plan: WorkflowPlan): string {
  const lines = [
    `# ${plan.workflow.name}`,
    "",
    "## What it does",
    plan.goal,
    "",
    "## Requirements",
    plan.target === "apps" || plan.apps.length > 0
      ? "- External app target. Connect the services below before running."
      : plan.workflow.defaultProfileId
        ? `- Browser profile: ${plan.workflow.defaultProfileId}`
        : "- Choose a browser profile before running.",
    ...(plan.apps.length
      ? [
          "",
          "## Apps to connect",
          ...plan.apps.flatMap((app) => [
            `- ${app.name}: ${app.connected ? "connected" : "needs connection"}`,
            ...app.setup.map((line) => `  - ${line}`),
            ...(app.actions.length ? [`  - Actions: ${app.actions.join(", ")}`] : []),
          ]),
        ]
      : []),
    ...(plan.variables.length
      ? [
          "- Values to supply:",
          ...plan.variables.map(
            (variable) => `  - ${variable.name}: ${variable.description || "required"}`,
          ),
        ]
      : ["- No extra values are required."]),
    "",
    "## Steps",
    ...plan.steps.map((step, index) => `${index + 1}. ${step}`),
    "",
    "## Review before running",
    ...(plan.warnings.length
      ? plan.warnings.map((warning) => `- ${warning}`)
      : ["- Run this once in Build with AI so Keres can ground the real selectors."]),
    "",
    "## Provenance",
    plan.managed ? "- AI: Managed AI" : `- Provider: ${plan.provider}`,
    ...(plan.managed ? [] : [`- Model: ${plan.model}`]),
    `- Authoring knowledge: v${plan.knowledgeVersion}`,
    ...(plan.managed ? [] : [`- Visual page reading: ${plan.visionUsed ? "on" : "off"}`]),
    "",
  ];
  return lines.join("\n");
}

function toBase64(content: string): string {
  const bytes = new TextEncoder().encode(content);
  let binary = "";
  for (let index = 0; index < bytes.length; index += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(index, index + 0x8000));
  }
  return btoa(binary);
}

export interface WorkflowExportResult {
  jsonRel: string;
  guideRel?: string;
}

function exportablePlan(plan: WorkflowPlan): WorkflowPlan {
  return {
    ...plan,
    recon: plan.recon.map((page) => ({
      url: page.url,
      title: page.title,
      evidence: page.evidence,
      ...(page.error ? { error: page.error } : {}),
    })),
  };
}

export function workflowExportPayload(
  workflow: WorkflowDefinition,
  guide: string | undefined,
  extra?: { authoringKnowledgeVersion?: number; plan?: WorkflowPlan },
) {
  return {
    format: "keres.workflow",
    formatVersion: 2,
    authoringKnowledgeVersion: extra?.authoringKnowledgeVersion ?? null,
    ...(extra?.plan ? { plan: exportablePlan(extra.plan) } : {}),
    workflow,
    guide: guide ?? "",
  };
}

function safeFilename(name: string): string {
  return (
    name
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 60) || "keres-workflow"
  );
}

export async function downloadWorkflowDefinition(
  workflow: WorkflowDefinition,
  guide?: string,
  extra?: { authoringKnowledgeVersion?: number; plan?: WorkflowPlan },
  directory = "Downloads",
  baseName?: string,
): Promise<WorkflowExportResult> {
  const base = safeFilename(baseName || workflow.name);
  const dir = directory.trim().replace(/^\/+|\/+$/g, "");
  const payload = workflowExportPayload(workflow, guide, extra);
  const jsonRel = await writeBytesFile(
    `${dir ? `${dir}/` : ""}${base}.keres-workflow.json`,
    toBase64(JSON.stringify(payload, null, 2)),
  );
  let guideRel: string | undefined;
  if (guide) {
    guideRel = await writeBytesFile(
      `${dir ? `${dir}/` : ""}${base}-guide.md`,
      toBase64(guide),
    );
  }
  return { jsonRel, guideRel };
}

export async function downloadWorkflowPlan(
  plan: WorkflowPlan,
  directory = "Downloads",
  baseName?: string,
): Promise<WorkflowExportResult> {
  return downloadWorkflowDefinition(
    plan.workflow,
    workflowGuide(plan),
    {
      authoringKnowledgeVersion: plan.knowledgeVersion,
      plan,
    },
    directory,
    baseName,
  );
}

export interface ImportedWorkflowExport {
  workflow: WorkflowDefinition;
  plan: WorkflowPlan | null;
  guide: string;
  formatVersion: number;
}

function planFromExport(
  raw: unknown,
  workflow: WorkflowDefinition,
  knowledgeVersion: number,
): WorkflowPlan | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Partial<WorkflowPlan> & Record<string, unknown>;
  const variables = Array.isArray(record.variables) ? record.variables : [];
  const recon = Array.isArray(record.recon) ? record.recon : [];
  return {
    schemaVersion: Number(record.schemaVersion) || 1,
    knowledgeVersion: Number(record.knowledgeVersion) || knowledgeVersion,
    goal: typeof record.goal === "string" ? record.goal : workflow.goal,
    rules: Array.isArray(record.rules) ? record.rules.map(String) : [],
    steps: Array.isArray(record.steps)
      ? record.steps.map(String)
      : workflow.steps.map((step) => step.label || step.kind),
    expectedOutput: typeof record.expectedOutput === "string" ? record.expectedOutput : undefined,
    variables: variables as WorkflowPlan["variables"],
    workflow,
    warnings: Array.isArray(record.warnings) ? record.warnings.map(String) : [],
    model: typeof record.model === "string" ? record.model : "",
    provider: typeof record.provider === "string" ? record.provider : "",
    managed: record.managed === true,
    visionUsed: record.visionUsed === true,
    target:
      record.target === "apps" || record.target === "mixed" || record.target === "auto"
        ? record.target
        : "browser",
    apps: Array.isArray(record.apps) ? (record.apps as WorkflowPlan["apps"]) : [],
    recon: recon as WorkflowPlan["recon"],
  };
}

/** Accepts a bare WorkflowDefinition, a v1 envelope, or a v2 export. */
export function workflowExportFromFile(value: unknown): ImportedWorkflowExport {
  if (!value || typeof value !== "object") {
    throw new Error("This file is not a Keres workflow.");
  }
  const record = value as Record<string, unknown>;
  if (record.format === "keres.workflow") {
    if (!record.workflow || typeof record.workflow !== "object") {
      throw new Error("This Keres workflow file has no workflow definition.");
    }
    const workflow = record.workflow as WorkflowDefinition;
    const knowledgeVersion = Number(record.authoringKnowledgeVersion) || 1;
    return {
      workflow,
      plan: planFromExport(record.plan, workflow, knowledgeVersion),
      guide: typeof record.guide === "string" ? record.guide : "",
      formatVersion: Number(record.formatVersion) || 1,
    };
  }
  if (record.schemaVersion && record.steps) {
    const workflow = value as WorkflowDefinition;
    return { workflow, plan: null, guide: "", formatVersion: 1 };
  }
  throw new Error("This file is not a Keres workflow.");
}

export function workflowFromDownloadedFile(value: unknown): WorkflowDefinition {
  return workflowExportFromFile(value).workflow;
}
