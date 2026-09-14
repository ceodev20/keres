import type { HumanStep, HumanStepKind, Locator } from "../types";

export type DraftStep = Omit<HumanStep, "seq"> & { seq: number };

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
  if: "If",
  tabOpen: "New tab",
  tabSwitch: "Switch tab",
  tabClose: "Close tab",
  clipboardCopy: "Copy",
  clipboardPaste: "Paste",
  upload: "Upload",
  screenshot: "Screenshot",
  ai: "AI decides",
  read: "Read file",
  write: "Write file",
  setVariable: "Set variable",
  restart: "Restart",
  loop: "Repeat",
  loopEnd: "End repeat",
};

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

// Pure step-building from drained page events. The recorder follows the page the
// BROWSER reports as visible (source of truth) — not a heuristic from event order —
// so first new tab, second new tab and manual switches all follow correctly. A
// "Switch tab" step is recorded whenever the followed page changes, and background
// (non-visible) tab events are ignored while a visible tab is known.
export function processDrainedEvents(
  items: DrainedPageItem[],
  activePageId: string | null,
  tabNames: Record<string, string>,
): { built: DraftStep[]; followedPageId: string | null } {
  const sorted = [...items].sort((a, b) => Number(a.ev["ts"] ?? 0) - Number(b.ev["ts"] ?? 0));
  const visiblePageId = items.find((i) => i.visible)?.pageId ?? null;
  const built: DraftStep[] = [];
  let currentPageId = activePageId;
  let followedChanged = false;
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
  let lastClickHref: string | null = null;
  let lastClickTs: number | null = null;
  let lastAnyClickTs: number | null = null;
  // 2) Turn each event into a step, following the visible tab. Clicks are always
  // recorded immediately — no conflict prompt. A navigate that follows any click
  // within the window is dropped because the click already drives the navigation;
  // for anchor clicks we also require URL match, but for SPA/pushState navigates
  // (buttons that call history.pushState) there is no href so any navigate within
  // 2.5 s after a click is treated as its side-effect. Manual navigates outside
  // the window are preserved.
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
    const url = (ev["url"] as string | null) ?? null;
    const key = (ev["key"] as string | null) ?? null;
    const href = (ev["href"] as string | null) ?? null;
    const ts = typeof ev["ts"] === "number" ? (ev["ts"] as number) : Date.now();
    let step: DraftStep | null = null;
    if (kind === "click") {
      if (href) {
        lastClickHref = href;
        lastClickTs = ts;
      }
      lastAnyClickTs = ts;
      step = newStep("click", {
        selector,
        tag,
        role,
        text: textVal,
        pageUrl,
        meta: href ? { href } : {},
      });
    } else if (kind === "doubleClick") {
      lastAnyClickTs = ts;
      step = newStep("doubleClick", { selector, tag, role, text: textVal, pageUrl });
    } else if (kind === "fill")
      step = newStep("fill", { selector, tag, role, text: textVal, value, pageUrl });
    else if (kind === "select") step = newStep("select", { selector, tag, value, pageUrl });
    else if (kind === "press") step = newStep("press", { selector, tag, key, pageUrl, value: key });
    else if (kind === "scroll") step = newStep("scroll", { value, pageUrl });
    else if (kind === "navigate" && url) {
      const norm = (u: string) => u.split("#")[0].split("?")[0];
      const hrefFollows =
        lastClickHref &&
        lastClickTs != null &&
        Math.abs(ts - lastClickTs) < 1500 &&
        (norm(url) === norm(lastClickHref) || url === lastClickHref);
      const anyClickFollows = lastAnyClickTs != null && Math.abs(ts - lastAnyClickTs) < 2500;
      const followsClick = hrefFollows || anyClickFollows;
      if (!followsClick) step = newStep("navigate", { url, pageUrl: url });
    }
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
  return { built, followedPageId: followedChanged ? currentPageId : null };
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
