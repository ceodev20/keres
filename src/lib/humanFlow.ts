import type { HumanStep, HumanStepKind } from "../types";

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
  ai: "AI generate",
  read: "Read file",
  write: "Write file",
  setVariable: "Set variable",
  restart: "Restart",
};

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
    const names = inner.split(",").map((s) => s.trim()).filter(Boolean);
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
    const tabName = tabNames[pageId] ?? (info?.title?.trim() ? info.title.trim().slice(0, 32) : `tab${Object.keys(tabNames).length + 1}`);
    built.push(newStep("tabSwitch", { value: tabName, label: `Switch tab → ${tabName}`, meta: { target: tabName, targetUrl: info?.url ?? "" } }));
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
      if (href) { lastClickHref = href; lastClickTs = ts; }
      lastAnyClickTs = ts;
      step = newStep("click", { selector, tag, role, text: textVal, pageUrl, meta: href ? { href } : {} });
    } else if (kind === "doubleClick") {
      lastAnyClickTs = ts;
      step = newStep("doubleClick", { selector, tag, role, text: textVal, pageUrl });
    } else if (kind === "fill") step = newStep("fill", { selector, tag, role, text: textVal, value, pageUrl });
    else if (kind === "select") step = newStep("select", { selector, tag, value, pageUrl });
    else if (kind === "press") step = newStep("press", { selector, tag, key, pageUrl, value: key });
    else if (kind === "scroll") step = newStep("scroll", { value, pageUrl });
    else if (kind === "navigate" && url) {
      const norm = (u: string) => u.split("#")[0].split("?")[0];
      const hrefFollows = lastClickHref && lastClickTs != null && Math.abs(ts - lastClickTs) < 1500 && (norm(url) === norm(lastClickHref) || url === lastClickHref);
      const anyClickFollows = lastAnyClickTs != null && Math.abs(ts - lastAnyClickTs) < 2500;
      const followsClick = hrefFollows || anyClickFollows;
      if (!followsClick) step = newStep("navigate", { url, pageUrl: url });
    }
    if (!step) continue;
    built.push(step);
  }
  return { built, followedPageId: followedChanged ? currentPageId : null };
}
