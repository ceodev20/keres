import { newStep } from "../lib/humanFlow";
import type { DraftStep } from "../lib/humanFlow";
import type { HumanStepKind, MaterializedStep } from "../types";
import { aiRun, generateScriptSource, verifyScriptSource } from "./humanRecording";
import type { PickedElement } from "./pagePicker";

export type AuthoringScope = "page" | "element" | "none";

export type AuthoringAtom =
  | {
      kind: "smart";
      source: string;
      hash: string;
      output: string;
      variable?: string;
    }
  | {
      kind: "judgment";
      output: string;
      vars: Record<string, string>;
      materialized: MaterializedStep[];
      connectorCalls: string[];
      variable?: string;
    };

export type AuthoringPreview =
  | AuthoringAtom
  | {
      kind: "plan";
      parts: AuthoringAtom[];
    };

export interface AuthoringRequest {
  prompt: string;
  profileId: string | null;
  sessionId: string | null;
  pageId: string | null;
  variables: Record<string, string>;
  scope: AuthoringScope;
  target?: PickedElement | null;
  /** First free step sequence in the draft; keeps plan variables collision-free. */
  nextSeq?: number;
  /** User explicitly wants the model to run this step on every replay. */
  forceJudgment?: boolean;
}

export interface AuthoringTurn {
  role: "user" | "assistant";
  text: string;
}

export function previewVariables(preview: AuthoringPreview): Record<string, string> {
  const values: Record<string, string> = {};
  const add = (atom: AuthoringAtom) => {
    if (atom.kind === "judgment") {
      Object.assign(values, atom.vars);
      if (atom.variable && atom.output.trim()) values[atom.variable] = atom.output;
      return;
    }
    if (atom.variable && atom.output.trim()) values[atom.variable] = atom.output;
  };
  if (preview.kind === "plan") preview.parts.forEach(add);
  else add(preview);
  return values;
}

function wantsReadResult(prompt: string): boolean {
  if (
    /\b(fill|type|enter|put|paste|click|tap|submit|open|navigate|visit|sign\s*up|log\s*in)\b/i.test(
      prompt,
    )
  ) {
    return false;
  }
  return /\b(get|read|extract|capture|grab|find|return|collect|list|summari[sz]e|email|link|code|otp|username|password|title|url|text|content|topics?|items?|rows?)\b/i.test(
    prompt,
  );
}

function suggestResultVariable(prompt: string, variableNames: string[], nextSeq: number): string {
  const candidates: Array<[RegExp, string]> = [
    [/verification\s+link|confirm(?:ation)?\s+link|\blink\b/i, "verification_link"],
    [/\bemail\s+address\b|\bemail\b|\be-mail\b/i, "email"],
    [/\busername\b|\buser\s+name\b/i, "username"],
    [/\bpassword\b|\bpasscode\b/i, "password"],
    [/\b(?:otp|code|pin)\b/i, "code"],
    [/\btitle\b/i, "title"],
    [/\burl\b|\bhref\b/i, "url"],
    [/\bsummary\b|\bsummarize\b/i, "summary"],
    [/\btopics?\b/i, "topics"],
    [/\bitems?\b|\brows?\b/i, "items"],
    [/\bmessage\b|\bnote\b|\bemail\s+body\b/i, "message"],
  ];
  const existing = new Set(variableNames.map((name) => name.toLowerCase()));
  const preferred = candidates.find(([pattern]) => pattern.test(prompt))?.[1] ?? `smart_${nextSeq}`;
  let name = preferred;
  let suffix = 2;
  while (existing.has(name.toLowerCase())) {
    name = `${preferred}_${suffix}`;
    suffix += 1;
  }
  return name;
}

export function previewDetails(preview: AuthoringPreview): string {
  const atom = (part: AuthoringAtom, label: string): string => {
    if (part.kind === "judgment") {
      const values = Object.entries(part.vars)
        .map(([key, value]) => `${key} = ${value}`)
        .join("\n");
      return `${label}AI result:\n${part.output || values || "No output."}`;
    }
    return `${label}${part.source}${part.output ? `\nResult: ${part.output}` : ""}`;
  };
  if (preview.kind === "plan") {
    return preview.parts.map((part, index) => atom(part, `Step ${index + 1}: `)).join("\n\n");
  }
  return atom(preview, "");
}

export function previewSummary(preview: AuthoringPreview): string {
  if (preview.kind === "plan") {
    const smart = preview.parts.filter((part) => part.kind === "smart").length;
    const ai = preview.parts.length - smart;
    return `${preview.parts.length}-step plan: ${smart} Smart, ${ai} AI judgment. Add all steps.`;
  }
  if (preview.kind === "smart") {
    const saved = preview.variable ? ` Saved as {{${preview.variable}}}.` : "";
    return `Proved deterministic step.${saved} Replay uses no AI.`;
  }
  if (preview.materialized.length > 0) {
    return `${preview.materialized.length} proved browser step${preview.materialized.length === 1 ? "" : "s"} found.`;
  }
  return "AI judgment preview. This step calls the model on every run.";
}

export function materializedToSteps(steps: MaterializedStep[]): DraftStep[] {
  const base = Date.now();
  return steps.map((step, index) =>
    newStep(step.kind as HumanStepKind, {
      seq: base + index,
      url: step.url ?? null,
      selector: step.selector ?? null,
      locator: (step.locator as DraftStep["locator"]) ?? null,
      value: step.value ?? null,
      key: step.key ?? null,
      variable: step.variable ?? null,
      attribute: step.attribute ?? null,
      meta: { ...(step.meta ?? {}) },
    }),
  );
}

function targetSelector(request: AuthoringRequest): string | null {
  if (request.target?.selector) return request.target.selector;
  if (request.scope === "element") return "";
  return null;
}

function splitCompositePrompt(prompt: string): string[] {
  const lines = prompt
    .split(/\n+|;\s*/)
    .map((part) => part.trim())
    .filter(Boolean);
  if (lines.length > 1) return lines;
  const match = prompt.match(
    /^(.*?)\b(?:and then|then|and)\s+(?=(?:save|write|store|export|put)\b)(.*)$/i,
  );
  if (match?.[1]?.trim() && match[2]?.trim()) return [match[1].trim(), match[2].trim()];
  return [prompt.trim()];
}

function isCreativeClause(text: string): boolean {
  return /\b(generate|draft|summari[sz]e|rewrite|compose|invent|choose|decide|pick the best|write (?:a|an|the) (?:short |brief )?(?:message|note|email|paragraph|poem))\b/i.test(
    text,
  );
}

function variableName(text: string, index: number): string {
  if (/romance/i.test(text)) return "romance_message";
  if (/summar/i.test(text)) return "summary";
  if (/message|note|email|poem/i.test(text)) return "message";
  if (/choose|best|decide|pick/i.test(text)) return "choice";
  return `result_${index + 1}`;
}

function saveTarget(text: string): { file: string; variable: string } | null {
  const fileMatch = text.match(/([A-Za-z0-9_./-]+\.(?:json|txt|csv))/);
  if (!fileMatch) return null;
  const file = fileMatch[1];
  return { file, variable: file.replace(/\.[^.]+$/, "").replace(/[^A-Za-z0-9_]/g, "_") };
}

async function saveRecipe(
  request: AuthoringRequest,
  text: string,
  sourceVariable: string,
  index: number,
): Promise<AuthoringAtom> {
  const target = saveTarget(text);
  if (!target) throw new Error("Keres could not find the file name to save to.");
  const file = JSON.stringify(target.file);
  const source = target.file.toLowerCase().endsWith(".json")
    ? `write_json(${file}, #{ "${sourceVariable}": ${sourceVariable} }); "saved ${target.file}"`
    : `write_file(${file}, ${sourceVariable}); "saved ${target.file}"`;
  const proof = await verifyScriptSource(
    source,
    { [sourceVariable]: "sample value" },
    undefined,
    request.sessionId,
    request.pageId,
  );
  if (!proof.ok || !proof.hash) {
    throw new Error(proof.error ?? "Keres could not prove the save step.");
  }
  return {
    kind: "smart",
    source,
    hash: proof.hash,
    output: proof.output ?? `saves ${target.file}`,
    variable: `saved_${index + 1}`,
  };
}

function looksLikePlaceholder(text: string): boolean {
  const value = text.trim().toLowerCase();
  if (!value) return true;
  if (
    ["the final value", "final value", "value", "actual value", "example value"].includes(value)
  ) {
    return true;
  }
  return /^\{\s*"[^"]+"\s*:\s*"the final value"\s*\}$/.test(text.trim());
}

async function runJudgment(
  request: AuthoringRequest,
  prompt: string,
  variables: Record<string, string>,
): Promise<Awaited<ReturnType<typeof aiRun>>> {
  const first = await aiRun({
    prompt,
    variables,
    profileId: request.profileId,
    sessionId: request.sessionId,
    pageId: request.pageId,
    allowDestructive: false,
  });
  const usefulVars = Object.values(first.vars).some((value) => !looksLikePlaceholder(value));
  if (!looksLikePlaceholder(first.output) || usefulVars) return first;
  const retry = await aiRun({
    prompt: `${prompt}\n\nIMPORTANT: return the actual generated result. Do not repeat the example placeholder.`,
    variables,
    profileId: request.profileId,
    sessionId: request.sessionId,
    pageId: request.pageId,
    allowDestructive: false,
  });
  if (
    looksLikePlaceholder(retry.output) &&
    !Object.values(retry.vars).some((value) => !looksLikePlaceholder(value))
  ) {
    throw new Error(
      "AI returned an example placeholder instead of a result. Refine the request and try again.",
    );
  }
  return retry;
}

export async function authorPlan(request: AuthoringRequest): Promise<AuthoringPreview> {
  if (request.forceJudgment) return authorStep(request);
  const clauses = splitCompositePrompt(request.prompt);
  if (clauses.length < 2) return authorStep(request);
  const parts: AuthoringAtom[] = [];
  const baseSeq = request.nextSeq ?? 1;
  let previousVariable = "";
  for (let index = 0; index < clauses.length; index += 1) {
    const text = clauses[index];
    if (previousVariable && saveTarget(text)) {
      parts.push(await saveRecipe(request, text, previousVariable, index));
      continue;
    }
    if (isCreativeClause(text)) {
      const variable = variableName(text, index);
      const judged = await runJudgment(
        request,
        `${text}. Reply with ONLY a JSON object like {"${variable}":"the final value"}. Return the REAL generated value, not the example placeholder. No analysis, no markdown.`,
        request.variables,
      );
      parts.push({
        kind: "judgment",
        output: judged.output,
        vars: judged.vars,
        materialized: judged.materializedSteps ?? [],
        connectorCalls: judged.connectorCalls ?? [],
        variable,
      });
      previousVariable = variable;
      continue;
    }
    const atom = await authorStep({ ...request, prompt: text });
    if (atom.kind === "smart") {
      atom.variable = atom.variable ?? `smart_${baseSeq + index}`;
      previousVariable = atom.variable;
    } else {
      const first = Object.keys(atom.vars)[0];
      atom.variable = atom.variable || first || `result_${baseSeq + index}`;
      previousVariable = atom.variable;
    }
    parts.push(atom);
  }
  return { kind: "plan", parts };
}

export async function authorStep(request: AuthoringRequest): Promise<AuthoringAtom> {
  const prompt = request.prompt.trim();
  if (!prompt) throw new Error("Describe what the step should do.");
  const suggestedVariable = wantsReadResult(prompt)
    ? suggestResultVariable(prompt, Object.keys(request.variables), request.nextSeq ?? 1)
    : undefined;
  if (request.forceJudgment) {
    const target = request.target;
    const targetNote = target
      ? `\nUse the picked element: selector ${target.selector}${target.text ? `, visible text ${JSON.stringify(target.text.slice(0, 300))}` : ""}.`
      : "";
    const judged = await runJudgment(request, `${prompt}${targetNote}`, request.variables);
    return {
      kind: "judgment",
      output: judged.output,
      vars: judged.vars,
      materialized: judged.materializedSteps ?? [],
      connectorCalls: judged.connectorCalls ?? [],
      variable: suggestedVariable,
    };
  }
  const smart = await generateScriptSource(
    prompt,
    request.variables,
    request.sessionId,
    request.pageId,
    request.profileId,
    {
      mode: "create",
      targetSelector: targetSelector(request),
      targetScope: request.scope,
      targetSnapshot: request.target ?? null,
      liveBrowser: true,
    },
  );
  if (smart.source && smart.hash) {
    return {
      kind: "smart",
      source: smart.source,
      hash: smart.hash,
      output: smart.output ?? "",
      variable: suggestedVariable,
    };
  }
  // A picked element must never silently become a page-blind AI judgment.
  // The backend's target recipe is authoritative; if it could not prove the
  // requested text/action, show the real reason so the user can refine it.
  if (request.target || request.scope === "element") {
    throw new Error(
      smart.error ??
        "Keres could not prove this against the picked element. Refine the request or pick the element again.",
    );
  }
  const judged = await runJudgment(request, prompt, request.variables);
  return {
    kind: "judgment",
    output: judged.output,
    vars: judged.vars,
    materialized: judged.materializedSteps ?? [],
    connectorCalls: judged.connectorCalls ?? [],
    variable: suggestedVariable,
  };
}

export async function refinePlan(
  request: AuthoringRequest,
  previous: AuthoringPreview,
  message: string,
): Promise<AuthoringPreview> {
  if (previous.kind === "plan") {
    return authorPlan({ ...request, prompt: `${request.prompt.trim()}\n${message.trim()}` });
  }
  return refineStep(request, previous, message);
}

export async function refineStep(
  request: AuthoringRequest,
  previous: AuthoringAtom,
  message: string,
): Promise<AuthoringAtom> {
  const refinement = message.trim();
  if (!refinement) throw new Error("Say what should change.");
  if (request.forceJudgment) {
    const judged = await runJudgment(
      request,
      `${request.prompt.trim()}\n\nPrevious result:\n${previous.output}\n\nRefine: ${refinement}`,
      {
        ...request.variables,
        ...(previous.kind === "judgment" ? previous.vars : {}),
      },
    );
    return {
      kind: "judgment",
      output: judged.output,
      vars: judged.vars,
      materialized: judged.materializedSteps ?? [],
      connectorCalls: judged.connectorCalls ?? [],
      variable: previous.variable,
    };
  }
  if (previous.kind === "smart") {
    const smart = await generateScriptSource(
      request.prompt.trim(),
      request.variables,
      request.sessionId,
      request.pageId,
      request.profileId,
      {
        currentSource: previous.source,
        mode: "refine",
        history: [
          { prompt: request.prompt.trim(), status: "verified" },
          { prompt: refinement, status: "refining" },
        ],
        targetSelector: targetSelector(request),
        targetScope: request.scope,
        targetSnapshot: request.target ?? null,
        liveBrowser: true,
      },
    );
    if (smart.source && smart.hash) {
      return {
        kind: "smart",
        source: smart.source,
        hash: smart.hash,
        output: smart.output ?? "",
        variable: previous.variable,
      };
    }
    throw new Error(smart.error ?? "Keres could not refine the proved step.");
  }
  // A target request that previously fell into judgment should re-enter the
  // deterministic path, not repeat the page-blind model answer.
  if (request.target || request.scope === "element") {
    return authorStep({ ...request, prompt: `${request.prompt.trim()}\n${refinement}` });
  }
  const judged = await runJudgment(
    request,
    `${request.prompt.trim()}\n\nPrevious result:\n${previous.output}\n\nRefine: ${refinement}`,
    { ...request.variables, ...previous.vars },
  );
  return {
    kind: "judgment",
    output: judged.output,
    vars: judged.vars,
    materialized: judged.materializedSteps ?? [],
    connectorCalls: judged.connectorCalls ?? [],
    variable: previous.variable,
  };
}

function atomToSteps(atom: AuthoringAtom, prompt: string, nextSeq: number): DraftStep[] {
  if (atom.kind === "smart") {
    return [
      newStep("script", {
        label: prompt.trim().slice(0, 120),
        script: {
          source: atom.source,
          version: 1,
          verifiedOutputHash: atom.hash,
          batch: null,
        },
        variable: atom.variable ?? `smart_${nextSeq}`,
      }),
    ];
  }
  if (atom.materialized.length > 0) {
    return materializedToSteps(atom.materialized);
  }
  return [
    newStep("ai", {
      label: prompt.trim().slice(0, 120),
      value: prompt.trim(),
      variable: atom.variable ?? "",
    }),
  ];
}

export function previewToSteps(
  preview: AuthoringPreview,
  prompt: string,
  nextSeq: number,
): DraftStep[] {
  if (preview.kind === "plan") {
    return preview.parts.flatMap((part, index) =>
      atomToSteps(
        part,
        part.kind === "smart" ? `${prompt} (${index + 1})` : prompt,
        nextSeq + index,
      ),
    );
  }
  return atomToSteps(preview, prompt, nextSeq);
}
