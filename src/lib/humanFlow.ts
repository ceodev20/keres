import type { DynamicTarget, HumanStep, HumanStepKind, Locator } from "../types";

export type DraftStep = Omit<HumanStep, "seq"> & { seq: number };

/**
 * True while any element picker is driving the page. The drain poll skips
 * its cycles while set — picker and drain round-trips fighting over the same
 * target are the prime in-page jank during manual picks, and a picker on a
 * wedged page must never stall capture behind it.
 */
export const pickerBus = { active: false };

/**
 * Closest saved-variable name for a misspelled `{{placeholder}}` (`{{link}}`
 * vs saved `verification_link` — observed live stopping an AI step).
 * Case-insensitive exact match first, then substring either way with the
 * shortest name winning; `null` when nothing resembles it. Mirrors the
 * backend's `suggest_placeholder` (replay suggests, never substitutes).
 * Pure — unit-testable.
 */
export function suggestVarName(name: string, variables: string[]): string | null {
  const needle = name.trim().toLowerCase();
  if (needle.length < 2) return null;
  const exact = variables.find((v) => v.toLowerCase() === needle && v !== name);
  if (exact) return exact;
  const hits = variables.filter((v) => {
    const low = v.toLowerCase();
    return low.includes(needle) || needle.includes(low);
  });
  if (!hits.length) return null;
  return hits.slice().sort((a, b) => a.length - b.length)[0];
}

/**
 * Rejects after `ms` — bounds any invoke the backend may hold for its full
 * command ceiling (see runAutomationSoon). Shared by the recorder's poll
 * loops so one stuck page costs a skipped cycle, never the UI.
 */
export function soon<T>(promise: Promise<T>, ms: number, label: string): Promise<T> {
  let timer: number | null = null;
  const timeout = new Promise<never>((_, reject) => {
    timer = window.setTimeout(() => reject(new Error(`${label} timed out after ${ms}ms`)), ms);
  });
  return Promise.race([promise, timeout]).finally(() => {
    if (timer != null) window.clearTimeout(timer);
  });
}

export const KIND_LABEL: Record<HumanStepKind, string> = {
  navigate: "Navigate",
  click: "Click",
  doubleClick: "Double click",
  fill: "Fill",
  type: "Type",
  press: "Press key",
  select: "Select",
  scroll: "Scroll",
  hover: "Hover",
  extract: "Extract",
  wait: "Wait",
  if: "Conditions",
  tabOpen: "New tab",
  tabSwitch: "Switch tab",
  tabClose: "Close tab",
  clipboardCopy: "Copy",
  clipboardPaste: "Paste",
  upload: "Upload",
  screenshot: "Screenshot",
  ai: "AI step",
  app: "Use an app",
  read: "Read file",
  write: "Write file",
  delete: "Delete file",
  setVariable: "Set variable",
  restart: "Restart",
  loop: "Repeat",
  loopEnd: "End repeat",
  transform: "Transform",
  script: "Smart step",
  runRecording: "Run another recording",
  notify: "Send an alert",
  http: "HTTP request",
};

/**
 * The single tools list for the Add-step pickers: one flat list, ordered
 * by frequency (everyday page actions first), so adding a step is one
 * choice instead of a taxonomy quiz. The two smart tools sit adjacent —
 * AI decides thinks fresh every replay, Script replays a verified script
 * free — then conditions/repeats, then value tools, then Restart last.
 * Legacy file kinds (read/write/delete) are intentionally absent: scripts
 * cover file work, and old recordings containing them still replay and
 * edit. Coverage is enforced by test (every kind listed exactly once,
 * except the legacy-hidden set).
 */
export const TOOL_KINDS: HumanStepKind[] = [
  "tabOpen",
  "navigate",
  "click",
  "fill",
  "type",
  "extract",
  "clipboardCopy",
  "clipboardPaste",
  "doubleClick",
  "press",
  "select",
  "scroll",
  "hover",
  "screenshot",
  "upload",
  "wait",
  "tabSwitch",
  "tabClose",
  "ai",
  "script",
  "runRecording",
  "if",
  "loop",
  "loopEnd",
  "setVariable",
  "transform",
  "restart",
];

/**
 * The AI-assisted steps are one user-facing concept: an Agent step chooses
 * whether AI writes a verified script once or decides live on every replay.
 * They stay in TOOL_KINDS for legacy labels/replay, but never appear in the
 * manual Add/Conditions pickers.
 */
export const AGENT_STEP_KINDS: HumanStepKind[] = ["script", "ai"];

/**
 * Standard tools: the everyday list every user sees. Advanced tools hide
 * behind one "Advanced tools" toggle in each picker so the default surface
 * stays calm while power stays one tap away. The split is enforced by test
 * (standard + advanced == TOOL_KINDS, no overlap).
 */
export const STANDARD_TOOL_KINDS: HumanStepKind[] = [
  "tabOpen",
  "navigate",
  "click",
  "fill",
  "type",
  "extract",
  "clipboardCopy",
  "clipboardPaste",
  "doubleClick",
  "press",
  "select",
  "scroll",
  "hover",
  "screenshot",
  "upload",
  "wait",
  "tabSwitch",
  "tabClose",
  "ai",
  "script",
  "runRecording",
];

/** Power tools: conditions, repeats, value plumbing, restart. Behind the
 * Advanced toggle — never in a new user's face, always reachable. */
export const ADVANCED_TOOL_KINDS: HumanStepKind[] = [
  "if",
  "loop",
  "loopEnd",
  "setVariable",
  "transform",
  "restart",
];

/**
 * What each picker can actually build (a subset of TOOL_KINDS — the toggle
 * only reveals buildable advanced tools, never dead ends):
 * - Add sheet: manual tools; Agent step owns `script`/`ai`.
 * - Conditions sheet (branch actions): manual tools except
 *   `if`/`loop`/`loopEnd` (branch-unsafe) and `transform` (promote-only);
 *   Agent step owns `script`/`ai` there too.
 */
export const ADD_PICKER_KINDS: HumanStepKind[] = TOOL_KINDS.filter(
  (k) => k !== "transform" && !AGENT_STEP_KINDS.includes(k),
);
export const LOGIC_PICKER_KINDS: HumanStepKind[] = TOOL_KINDS.filter(
  (k) =>
    k !== "if" &&
    k !== "loop" &&
    k !== "loopEnd" &&
    k !== "transform" &&
    !AGENT_STEP_KINDS.includes(k),
);

/** Step kinds kept out of the pickers: covered by Script for new flows,
 * but old recordings containing them still replay and edit. */
export const LEGACY_HIDDEN_KINDS: HumanStepKind[] = ["read", "write", "delete", "app"];

/** Steps that have a dedicated router card and never appear in the generic
 * manual picker (their fields are not expressible as a plain form). */
export const ROUTER_ONLY_KINDS: HumanStepKind[] = ["notify", "http"];

/**
 * Every variable name a recording makes available: step variables plus
 * everything mapped inside read/write/loop file maps (columnMap, jsonMap),
 * plain meta variables, and loop row vars — so every dropdown lists ALL of
 * them, not just the first mapped one. Pure.
 */
export function collectStepVariables(
  steps: Array<{ variable?: string | null; meta?: Record<string, string> | null }>,
): string[] {
  const set = new Set<string>();
  const add = (raw: unknown) => {
    if (typeof raw !== "string") return;
    for (const v of raw
      .split(",")
      .map((x) => x.trim())
      .filter(Boolean))
      set.add(v);
  };
  const addMapValues = (raw: unknown) => {
    if (typeof raw !== "string" || !raw.trim()) return;
    try {
      const parsed: unknown = JSON.parse(raw);
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        for (const v of Object.values(parsed as Record<string, unknown>)) add(v);
      }
    } catch {
      /* not a map — ignore */
    }
  };
  for (const s of steps) {
    add(s.variable);
    const meta = s.meta ?? {};
    add(meta["variable"]);
    addMapValues(meta["columnMap"]);
    addMapValues(meta["jsonMap"]);
    add(meta["rowVar"]);
  }
  return Array.from(set);
}

/**
 * Placeholders used before any earlier step produces them. Task Studio blocks
 * Run on these so a missing Smart step never burns a live AI run.
 */
export function findUnresolvedStepVariables(
  steps: HumanStep[],
): Array<{ seq: number; name: string }> {
  const produced = new Set<string>();
  const missing: Array<{ seq: number; name: string }> = [];
  for (const step of steps) {
    const own = new Set(
      (step.variable ?? "")
        .split(",")
        .map((name) => name.trim())
        .filter(Boolean),
    );
    const texts = [
      step.value,
      step.url,
      step.key,
      step.selector,
      step.alert?.title,
      step.alert?.message,
    ]
      .filter((value): value is string => typeof value === "string" && value.length > 0)
      .join("\n");
    for (const match of texts.matchAll(/\{\{\s*([A-Za-z0-9_-]+)\s*\}\}/g)) {
      const name = match[1];
      if (!produced.has(name) && !own.has(name)) {
        missing.push({ seq: step.seq, name });
      }
    }
    for (const name of own) produced.add(name);
  }
  return missing;
}

export interface SemanticSource {
  tag?: string | null;
  role?: string | null;
  name?: string | null;
  text?: string | null;
  testId?: string | null;
  placeholder?: string | null;
}

/**
 * Builds the best structured locator for a recorded/picked element, or null
 * when nothing qualifies. Priority is stability: test ids first, then
 * role+accessible-name (the recorder now reports implicit roles and real
 * accessible names — aria-label, associated <label>, name, placeholder,
 * alt, button values, title — so plain buttons/inputs qualify), then exact
 * placeholder for fields, then short link/button text. The recorded CSS
 * selector always stays on the step as the record; replay tries the
 * structured locator first and falls back to CSS on a miss.
 */
export function semanticLocator(src: SemanticSource): Locator | null {
  const testId = (src.testId ?? "").trim();
  if (testId) return { type: "testId", id: testId };
  const role = (src.role ?? "").trim();
  const name = (src.name ?? "").trim();
  if (role && name.length >= 2 && name.length <= 80) {
    return { type: "role", role, name };
  }
  const tag = (src.tag ?? "").toLowerCase();
  const placeholder = (src.placeholder ?? "").trim();
  if (
    (tag === "input" || tag === "textarea") &&
    placeholder.length >= 2 &&
    placeholder.length <= 80
  ) {
    return { type: "placeholder", text: placeholder };
  }
  const text = (src.text ?? "").trim();
  if ((tag === "a" || tag === "button") && text.length >= 2 && text.length <= 40) {
    return { type: "text", text, exact: false };
  }
  return null;
}

/**
 * Unwraps an AutomationOperation evaluate result into usable data. Engines
 * deliver the value differently (BiDi normalizes to a JSON string, CDP may
 * hand back parsed JSON), and envelope strings may be nested — peel up to a
 * few layers, then stop. Pure (no I/O) so it is unit-testable.
 */
export function parseEvaluateData(data: unknown): unknown {
  let current = data;
  for (let i = 0; i < 3; i++) {
    if (typeof current !== "string") return current;
    try {
      current = JSON.parse(current) as unknown;
    } catch {
      return current;
    }
  }
  return current;
}

export interface AttachIssue {
  pageId: string;
  reason: string;
}

/**
 * Why an evaluate round-trip failed, if it did. The automation API resolves
 * (not throws) on action failure, so both the thrown error AND the Failed
 * status payload must be checked — previously the reason was discarded and
 * the recorder went silently deaf (notably on Gecko-family engines).
 */
export function evaluateFailure(
  res: { status?: string | null; error?: { message?: string | null } | null } | null,
  caught: unknown,
): string | null {
  if (caught) return String((caught as Error)?.message ?? caught).slice(0, 160);
  if (!res) return "no response";
  if (res.status && res.status !== "COMPLETED") {
    return (res.error?.message ?? res.status).slice(0, 160);
  }
  return null;
}

/**
 * Privileged pages (new-tab, blank, browser UI) can never run page scripts
 * on any engine. Skipped for attach/drain so the status only names real
 * pages whose steps would otherwise vanish silently.
 */
export function isPrivilegedPage(url: string | null | undefined): boolean {
  if (!url) return true;
  const lower = url.toLowerCase();
  return (
    lower.startsWith("about:") ||
    lower.startsWith("chrome:") ||
    lower.startsWith("moz-") ||
    lower.startsWith("view-source:")
  );
}

/**
 * Checks a span of step kinds for wrapping in a Repeat block: a span that
 * cuts a Repeat block in half (an end without its start, or a start without
 * its end) would tangle the nesting, so it is refused with the reason.
 * Balanced spans (including whole nested blocks) wrap cleanly. Pure.
 */
export function repeatWrapCheck(
  kinds: HumanStepKind[],
): { ok: true } | { ok: false; reason: string } {
  let depth = 0;
  for (const kind of kinds) {
    if (kind === "loop") depth += 1;
    if (kind === "loopEnd") depth -= 1;
    if (depth < 0) {
      return {
        ok: false,
        reason:
          "That range cuts a Repeat block in half — include its Repeat step too, or split outside the block.",
      };
    }
  }
  if (depth !== 0) {
    return {
      ok: false,
      reason: "That range leaves a Repeat step without its End repeat — include the whole block.",
    };
  }
  return { ok: true };
}

/**
 * Splits one CSV line into fields, honoring double-quoted sections (so
 * `a,"b,c",d` is three fields, not four). Quotes are stripped, `""`
 * unescapes to `"`, surrounding whitespace is trimmed. Pure — shared by
 * header detection and mapped previews so the UI agrees with the backend
 * parser, which handles quotes the same way.
 */
export function splitCsvLine(line: string): string[] {
  const fields: string[] = [];
  let current = "";
  let inQuotes = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (inQuotes) {
      if (ch === '"') {
        if (line[i + 1] === '"') {
          current += '"';
          i++;
        } else {
          inQuotes = false;
        }
      } else {
        current += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === ",") {
      fields.push(current.trim());
      current = "";
    } else {
      current += ch;
    }
  }
  fields.push(current.trim());
  return fields;
}

/**
 * Moves the step with `fromSeq` to `toIndex` (clamped). Order only — seqs
 * are renumbered on save/play, so identity never breaks. Pure (no I/O) so
 * it is unit-testable.
 */
export function moveStepInList<T extends { seq: number }>(
  steps: T[],
  fromSeq: number,
  toIndex: number,
): T[] {
  const from = steps.findIndex((s) => s.seq === fromSeq);
  if (from < 0) return steps;
  const next = steps.slice();
  const [moved] = next.splice(from, 1);
  const clamped = Math.max(0, Math.min(next.length, toIndex));
  next.splice(clamped, 0, moved);
  return next;
}

/**
 * Splits an editor value into (saved-value choice, free text). A value that
 * is exactly one `{{Name}}` token becomes the dropdown choice so editors
 * show pickers instead of syntax; anything mixed stays free text.
 */
export function splitVarToken(raw: string): { selectedVar: string; value: string } {
  const match = raw.match(/^\{\{\s*([A-Za-z0-9_]+)\s*\}\}$/);
  if (match) return { selectedVar: match[1], value: "" };
  return { selectedVar: "", value: raw };
}

/**
 * Steps for the Rust boundary. The editor uses timestamp-like ids so list
 * keys stay unique while editing; the backend's `seq` is a u32 and rejects
 * those. Renumber every boundary payload (including nested If actions) so a
 * draft can always be replayed or saved.
 */
export function normalizeStepsForIpc(steps: readonly DraftStep[]): HumanStep[] {
  return steps.map((step, index) => {
    const next: DraftStep = {
      ...step,
      seq: index + 1,
      meta: { ...(step.meta ?? {}) },
    };
    const condition = step.condition;
    if (condition?.thenDo) {
      try {
        const parsed = JSON.parse(condition.thenDo) as unknown;
        if (Array.isArray(parsed)) {
          next.condition = {
            ...condition,
            thenDo: JSON.stringify(normalizeStepsForIpc(parsed as DraftStep[])),
          };
        }
      } catch {
        /* Leave an unreadable branch untouched; replay reports it honestly. */
      }
    }
    return next;
  });
}

/** Normalizes an optional capture start URL; only http(s) is drivable. */
export function normalizeHttpUrl(raw: string | null | undefined): string | null {
  const value = (raw ?? "").trim();
  if (!value) return null;
  const candidate = /^[a-z][a-z0-9+.-]*:\/\//i.test(value) ? value : `https://${value}`;
  try {
    const url = new URL(candidate);
    if (url.protocol !== "http:" && url.protocol !== "https:") return null;
    if (!url.hostname) return null;
    return url.toString();
  } catch {
    return null;
  }
}
export function newStep(kind: HumanStepKind, overrides: Partial<DraftStep> = {}): DraftStep {
  return {
    seq: Date.now(),
    kind,
    label: KIND_LABEL[kind],
    selector: null,
    locator: null,
    tag: null,
    role: null,
    name: null,
    text: null,
    value: null,
    url: null,
    variable: null,
    attribute: null,
    key: null,
    condition: null,
    pageUrl: null,
    meta: {},
    ...overrides,
  };
}

// Resolves {{var}} and combined {{a, b}} tokens against the live recorded variable
// values, so Add-tool steps mirrored into the browser show the real resolved text.
export function resolveVars(raw: string, varValues: Record<string, string>): string {
  return raw.replace(/\{\{\s*([A-Za-z0-9_,\s]+?)\s*\}\}/g, (_m, inner: string) => {
    const names = inner
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    return names.map((n) => varValues[n] ?? "").join(" ");
  });
}

export type DrainedPageItem = {
  pageId: string;
  url: string;
  title: string;
  visible: boolean;
  ev: Record<string, unknown>;
};

/** The watched container that the next click should follow. */
export type DynamicClickBinding = Pick<
  DynamicTarget,
  "containerSelector" | "keyAttribute" | "itemSelector"
> & {
  frameSelector?: string | null;
  matchMode?: DynamicTarget["matchMode"];
};

// Pure step-building from drained page events. The recorder follows the page the
// BROWSER reports as visible (source of truth) — not a heuristic from event order —
// so first new tab, second new tab and manual switches all follow correctly. A
// "Switch tab" step is recorded whenever the followed page changes, and background
// (non-visible) tab events are ignored while a visible tab is known.
export function processDrainedEvents(
  items: DrainedPageItem[],
  activePageId: string | null,
  tabNames: Record<string, string>,
  dynamicBinding?: DynamicClickBinding | null,
): { built: DraftStep[]; followedPageId: string | null; usedDynamic: boolean } {
  const sorted = [...items].sort((a, b) => Number(a.ev["ts"] ?? 0) - Number(b.ev["ts"] ?? 0));
  const visiblePageId = items.find((i) => i.visible)?.pageId ?? null;
  const built: DraftStep[] = [];
  let currentPageId = activePageId;
  let followedChanged = false;
  let usedDynamic = false;
  const pushSwitch = (pageId: string) => {
    const info = items.find((i) => i.pageId === pageId);
    const tabName =
      tabNames[pageId] ??
      (info?.title?.trim()
        ? info.title.trim().slice(0, 32)
        : `tab${Object.keys(tabNames).length + 1}`);
    built.push(
      newStep("tabSwitch", {
        value: tabName,
        label: `Switch tab → ${tabName}`,
        meta: { target: tabName, targetUrl: info?.url ?? "" },
      }),
    );
  };
  // 1) The browser's visible tab is where the user is — switch to it, but only
  // when that tab actually has events (user interacted there). This avoids a race
  // where ActivePageId was just updated via onPageIdChange (e.g. second new tab)
  // but the browser's visible flag hasn't flipped yet — switching back would be wrong.
  const hasVisibleEvents = visiblePageId ? items.some((i) => i.pageId === visiblePageId) : false;
  if (visiblePageId && visiblePageId !== activePageId && hasVisibleEvents) {
    pushSwitch(visiblePageId);
    currentPageId = visiblePageId;
    followedChanged = true;
  }
  // 2) Turn each event into a step, following the visible tab. Clicks are always
  // recorded immediately — no conflict prompt. "navigate" events are never
  // recorded: the click already drives the navigation at replay (including
  // SPA pushState moves), and a frozen navigate URL goes stale on dynamic
  // links while the click's locator still resolves. Capture no longer emits
  // navigates; this skips strays from pages running an older script or a
  // restored sessionStorage queue. Manual Navigate steps (Add-step picker)
  // are untouched — they never flow through here.
  for (const item of sorted) {
    const { pageId, ev } = item;
    if (pageId !== currentPageId) {
      // No visible-tab signal (window hidden) → fall back to event order; otherwise
      // only follow the event's page when it IS the visible one (probe race).
      if (visiblePageId && pageId !== visiblePageId) continue;
      pushSwitch(pageId);
      currentPageId = pageId;
      followedChanged = true;
    }
    const kind = String(ev["kind"] ?? "");
    const selector = (ev["selector"] as string | null) ?? null;
    const tag = (ev["tag"] as string | null) ?? null;
    const role = (ev["role"] as string | null) ?? null;
    const textVal = (ev["text"] as string | null) ?? null;
    const pageUrl = (ev["pageUrl"] as string | null) ?? null;
    const value = (ev["value"] as string | null) ?? null;
    const key = (ev["key"] as string | null) ?? null;
    const href = (ev["href"] as string | null) ?? null;
    let step: DraftStep | null = null;
    if (kind === "click") {
      const linkTarget = (ev["target"] as string | null) ?? null;
      const modifiers = (ev["modifiers"] as string | null) ?? null;
      step = newStep("click", {
        selector,
        tag,
        role,
        text: textVal,
        pageUrl,
        label: tag === "a" ? "Click link" : undefined,
        meta: {
          ...(href ? { href } : {}),
          ...(linkTarget ? { target: linkTarget } : {}),
          ...(modifiers ? { modifiers } : {}),
        },
      });
      if (dynamicBinding && !usedDynamic) {
        step.dynamic = {
          containerSelector: dynamicBinding.containerSelector,
          itemSelector: dynamicBinding.itemSelector ?? null,
          keyAttribute: dynamicBinding.keyAttribute,
          value: "{{event_key}}",
          matchMode:
            dynamicBinding.matchMode ??
            (dynamicBinding.keyAttribute === "text" ? "text" : "attribute"),
        };
        if (dynamicBinding.frameSelector) step.frameSelector = dynamicBinding.frameSelector;
        usedDynamic = true;
      }
    } else if (kind === "doubleClick") {
      step = newStep("doubleClick", { selector, tag, role, text: textVal, pageUrl });
    } else if (kind === "fill")
      step = newStep("fill", { selector, tag, role, text: textVal, value, pageUrl });
    else if (kind === "select") step = newStep("select", { selector, tag, value, pageUrl });
    else if (kind === "press") step = newStep("press", { selector, tag, key, pageUrl, value: key });
    else if (kind === "scroll") step = newStep("scroll", { value, pageUrl });
    // "navigate" captured events are dropped (see above) — never a step.
    if (!step) continue;
    // Semantic-first: prefer a role/name or text locator over the strict
    // recorded CSS path. Only high-confidence signals qualify (explicit
    // accessible names; short link/button text) — anything else keeps plain
    // CSS so replay never gets worse than before. The structured locator is
    // what replay tries first; the CSS selector stays as the record.
    if (!step.locator) {
      const semantic = semanticLocator({
        tag,
        role,
        name: (ev["name"] as string | null) ?? null,
        text: textVal,
        testId: (ev["testId"] as string | null) ?? null,
        placeholder: (ev["placeholder"] as string | null) ?? null,
      });
      if (semantic) step.locator = semantic;
    }
    built.push(step);
  }
  return { built, followedPageId: followedChanged ? currentPageId : null, usedDynamic };
}

/** Short badge for steps with non-default resilience ("optional", "strict",
 * "no AI", "settles"). Default steps show nothing — quiet by default. Pure
 * (no UI) so it is unit-testable. */
export function resilienceBadge(step: Pick<DraftStep, "resilience">): string | null {
  const r = step.resilience;
  if (!r) return null;
  if (r.skipIfMissing) return "optional";
  if (r.onStuck === "stop") return "strict";
  if (r.onStuck === "noAi") return "no AI";
  if ((r.settleBeforeMs ?? 0) > 0) return "settles";
  return null;
}

/**
 * Human-readable target for a step: the structured (semantic) locator when
 * the step has one — role "name", "quoted text", test ids, placeholders —
 * falling back to the recorded CSS selector. Pure (no UI) so it is
 * unit-testable.
 */
export function formatLocator(step: {
  locator?: Locator | null;
  selector?: string | null;
}): string {
  const loc = step.locator;
  if (loc) {
    switch (loc.type) {
      case "role":
        return loc.name ? `${loc.role} "${loc.name}"` : loc.role;
      case "text":
        return `"${loc.text}"`;
      case "testId":
        return `test id ${loc.id}`;
      case "placeholder":
        return `field "${loc.text}"`;
      case "label":
        return `label "${loc.text}"`;
      case "xpath":
        return loc.expression;
      case "css":
        return loc.selector;
    }
  }
  return step.selector ?? "element";
}

/** One-line summary of where AI (or a resilience option, or a restart)
 * stepped in during a replay — appended to result toasts so help never goes
 * unnoticed. Pure (no UI) so it is unit-testable. */
export function assistSummary(result: {
  aiFixes?: Array<{ kind: string }> | null;
  restarts?: number | null;
}): string {
  const fixes = result.aiFixes ?? [];
  const repaired = fixes.filter((f) => f.kind === "repaired").length;
  const skipped = fixes.filter((f) => f.kind === "skipped").length;
  const parts: string[] = [];
  if (repaired) parts.push(`AI fixed ${repaired} step${repaired === 1 ? "" : "s"}`);
  if (skipped) parts.push(`skipped ${skipped} optional step${skipped === 1 ? "" : "s"}`);
  const restarts = result.restarts ?? 0;
  if (restarts > 0) parts.push(`restarted ${restarts}×`);
  return parts.length ? ` (${parts.join("; ")})` : "";
}
