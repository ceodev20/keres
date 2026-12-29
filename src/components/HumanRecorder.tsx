import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  AppWindow,
  Bot,
  Clock,
  Copy,
  Download,
  Eye,
  FolderOpen,
  GripVertical,
  Bell,
  Layers,
  Loader2,
  MousePointer2,
  Pause,
  Pencil,
  Play,
  Globe,
  Plus,
  Repeat,
  RotateCcw,
  Save,
  ScrollText,
  Sparkles,
  Square,
  Trash2,
  Wrench,
  type LucideIcon,
} from "lucide-react";

import { Button, Card, ConfirmDialog, Input, Modal, toast } from "./ui";
import { ModelPicker } from "./ModelPicker";
import { logInfo, logError } from "../services/logger";
import { writeBytesFile } from "../services/files";
import { runAutomation, runAutomationSoon } from "../services/automation";
import {
  activatePage,
  closePage,
  createPage,
  listPages,
  subscribeSessionEvents,
} from "../services/session";
import {
  adoptReplayFinalPage,
  aiClean,
  filePreview,
  getCaptureScript,
  getClearCaptureScript,
  getDrainScript,
  getPauseScript,
  getResumeScript,
  liveTabs as fetchLiveTabs,
  overlayStateScript,
  mappedFilePreview,
  readClipboardText,
  REPLAY_STOPPED_MESSAGE,
  resolveUploadPath,
  saveExtractFile,
  stageUploadFile,
  writeClipboardText,
} from "../services/humanRecording";
import type { LiveTab } from "../services/humanRecording";
import type { MappedPreview } from "../services/humanRecording";
import { FileKindIcon } from "./FileKindIcon";
import {
  ScriptStepEditor,
  type ScriptFragment,
  type ScriptStepEditorHandle,
} from "./ScriptStepEditor";
import { ReplayProgressLog } from "./ReplayProgressLog";
import { StepRouterDialog } from "./StepRouterDialog";
import { AlertStepDialog } from "./AlertStepDialog";
import { WorkspaceFilePicker } from "./WorkspaceFilePicker";
import { providerStatus as fetchProviderStatus } from "../services/agent";
import { testAlert } from "../services/alert";
import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";
import {
  authorPlan,
  previewDetails,
  previewSummary,
  previewToSteps,
  previewVariables,
  refinePlan,
} from "../services/stepAuthoring";
import type { AuthoringPreview, AuthoringRequest, AuthoringTurn } from "../services/stepAuthoring";
import {
  pickContainer,
  pickElement,
  type PickedContainer,
  type PickedElement,
} from "../services/pagePicker";
import { WatchAreaDialog } from "./WatchAreaDialog";
import {
  ADD_PICKER_KINDS,
  ADVANCED_TOOL_KINDS,
  KIND_LABEL,
  LOGIC_PICKER_KINDS,
  STANDARD_TOOL_KINDS,
  assistSummary,
  collectStepVariables,
  evaluateFailure,
  formatLocator,
  isPrivilegedPage,
  newStep,
  normalizeStepsForIpc,
  parseEvaluateData,
  pickerBus,
  processDrainedEvents,
  repeatWrapCheck,
  resilienceBadge,
  resolveVars,
  semanticLocator,
  soon,
  splitCsvLine,
  splitVarToken,
  suggestVarName,
  type AttachIssue,
  type DrainedPageItem,
  type DraftStep,
} from "../lib/humanFlow";
import type {
  ActionResult,
  AdapterStatus,
  AutomationOperation,
  DeliveryChannel,
  ElementTarget,
  HumanCondition,
  HumanRecording,
  HumanStepKind,
  Locator,
  OnStuck,
  PageModel,
} from "../types";

const KIND_ICON: Record<HumanStepKind, LucideIcon> = {
  navigate: Eye,
  click: MousePointer2,
  doubleClick: MousePointer2,
  fill: Eye,
  type: Eye,
  press: Eye,
  select: Eye,
  scroll: Eye,
  hover: Eye,
  extract: Copy,
  wait: Clock,
  if: Eye,
  tabOpen: Eye,
  tabSwitch: Eye,
  tabClose: Eye,
  clipboardCopy: Copy,
  clipboardPaste: Copy,
  upload: Eye,
  screenshot: Eye,
  ai: Sparkles,
  app: AppWindow,
  read: Eye,
  write: Save,
  delete: Trash2,
  setVariable: Save,
  restart: RotateCcw,
  loop: Repeat,
  loopEnd: Square,
  transform: Wrench,
  script: ScrollText,
  runRecording: Layers,
  notify: Bell,
  http: Globe,
};

/** One-line preview for the step list — newlines become ⏎, long text cuts. */
function oneLine(raw: string, max = 60): string {
  const flat = raw.replace(/\s*\n\s*/g, " ⏎ ").trim();
  return flat.length > max ? `${flat.slice(0, max)}…` : flat;
}

function toDisplayValue(step: DraftStep): string {
  if (step.dynamic) {
    return "Follow each new item in the watched area";
  }
  if ((step.kind === "extract" || step.kind === "read") && step.variable) {
    const scope = step.meta["scope"] || step.meta["source"] || "";
    if (step.kind === "read" && step.meta["source"] === "file") {
      return `File ${step.meta["fileName"] ?? step.meta["filePath"] ?? "file"} -> saves "${step.variable}" [${step.meta["mode"] ?? "whole"}]`;
    }
    // Whole-page HTML is the page-source bridge scripts parse.
    if (step.kind === "extract" && scope === "page" && step.attribute === "html") {
      return `Saves page HTML -> "${step.variable}"`;
    }
    const from = step.locator ? formatLocator(step) : scope === "whole" ? "whole page" : "page";
    return `Saves "${step.variable}" from ${from}`;
  }
  if (step.kind === "ai" && step.variable)
    return `AI step ${step.variable}: ${(step.value ?? "").slice(0, 60)}`;
  if (step.kind === "write")
    return `${step.meta["path"] ?? step.value ?? "file"} (${step.meta["format"] ?? "txt"}) [${step.meta["writeMode"] ?? "write"}]`;
  if (step.kind === "screenshot")
    return `Screenshot ${step.meta["mode"] ?? "viewport"} - ${step.meta["fileName"] ?? "auto-named"} (${step.meta["format"] ?? "png"})`;
  if (step.kind === "delete") {
    const base = step.meta["fileName"] ?? step.meta["filePath"] ?? "file";
    const mode = step.meta["mode"] ?? "whole";
    if (mode === "first") return `Delete first line of ${base}`;
    if (mode === "last") return `Delete last line of ${base}`;
    if (mode === "nth") return `Delete line ${step.meta["line"] ?? "?"} of ${base}`;
    return `Delete ${base}`;
  }
  if (step.kind === "clipboardCopy") {
    const saved =
      step.meta["copySource"] === "selection" && (step.meta["copyText"] ?? "").trim() !== "";
    const what =
      step.meta["copySource"] === "selection"
        ? saved
          ? "saved highlight"
          : "highlighted text"
        : step.meta["copySource"] === "page"
          ? "page"
          : "picked text";
    const extra = step.variable ? ` -> "${step.variable}"` : "";
    return `Copy ${what}${extra}`;
  }
  if (step.kind === "clipboardPaste") {
    const dest = step.meta["pasteDest"] ?? "focused";
    if (dest === "variable") return `Paste clipboard -> "${step.variable ?? "var"}"`;
    if (dest === "element") return "Paste clipboard into picked field";
    return "Paste clipboard into focused field";
  }
  if (step.kind === "read" && !step.selector)
    return `Read whole page -> saves "${step.variable ?? ""}"`;
  if (step.kind === "fill" || step.kind === "type")
    return `${formatLocator(step)} = ${oneLine(step.value ?? "")}`;
  if (step.kind === "click") return formatLocator(step);
  if (step.kind === "navigate") return step.url ?? "";
  if (step.kind === "script")
    return step.variable
      ? `Script -> "${step.variable}"${step.script?.verifiedOutputHash ? " (verified)" : " (unverified)"}`
      : "Script (no result variable)";
  if (step.kind === "runRecording")
    return `Run “${step.runRecording?.recordingName ?? step.meta["recordingName"] ?? "saved flow"}”`;
  if (step.kind === "wait") {
    const ms = Number(step.value ?? step.meta["ms"] ?? "1500");
    const sec = (ms / 1000).toFixed(ms % 1000 === 0 ? 0 : 2);
    return `${sec}s (${ms}ms)`;
  }
  if (step.kind === "if" && step.condition) {
    try {
      const branches = JSON.parse(step.meta["branches"] ?? "") as unknown;
      if (Array.isArray(branches) && branches.length > 1) {
        const otherwise = ((): boolean => {
          try {
            const els = JSON.parse(step.meta["elseActions"] ?? "[]") as unknown;
            return Array.isArray(els) && els.length > 0;
          } catch {
            return false;
          }
        })();
        return `Conditions: ${branches.length} checks${otherwise ? " + otherwise" : ""}`;
      }
    } catch {
      /* legacy single check below */
    }
    return `If ${step.condition.expected} (${step.condition.operator})`;
  }
  if (step.kind === "press") return step.key ?? step.value ?? "";
  if (step.kind === "tabOpen") return `${step.url ?? ""} [${step.meta["tag"] ?? step.value ?? ""}]`;
  if (step.kind === "tabSwitch" || step.kind === "tabClose")
    return step.value ?? step.meta["target"] ?? "";
  if (step.kind === "setVariable" && step.variable)
    return `Set "${step.variable}" = ${oneLine(step.value ?? "")}`;
  if (step.kind === "restart") return "Restart from step 1 (closes tabs opened by this run)";
  if (step.kind === "loop") {
    if (step.meta?.["loopMode"] === "rows") {
      const base = (step.meta?.["filePath"] ?? "").split(/[/\\]/).pop() || "file";
      return `Repeat each row in ${base}`;
    }
    if (step.condition)
      return `Repeat while ${step.condition.expected || "condition"} (${step.condition.operator})`;
    return `Repeat ${step.meta?.["times"] ?? "?"}×`;
  }
  if (step.kind === "loopEnd") return "End repeat";
  return (
    step.value ?? (step.locator || step.selector ? formatLocator(step) : null) ?? step.url ?? ""
  );
}

/** Step-row / sheet target line: semantic locator first ("button "Go"",
 * "field "Search""), recorded CSS path kept as the hover tooltip. */
function TargetLine({
  step,
}: {
  step: { selector?: string | null; locator?: Locator | null; frameSelector?: string | null };
}) {
  return (
    <>
      <p className="truncate font-mono text-[11px] text-muted" title={step.selector ?? undefined}>
        {formatLocator(step)}
      </p>
      {step.frameSelector ? (
        <p
          className="truncate font-mono text-[11px] text-brand-600 dark:text-brand-300"
          title={`Inside iframe: ${step.frameSelector}`}
        >
          in iframe: {step.frameSelector}
        </p>
      ) : null}
    </>
  );
}

/** One named column/key -> variable row in the write sheet (stable id keeps focus while renaming). */
type MapRow = { id: string; name: string; variable: string };

/**
 * One check inside a Conditions step: what to look at, how to compare, and
 * the actions that run when this check is the first match. "Otherwise"
 * actions live separately on the sheet (not in a branch).
 */
type CondBranch = {
  id: string;
  source: HumanCondition["source"];
  selector: string;
  pick: PickResult | null;
  /** Recorded iframe of the picked check element (replay reads inside it). */
  frame: string;
  /** WHICH variable to check (source === "variable"). */
  checkVar: string;
  operator: HumanCondition["operator"];
  expected: string;
  expectedVar: string;
  actions: DraftStep[];
};

/** Manual-pick result: semantic reading first, CSS path underneath. */
function PickTarget({ pick }: { pick: PickResult }) {
  const semantic = semanticLocator(pick);
  return (
    <>
      <p className="text-xs font-medium text-text">
        {semantic
          ? formatLocator({ locator: semantic })
          : `${pick.tag} — "${pick.text.slice(0, 60)}"`}
      </p>
      <p className="truncate font-mono text-[11px] text-muted" title={pick.selector}>
        {pick.selector}
      </p>
      {pick.frameSelector ? (
        <p
          className="truncate font-mono text-[11px] text-brand-600 dark:text-brand-300"
          title={`Inside iframe: ${pick.frameSelector}`}
        >
          in iframe: {pick.frameSelector}
        </p>
      ) : null}
    </>
  );
}

const PICKER_ENTER = `(() => {
  if (window.__keresPickActive) return "already picking";
  window.__keresPickActive = true;
  window.__keresPickResult = null;
  window.__keresPickDocs = [];
  function cssPathInRoot(el, root) {
    var parts = []; var cur = el; var depth = 0;
    while (cur && cur.nodeType === 1 && cur !== root && depth < 8) {
      var sel = cur.tagName.toLowerCase();
      var scope = null;
      try { scope = cur.getRootNode ? cur.getRootNode() : null; } catch (_) {}
      if (cur.id && scope && scope.querySelectorAll) {
        var idSel = "#" + CSS.escape(cur.id);
        try { if (scope.querySelectorAll(idSel).length === 1) { parts.unshift(idSel); break; } } catch (_) {}
      }
      if (cur.classList && cur.classList.length > 0) {
        var cls = Array.from(cur.classList).slice(0, 2).map(function(c) { return "." + CSS.escape(c); }).join("");
        sel += cls;
      }
      var parent = cur.parentElement;
      if (parent) {
        var siblings = Array.from(parent.children).filter(function(c) { return c.tagName === cur.tagName; });
        if (siblings.length > 1) { sel += ":nth-of-type(" + (siblings.indexOf(cur) + 1) + ")"; }
      }
      parts.unshift(sel); cur = cur.parentElement; depth++;
    }
    return parts.join(" > ");
  }
  // Shadow roots are separate selector scopes: host >>> inner lets replay
  // resolve the control the user actually picked instead of the custom-element
  // host that the retargeted event points at.
  function cssPathIn(el, root) {
    if (!el || el.nodeType !== 1) return null;
    var inner = cssPathInRoot(el, root);
    var scope = null;
    try { scope = el.getRootNode ? el.getRootNode() : null; } catch (_) {}
    if (scope && scope.host) {
      var outer = cssPathIn(scope.host, root);
      return (outer ? outer + " >>> " : "") + inner;
    }
    return inner || "html";
  }
  // Events crossing a shadow boundary are retargeted: the document listener
  // sees the custom-element host, not the inner textarea/button. composedPath()
  // gives the element the user actually touched.
  function realTarget(e) {
    try {
      var path = (e.composedPath && e.composedPath()) || [];
      for (var i = 0; i < path.length; i++) {
        if (path[i] && path[i].nodeType === 1) return path[i];
      }
    } catch (_) {}
    return e.target;
  }
  function iRole(el) {
    var t = el.tagName.toLowerCase();
    if (t === "button") return "button"; if (t === "a") return "link";
    if (t === "textarea") return "textbox"; if (t === "select") return "combobox";
    if (t === "img") return "img"; if (t === "label") return "label";
    if (t.charAt(0) === "h" && t.length === 2 && +t.charAt(1) >= 1 && +t.charAt(1) <= 6) return "heading";
    if (t === "input") {
      var ty = (el.getAttribute("type") || "").toLowerCase();
      if (ty === "checkbox") return "checkbox"; if (ty === "radio") return "radio";
      if (ty === "submit" || ty === "button" || ty === "image" || ty === "reset") return "button";
      return "textbox";
    }
    return null;
  }
  function aName(el, doc) {
    var v = el.getAttribute("aria-label"); if (v && v.trim()) return v.trim().slice(0, 80);
    try {
      if (el.id) {
        var scope = el.getRootNode ? el.getRootNode() : doc;
        var lab = (scope && scope.querySelector ? scope : doc).querySelector('label[for="' + String(el.id).replace(/"/g, "") + '"]');
        if (lab) { var lt = ((lab.innerText || lab.textContent) || "").trim(); if (lt) return lt.slice(0, 80); }
      }
    } catch (_) {}
    v = el.getAttribute("name"); if (v && v.trim()) return v.trim().slice(0, 80);
    v = el.getAttribute("placeholder"); if (v && v.trim()) return v.trim().slice(0, 80);
    v = el.getAttribute("alt"); if (v && v.trim()) return v.trim().slice(0, 80);
    var tag = el.tagName.toLowerCase(), ty2 = (el.getAttribute("type") || "").toLowerCase();
    if ((tag === "input" && (ty2 === "submit" || ty2 === "button" || ty2 === "reset")) || (tag === "button" && !(((el.innerText || el.textContent) || "").trim()))) {
      var vv = (el.value || "").trim(); if (vv) return vv.slice(0, 80);
    }
    v = el.getAttribute("title"); if (v && v.trim()) return v.trim().slice(0, 80);
    return null;
  }
  function sweep() {
    try {
      var docs = window.__keresPickDocs || [];
      for (var i = 0; i < docs.length; i++) { try { docs[i](); } catch (_) {} }
      window.__keresPickDocs = [];
    } catch (_) {}
    try { if (window.__keresPickFrameTimer) clearInterval(window.__keresPickFrameTimer); } catch (_) {}
    window.__keresPickFrameTimer = null;
    window.__keresPickActive = false;
  }
  window.__keresPickCleanupAll = sweep;
  // Deep query: the picker must see iframes/elements rendered inside custom
  // elements, not only the light DOM.
  function deepAll(root, selector) {
    var out = [];
    try { out = Array.from(root.querySelectorAll(selector)); } catch (_) {}
    try {
      var all = Array.from(root.querySelectorAll("*"));
      for (var i = 0; i < all.length; i++) {
        if (all[i].shadowRoot) out = out.concat(deepAll(all[i].shadowRoot, selector));
      }
    } catch (_) {}
    return out;
  }
  function install(doc, frameSel, frameUrl) {
    var win;
    try { win = doc.defaultView; } catch (_) { return false; }
    if (!win || win.__keresPickInstalled) return false;
    win.__keresPickInstalled = true;
    var STYLE = "*{cursor:crosshair !important} [data-keres-pick-hover]{outline:2px solid #7c3aed !important; outline-offset:2px; background:rgba(124,58,237,0.12) !important}";
    // Shadow trees do not inherit document styles, so the hover outline has
    // to be installed into each root we touch.
    function injectStyle(scope) {
      try {
        if (!scope || !scope.querySelector) return;
        var owner = scope.ownerDocument || doc;
        var existing = scope.nodeType === 9
          ? (scope.getElementById ? scope.getElementById("__keres_pick_style") : null)
          : scope.querySelector("#__keres_pick_style");
        if (existing) return;
        var style = owner.createElement("style");
        style.id = "__keres_pick_style";
        style.textContent = STYLE;
        (scope.nodeType === 9 ? (scope.head || scope.documentElement) : scope).appendChild(style);
      } catch (_) {}
    }
    function removeStyles(scope) {
      try {
        var st = scope.nodeType === 9
          ? (scope.getElementById ? scope.getElementById("__keres_pick_style") : null)
          : scope.querySelector("#__keres_pick_style");
        if (st) st.remove();
        var all = scope.querySelectorAll ? Array.from(scope.querySelectorAll("*")) : [];
        for (var i = 0; i < all.length; i++) { if (all[i].shadowRoot) removeStyles(all[i].shadowRoot); }
      } catch (_) {}
    }
    injectStyle(doc);
    var last = null;
    function onMove(e) {
      var el = realTarget(e);
      if (!el || el.nodeType !== 1) el = el && el.parentElement;
      if (!el || el === doc.documentElement || el === doc.body) return;
      var scope = null;
      try { scope = el.getRootNode ? el.getRootNode() : null; } catch (_) {}
      if (scope && scope.host) injectStyle(scope);
      if (last && last !== el) { try { last.removeAttribute("data-keres-pick-hover"); } catch (_) {} }
      last = el;
      try { el.setAttribute("data-keres-pick-hover", "1"); } catch (_) {}
    }
    function cleanup() {
      try { doc.removeEventListener("mousemove", onMove, true); } catch (_) {}
      try { doc.removeEventListener("click", onClick, true); } catch (_) {}
      try { doc.removeEventListener("keydown", onKey, true); } catch (_) {}
      if (last) { try { last.removeAttribute("data-keres-pick-hover"); } catch (_) {} }
      removeStyles(doc);
      try { win.__keresPickInstalled = false; } catch (_) {}
    }
    function onClick(e) {
      try { e.preventDefault(); } catch (_) {}
      try { e.stopPropagation(); } catch (_) {}
      try { if (e.stopImmediatePropagation) e.stopImmediatePropagation(); } catch (_) {}
      var el = realTarget(e);
      if (!el || el.nodeType !== 1) el = el && el.parentElement;
      if (!el || el === doc.documentElement) return;
      var selector = cssPathIn(el, doc.documentElement);
      var text = ((el.innerText || el.textContent) || "").trim().slice(0, 300);
      var tag = el.tagName.toLowerCase();
      var href = el.tagName === "A" ? (el.href || el.getAttribute("href") || null) : null;
      var anchor = null;
      try { anchor = el.closest ? el.closest("a[href]") : null; } catch (_) {}
      var finalHref = href || (anchor ? (anchor.href || anchor.getAttribute("href") || null) : null);
      try {
        window.top.__keresPickResult = {
          selector: selector, tag: tag, text: text,
          role: el.getAttribute("role") || iRole(el), name: aName(el, doc),
          placeholder: el.getAttribute("placeholder") || null,
          testId: el.getAttribute("data-testid") || el.getAttribute("data-test-id") || null,
          href: finalHref, pageUrl: frameUrl || location.href, frameSelector: frameSel || null, pickedAt: Date.now()
        };
      } catch (_) { return; }
      try { cleanup(); } catch (_) {}
      try { if (window.top.__keresPickCleanupAll) window.top.__keresPickCleanupAll(); } catch (_) {}
    }
    function onKey(e) {
      if (e.key === "Escape" || e.key === "Esc") {
        try { window.top.__keresPickResult = { cancelled: true }; } catch (_) {}
        try { cleanup(); } catch (_) {}
        try { if (window.top.__keresPickCleanupAll) window.top.__keresPickCleanupAll(); } catch (_) {}
      }
    }
    try { doc.addEventListener("mousemove", onMove, true); } catch (_) {}
    try { doc.addEventListener("click", onClick, true); } catch (_) {}
    try { doc.addEventListener("keydown", onKey, true); } catch (_) {}
    try { window.__keresPickDocs.push(cleanup); } catch (_) {}
    return true;
  }
  install(document, null, null);
  function tryFrames() {
    try {
      var frames = deepAll(document, "iframe,frame");
      for (var i = 0; i < frames.length; i++) {
        try {
          var fdoc = frames[i].contentDocument;
          if (!fdoc || !fdoc.documentElement) continue;
          var fsel = cssPathIn(frames[i], document.documentElement);
          var furl = null;
          try { furl = fdoc.location ? fdoc.location.href : null; } catch (_) {}
          install(fdoc, fsel, furl);
        } catch (_) {}
      }
    } catch (_) {}
  }
  tryFrames();
  try {
    if (window.__keresPickFrameTimer) clearInterval(window.__keresPickFrameTimer);
    window.__keresPickFrameTimer = setInterval(function() {
      try { if (!window.__keresPickActive) { clearInterval(window.__keresPickFrameTimer); window.__keresPickFrameTimer = null; return; } } catch (_) {}
      tryFrames();
    }, 600);
  } catch (_) {}
  return "picking";
})();`;
const PICKER_POLL = `JSON.stringify(window.__keresPickResult || null)`;
const PICKER_CANCEL = `(() => { try { if (window.__keresPickCleanupAll) window.__keresPickCleanupAll(); } catch (_) {} window.__keresPickResult = { cancelled: true }; window.__keresPickActive = false; return "cancelled"; })()`;

/**
 * Inline shadow-piercing resolver for one-off live evaluate calls (driven by
 * the same `host >>> inner` selectors the picker/recorder now produce).
 */
const SHADOW_RESOLVE_JS = `function __keresResolve(scope, selector) { var nodes = [scope || document]; var parts = String(selector == null ? "" : selector).split(">>>"); for (var i = 0; i < parts.length; i++) { var part = parts[i].trim(); if (!part) continue; var next = []; for (var j = 0; j < nodes.length; j++) { var node = nodes[j]; if (!node) continue; var host = (i === 0) ? node : node.shadowRoot; if (!host) continue; try { next = next.concat(Array.from(host.querySelectorAll(part))); } catch (_) {} } nodes = next; if (!nodes.length) return []; } return nodes; } function __keresResolveEl(selector) { return __keresResolve(document, selector)[0] || null; }`;

type PickResult = {
  selector: string;
  tag: string;
  text: string;
  role?: string | null;
  name?: string | null;
  placeholder?: string | null;
  testId?: string | null;
  href?: string | null;
  pageUrl?: string;
  /** Top-document CSS of the iframe whose document holds the element. */
  frameSelector?: string | null;
  cancelled?: boolean;
};

async function pickOnPage(sessionId: string, pageId: string): Promise<PickResult | null> {
  pickerBus.active = true;
  try {
    try {
      await runAutomationSoon(sessionId, { type: "evaluate", pageId, script: PICKER_ENTER }, 15000);
    } catch {
      return null;
    }
    const deadline = Date.now() + 15000;
    while (Date.now() < deadline) {
      await new Promise((r) => setTimeout(r, 350));
      try {
        const res = await runAutomationSoon(
          sessionId,
          { type: "evaluate", pageId, script: PICKER_POLL },
          8000,
        );
        const raw = typeof res.data === "string" ? res.data : JSON.stringify(res.data ?? "null");
        let parsed: PickResult | null = null;
        try {
          const outer = JSON.parse(raw);
          const inner = typeof outer === "string" ? JSON.parse(outer) : outer;
          parsed = inner as PickResult | null;
        } catch {
          /* ignore */
        }
        if (parsed && (parsed.selector || parsed.cancelled)) {
          if (parsed.cancelled) return null;
          return parsed;
        }
      } catch {
        /* poll failed */
      }
    }
    try {
      await runAutomationSoon(sessionId, { type: "evaluate", pageId, script: PICKER_CANCEL }, 5000);
    } catch {
      /* ignore */
    }
    return null;
  } finally {
    pickerBus.active = false;
  }
}

export function VariableSelect({
  value,
  onChange,
  variables,
  placeholder,
  allowCreate = true,
}: {
  value: string;
  onChange: (v: string) => void;
  variables: string[];
  placeholder?: string;
  allowCreate?: boolean;
}) {
  const [isNew, setIsNew] = useState(false);
  const [newName, setNewName] = useState("");
  if (isNew) {
    return (
      <div className="flex gap-2">
        <Input
          placeholder={placeholder ?? "New variable name"}
          value={newName}
          onChange={(e) => setNewName(e.target.value.replace(/[^A-Za-z0-9_]/g, ""))}
          className="flex-1"
        />
        <Button
          size="sm"
          variant="primary"
          onClick={() => {
            if (newName.trim()) {
              onChange(newName.trim());
              setIsNew(false);
              setNewName("");
            }
          }}
        >
          Use
        </Button>
        <Button size="sm" variant="ghost" onClick={() => setIsNew(false)}>
          Cancel
        </Button>
      </div>
    );
  }
  // A freshly created name is not in `variables` yet (it only lists
  // saved steps) — still show it as the selected option so the field
  // visibly updates instead of falling back to the placeholder.
  const showCurrent = value.trim() !== "" && !variables.includes(value.trim());
  return (
    <div className="flex gap-2">
      <select
        value={value}
        onChange={(e) => {
          if (e.target.value === "__new__") setIsNew(true);
          else onChange(e.target.value);
        }}
        className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
      >
        <option value="">{placeholder ?? "Choose a saved value…"}</option>
        {showCurrent ? <option value={value}>{value.trim()}</option> : null}
        {variables.map((v) => (
          <option key={v} value={v}>
            {v}
          </option>
        ))}
        {allowCreate ? <option value="__new__">+ Create new…</option> : null}
      </select>
    </div>
  );
}

/**
 * Shared "fill this value" helper for every recorder field that takes a
 * value: insert a saved value as a {{token}} — including the live
 * {{clipboard}} token, so pasting from the keyboard stays one step away.
 * Always rendered (clipboard works with zero saved values), so nobody has
 * to create a variable just to discover it.
 */
export function ValueAssist({
  variables,
  onInsertVar,
}: {
  variables: string[];
  onInsertVar: (token: string) => void;
}) {
  const [pick, setPick] = useState("");
  return (
    <select
      value={pick}
      onChange={(e) => {
        if (e.target.value) {
          onInsertVar(e.target.value);
          setPick("");
        }
      }}
      className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
      aria-label="Insert a saved value"
    >
      <option value="">Insert a saved value…</option>
      {variables.map((v) => (
        <option key={v} value={v}>{`{{${v}}}`}</option>
      ))}
      <option value="clipboard">{"{{clipboard}} (live at replay)"}</option>
    </select>
  );
}

export interface HumanRecorderHandle {
  start: () => void;
  stop: () => void;
  pause: () => void;
}

type HumanRecorderProps = {
  profileId: string;
  sessionId: string | null;
  pageId: string | null;
  onSaved: () => void;
  onClose: () => void;
  /** Called once when capture stops from the pill or an imperative stop. */
  onStopped?: () => void;
  /** Capture engine without the recorder chrome; Task Studio provides the shell. */
  captureOnly?: boolean;
  /** Start capture when the session/page is ready (captureOnly). */
  autoStart?: boolean;
  /** External agent-owned capture: the pill is shown but DOM events are not
   * recorded (MCP operations are the single source of truth). */
  suppressCapture?: boolean;
  /** Called when the user pauses/resumes an external (agent-driven) capture. */
  onPauseChange?: (paused: boolean) => void;
};

export const HumanRecorder = forwardRef<HumanRecorderHandle, HumanRecorderProps>(
  function HumanRecorder(
    {
      profileId,
      sessionId,
      pageId,
      onSaved,
      onClose,
      onStopped,
      captureOnly = false,
      autoStart = false,
      suppressCapture = false,
      onPauseChange,
    },
    ref,
  ) {
    const draft = useHumanRecorderDraft();
    const steps = draft.steps;
    const name = draft.name;
    const setName = draft.setName;
    const addStepRaw = draft.addStep;
    const removeStep = draft.removeStep;
    const [isRecording, setIsRecording] = useState(false);
    const [isPaused, setIsPaused] = useState(false);
    void 0;
    const [showLogic, setShowLogic] = useState(false);
    const [showExport, setShowExport] = useState(false);
    const [showAdd, setShowAdd] = useState(false);
    const [showAgent, setShowAgent] = useState(false);
    const [showRouter, setShowRouter] = useState(false);
    const [showAlert, setShowAlert] = useState(false);
    const [pillWatchArea, setPillWatchArea] = useState<PickedContainer | null>(null);
    const [showAi, setShowAi] = useState(false);
    const [showExtract, setShowExtract] = useState(false);
    /** Any editor sheet pauses capture draining so inserted AI/Smart steps keep
     * their exact place in the timeline; page events queue and land after. */
    const sheetOpen =
      showLogic ||
      showExport ||
      showAdd ||
      showAgent ||
      showAi ||
      showExtract ||
      showRouter ||
      showAlert ||
      pillWatchArea !== null;
    const pollRef = useRef<number | null>(null);
    const overlaySeenRef = useRef<Set<string>>(new Set());
    const eventsSeenRef = useRef<Set<string>>(new Set());
    const watchAreaRef = useRef<(() => Promise<void>) | null>(null);
    const [activePageIdState, setActivePageIdState] = useState<string | null>(
      draft.activePageId ?? pageId,
    );
    const setActivePageId = useCallback(
      (id: string | null) => {
        setActivePageIdState(id);
        draft.setActivePageId(id);
      },
      [draft],
    );
    // keep in sync when draft value hydrated from storage or when prop seeds first time
    useEffect(() => {
      if (draft.activePageId) setActivePageIdState(draft.activePageId);
      else if (pageId && !draft.activePageId && !activePageIdState) {
        setActivePageIdState(pageId);
        draft.setActivePageId(pageId);
      }
    }, [pageId, draft.activePageId]); // eslint-disable-line react-hooks/exhaustive-deps
    const activePageId = activePageIdState;
    // Working-tab picker: every drivable open tab, most-recently-active
    // first. Switching here moves the recorder's working page (and shows it
    // in the browser) WITHOUT adding a step — recorded tab-switch steps stay
    // reserved for flows that must change tabs at replay.
    const [workingTabs, setWorkingTabs] = useState<LiveTab[]>([]);
    useEffect(() => {
      if (!sessionId) {
        setWorkingTabs([]);
        return;
      }
      let cancelled = false;
      let polling = false;
      const poll = async () => {
        // No stacking: a wedged tab list must delay the next poll, not pile
        // dead invokes behind it.
        if (polling) return;
        polling = true;
        try {
          const tabs = await soon(fetchLiveTabs(sessionId), 15000, "tab list");
          liveTabsFailRef.current = 0;
          if (!cancelled) setWorkingTabs(tabs);
        } catch {
          // Transient browser hiccup: keep the last-known tabs so the dropdown
          // doesn't flicker empty. Only clear after sustained failure — a truly
          // dead session stays empty, a blip never shows.
          liveTabsFailRef.current += 1;
          if (!cancelled && liveTabsFailRef.current >= 3) setWorkingTabs([]);
        } finally {
          polling = false;
        }
      };
      void poll();
      const id = window.setInterval(() => void poll(), 2500);
      return () => {
        cancelled = true;
        window.clearInterval(id);
      };
    }, [sessionId]);
    const switchWorkingTab = useCallback(
      async (nextPageId: string) => {
        if (!sessionId || !nextPageId || nextPageId === activePageId) return;
        // Dropdown-initiated: stamp it so the visible-follow can't yank the tab
        // back while the browser's visible flag catches up, and pre-seed the
        // streak on the chosen tab.
        manualSwitchAtRef.current = Date.now();
        visibleStreakRef.current = { pageId: nextPageId, count: 2 };
        setActivePageId(nextPageId);
        const known = draft.tabNames[nextPageId];
        const live = workingTabs.find((tab) => tab.pageId === nextPageId) ?? null;
        const title = live?.title?.trim() ? live.title.trim().slice(0, 24) : null;
        if (!known) draft.registerTab(nextPageId, title);
        try {
          await soon(activatePage(sessionId, nextPageId), 15000, "show tab");
        } catch {
          /* working page still moves; the browser just didn't come forward */
        }
        toast("success", `Working on “${known ?? title ?? "tab"}” — no step added.`);
      },
      [sessionId, activePageId, setActivePageId, draft, workingTabs],
    );
    const composerReply = useCallback(
      async (payload: Record<string, unknown>) => {
        if (!sessionId) return;
        try {
          const pages = await listPages(sessionId);
          // Concatenate the JSON instead of interpolating it into a template
          // literal: picked text/HTML can contain backticks or ${...} and must
          // never break the injected script.
          const script =
            "(() => { try { if (window.__keresComposerUpdate) window.__keresComposerUpdate(" +
            JSON.stringify(payload) +
            '); } catch (_) {} return "ok"; })()';
          await Promise.all(
            pages.map((page) =>
              runAutomationSoon(
                sessionId,
                { type: "evaluate", pageId: page.pageId, script },
                5000,
              ).catch(() => undefined),
            ),
          );
        } catch {
          /* panel status is best-effort */
        }
      },
      [sessionId],
    );

    const alertReply = useCallback(
      async (payload: Record<string, unknown>) => {
        if (!sessionId) return;
        try {
          const pages = await listPages(sessionId);
          const script =
            "(() => { try { if (window.__keresAlertUpdate) window.__keresAlertUpdate(" +
            JSON.stringify(payload) +
            '); } catch (_) {} return "ok"; })()';
          await Promise.all(
            pages.map((page) =>
              runAutomationSoon(
                sessionId,
                { type: "evaluate", pageId: page.pageId, script },
                5000,
              ).catch(() => undefined),
            ),
          );
        } catch {
          /* alert status is best-effort */
        }
      },
      [sessionId],
    );

    const composerRequestFor = useCallback(
      (
        prompt: string,
        scope: "page" | "element" | "none",
        selector: string | null,
        target: PickedElement | null,
      ): AuthoringRequest => ({
        prompt,
        profileId: draftRef.current.profileId,
        sessionId,
        pageId: activePageId,
        variables: draftRef.current.varValues,
        scope,
        target:
          target ??
          (selector ? { selector, tag: "", text: "", role: null, name: null, href: null } : null),
        nextSeq: draftRef.current.steps.length + 1,
      }),
      [sessionId, activePageId],
    );

    const composeBrowserStep = useCallback(
      async (command: Record<string, unknown>) => {
        const prompt = String(command.prompt ?? "").trim();
        if (!prompt || !sessionId) return;
        const scope = String(command.scope ?? "page") as "page" | "element" | "none";
        const selector = String(command.selector ?? "").trim() || null;
        const rawTarget = command.targetSnapshot as Record<string, unknown> | null;
        const targetSelector = String(rawTarget?.selector ?? selector ?? "").trim();
        const target: PickedElement | null = targetSelector
          ? {
              selector: targetSelector,
              tag: String(rawTarget?.tag ?? ""),
              text: String(rawTarget?.text ?? ""),
              role: (rawTarget?.role as string | null | undefined) ?? null,
              name: (rawTarget?.name as string | null | undefined) ?? null,
              href: (rawTarget?.href as string | null | undefined) ?? null,
              html: (rawTarget?.html as string | undefined) ?? undefined,
              attrs: (rawTarget?.attrs as Record<string, string> | undefined) ?? undefined,
              pageUrl: (rawTarget?.pageUrl as string | undefined) ?? undefined,
            }
          : null;
        const requestId = String(command.id ?? `compose_${Date.now()}`);
        await composerReply({ status: "working", message: "Keres is trying this live..." });
        try {
          const request: AuthoringRequest = {
            ...composerRequestFor(prompt, selector ? "element" : scope, selector, target),
            forceJudgment: Boolean(command.aiEveryRun),
          };
          const result = await authorPlan(request);
          const chat: AuthoringTurn[] = [
            { role: "user", text: prompt },
            { role: "assistant", text: previewSummary(result) },
          ];
          composerRequestsRef.current.set(requestId, {
            request,
            preview: result,
            chat,
            history: [{ preview: result, chat }],
          });
          await composerReply({
            requestId,
            status: "ready",
            canAdd: true,
            canUndo: true,
            kind: result.kind,
            message: previewSummary(result),
            previewText: previewDetails(result),
            chat,
          });
        } catch (cause) {
          await composerReply({
            requestId,
            status: "error",
            message: cause instanceof Error ? cause.message : "Could not add the step.",
          });
        }
      },
      [sessionId, composerRequestFor, composerReply],
    );

    const refineBrowserStep = useCallback(
      async (command: Record<string, unknown>) => {
        const requestId = String(command.requestId ?? "");
        const message = String(command.message ?? "").trim();
        const stored = composerRequestsRef.current.get(requestId);
        if (!stored || !message) return;
        await composerReply({ requestId, status: "working", message: "Refining..." });
        try {
          const result = await refinePlan(stored.request, stored.preview, message);
          const chat: AuthoringTurn[] = [
            ...stored.chat,
            { role: "user", text: message },
            { role: "assistant", text: previewSummary(result) },
          ];
          const history = [
            ...(stored.history ?? [{ preview: stored.preview, chat: stored.chat }]),
            { preview: result, chat },
          ];
          composerRequestsRef.current.set(requestId, {
            request: stored.request,
            preview: result,
            chat,
            history,
          });
          await composerReply({
            requestId,
            status: "ready",
            canAdd: true,
            canUndo: true,
            kind: result.kind,
            message: "Refined. Review it, refine again, add, or undo.",
            previewText: previewDetails(result),
            chat,
          });
        } catch (cause) {
          await composerReply({
            requestId,
            status: "error",
            message: cause instanceof Error ? cause.message : "Could not refine the step.",
          });
        }
      },
      [composerReply],
    );

    const undoBrowserStep = useCallback(
      async (command: Record<string, unknown>) => {
        const requestId = String(command.requestId ?? "");
        if (!requestId) return;
        const stored = composerRequestsRef.current.get(requestId);
        if (!stored) return;
        const history = [...(stored.history ?? [{ preview: stored.preview, chat: stored.chat }])];
        history.pop();
        const previous = history[history.length - 1];
        if (!previous) {
          composerRequestsRef.current.delete(requestId);
          await composerReply({
            requestId,
            status: "idle",
            canAdd: false,
            canUndo: false,
            message: "Undid the last change.",
            chat: [],
          });
          return;
        }
        composerRequestsRef.current.set(requestId, {
          request: stored.request,
          preview: previous.preview,
          chat: previous.chat,
          history,
        });
        await composerReply({
          requestId,
          status: "ready",
          canAdd: true,
          canUndo: history.length > 0,
          kind: previous.preview.kind,
          message: "Went back to the previous preview.",
          previewText: previewDetails(previous.preview),
          chat: previous.chat,
        });
      },
      [composerReply],
    );

    const pickBrowserStep = useCallback(
      async (command: Record<string, unknown>) => {
        const requestId = String(command.id ?? `pick_${Date.now()}`);
        if (!sessionId || !activePageId) {
          await composerReply({
            requestId,
            status: "pick_error",
            message: "Open a page in this profile before picking.",
          });
          return;
        }
        await composerReply({
          requestId,
          status: "picking",
          message: "Click the element in the page...",
        });
        try {
          const target = await pickElement(sessionId, activePageId);
          if (!target) {
            await composerReply({
              requestId,
              status: "pick_error",
              message: "No element was selected. Click Pick element and try again.",
            });
            return;
          }
          await composerReply({
            requestId,
            status: "picked",
            target,
            selector: target.selector,
            targetLabel: target.text.trim() || target.selector,
            message: "Element picked. Describe what to do with it.",
          });
        } catch (cause) {
          await composerReply({
            requestId,
            status: "pick_error",
            message: cause instanceof Error ? cause.message : "Could not pick the element.",
          });
        }
      },
      [sessionId, activePageId, composerReply],
    );

    const addBrowserStep = useCallback(
      async (command: Record<string, unknown>) => {
        const requestId = String(command.requestId ?? "");
        const stored = composerRequestsRef.current.get(requestId);
        if (!stored) return;
        const steps = previewToSteps(
          stored.preview,
          stored.request.prompt,
          draftRef.current.steps.length + 1,
        );
        const produced = previewVariables(stored.preview);
        if (Object.keys(produced).length) {
          draftRef.current.setVarValues({ ...draftRef.current.varValues, ...produced });
        }
        for (const step of steps) addStepRaw(step);
        composerRequestsRef.current.delete(requestId);
        await composerReply({
          requestId,
          status: "added",
          message: `Added ${steps.length} step${steps.length === 1 ? "" : "s"}.`,
        });
      },
      [addStepRaw, composerReply],
    );

    const addAlertFromPage = useCallback(
      (command: Record<string, unknown>) => {
        const title = String(command.title ?? "").trim();
        const message = String(command.message ?? "").trim();
        if (!message) return;
        const channels = Array.isArray(command.channels)
          ? (command.channels as DeliveryChannel[]).filter((channel) => channel?.toolSlug)
          : [];
        try {
          localStorage.setItem("keres_alert_channels", JSON.stringify(channels));
        } catch {
          /* memory is optional */
        }
        const values = Array.isArray(command.values)
          ? (
              command.values as Array<{
                name?: string;
                label?: string;
                selector?: string;
                attribute?: string;
              }>
            ).filter((value) => value?.name && value?.selector)
          : [];
        for (const value of values) {
          addStepRaw(
            newStep("extract", {
              label: `Read ${value.label || value.name}`,
              selector: value.selector!,
              variable: value.name!,
              attribute: value.attribute || "text",
            }),
          );
        }
        addStepRaw(
          newStep("notify", {
            label:
              channels.length > 0
                ? `Alert via ${channels[0].toolkit ?? channels[0].toolSlug}`
                : "Alert me in Keres",
            alert: {
              title,
              message,
              remote: command.remote !== false,
              channels,
              stopOnFailure: Boolean(command.stopOnFailure),
            },
          }),
        );
        toast("success", "Alert added to the recording.");
      },
      [addStepRaw],
    );

    const testAlertFromPage = useCallback(
      async (command: Record<string, unknown>) => {
        const title = String(command.title ?? "").trim();
        const message = String(command.message ?? "").trim();
        const channels = Array.isArray(command.channels)
          ? (command.channels as DeliveryChannel[]).filter((channel) => channel?.toolSlug)
          : [];
        try {
          await testAlert({
            title,
            message,
            remote: command.remote !== false,
            channels,
            stopOnFailure: Boolean(command.stopOnFailure),
          });
          await alertReply({ message: "Test alert sent." });
          toast("success", "Test alert sent.");
        } catch (cause) {
          const error = cause instanceof Error ? cause.message : "Could not send the test alert.";
          await alertReply({ message: error });
        }
      },
      [alertReply],
    );

    const [showConfirmClear, setShowConfirmClear] = useState(false);
    const [showConfirmClose, setShowConfirmClose] = useState(false);
    // AI availability for repairs + AI steps. Surfaced as a chip so users know
    // before replaying whether AI can step in (Phase 1 trust surface).
    const [aiReady, setAiReady] = useState<boolean | null>(null);
    useEffect(() => {
      let cancelled = false;
      fetchProviderStatus()
        .then((list) => {
          if (!cancelled) setAiReady(list.some((p) => p.configured));
        })
        .catch(() => {
          if (!cancelled) setAiReady(false);
        });
      return () => {
        cancelled = true;
      };
    }, []);
    const [showLoad, setShowLoad] = useState(false);
    const [editingStep, setEditingStep] = useState<DraftStep | null>(null);
    // Drag-reorder state for the step list (HTML5 DnD; the store owns order).
    const [dragSeq, setDragSeq] = useState<number | null>(null);
    const [dropIdx, setDropIdx] = useState<number | null>(null);
    // Multi-select for wrapping steps in a Repeat block from the main list —
    // no markers to place, no dragging between them.
    const [selectedSeqs, setSelectedSeqs] = useState<number[]>([]);
    const toggleSelectStep = useCallback((seq: number) => {
      setSelectedSeqs((prev) =>
        prev.includes(seq) ? prev.filter((s) => s !== seq) : [...prev, seq],
      );
    }, []);
    // Nesting depth per row for visual grouping: body rows sit one level
    // inside their Repeat marker; stray ends never drive depth negative.
    const blockDepths = useMemo(() => {
      const out: number[] = [];
      let depth = 0;
      for (const s of steps) {
        if (s.kind === "loopEnd") depth = Math.max(0, depth - 1);
        out.push(depth);
        if (s.kind === "loop") depth += 1;
      }
      return out;
    }, [steps]);
    const handleRepeatSelected = useCallback(() => {
      const idxs = steps
        .map((s, i) => (selectedSeqs.includes(s.seq) ? i : -1))
        .filter((i) => i >= 0)
        .sort((a, b) => a - b);
      if (!idxs.length) return;
      const first = idxs[0];
      const last = idxs[idxs.length - 1];
      if (last - first + 1 !== idxs.length) {
        toast("error", "Select steps next to each other to repeat them together.");
        return;
      }
      const check = repeatWrapCheck(steps.slice(first, last + 1).map((s) => s.kind));
      if (!check.ok) {
        toast("error", check.reason);
        return;
      }
      const maxSeq = steps.reduce((m, s) => Math.max(m, s.seq), 0);
      const repeat = newStep("loop", {
        seq: maxSeq + 1,
        label: "Repeat 3×",
        meta: { times: "3" },
      });
      const end = newStep("loopEnd", { seq: maxSeq + 2, label: "End repeat" });
      draft.addStep(repeat);
      draft.addStep(end);
      draft.moveStep(repeat.seq, first);
      draft.moveStep(end.seq, last + 2);
      setSelectedSeqs([]);
      // Open the Repeat editor straight away so the mode (rows / N times /
      // while) is chosen where the steps are, not in a separate trip.
      setEditingStep({ ...repeat });
    }, [steps, selectedSeqs, draft]);
    // Tabs the recorder couldn't attach to (with reasons). Updated on every
    // drain poll but only re-rendered when the set actually changes. Privileged
    // pages (about:*) can never run page scripts — those are filtered so the
    // status only names real pages whose steps would otherwise vanish silently.
    const [attachIssues, setAttachIssues] = useState<AttachIssue[]>([]);
    const attachIssuesRef = useRef<AttachIssue[]>([]);
    const reportAttachIssues = useCallback((issues: AttachIssue[]) => {
      const prev = attachIssuesRef.current;
      const same =
        prev.length === issues.length &&
        prev.every((p, i) => p.pageId === issues[i]?.pageId && p.reason === issues[i]?.reason);
      if (!same) {
        attachIssuesRef.current = issues;
        setAttachIssues(issues);
      }
    }, []);

    // --- Recorder/loop coordination refs -----------------------------------
    // Pause/Resume/Stop must reach the PAGES, not just the drain poll: pausing
    // only stops draining, so pages keep queueing interactions that would land
    // as steps on resume (and stopping leaks the queue into the next recording
    // via the sessionStorage mirror). The broadcasts below close that gap.
    const drainingRef = useRef(false);
    const installedRef = useRef(new Map<string, string>());
    const failStreakRef = useRef(new Map<string, number>());
    const scriptCacheRef = useRef<{ cap: string; drain: string } | null>(null);
    const acceptFromTsRef = useRef(0);
    const visibleStreakRef = useRef<{ pageId: string | null; count: number }>({
      pageId: null,
      count: 0,
    });
    const manualSwitchAtRef = useRef(0);
    const wasRecordingRef = useRef(false);
    const liveTabsFailRef = useRef(0);
    const draftRef = useRef(draft);
    draftRef.current = draft;
    // --- Tab lifecycle -----------------------------------------------------
    // Session events are the primary source for new/closed/active tabs; the
    // 700 ms page poll reconciles anything an engine missed. Tab steps are
    // recorded from this shared snapshot, never from click events alone.
    type CaptureTabInfo = { url: string; title: string; name: string };
    const knownTabsRef = useRef(new Map<string, CaptureTabInfo>());
    const tabOrderRef = useRef<string[]>([]);
    const tabsInitializedRef = useRef(false);
    const tabOpenTimersRef = useRef(new Map<string, number>());
    const navigationTimersRef = useRef(new Map<string, number>());
    const tabRefreshTimerRef = useRef<number | null>(null);
    const clickOpenedPagesRef = useRef(new Set<string>());
    const tabOpenWithUrlRef = useRef(new Map<string, string>());
    const openedPagesRef = useRef(new Set<string>());
    const recentClicksRef = useRef<
      Array<{ href: string | null; target: string | null; pageId: string; at: number }>
    >([]);
    const isRecordingRef = useRef(isRecording);
    const isPausedRef = useRef(isPaused);
    const sheetOpenRef = useRef(false);
    const activePageIdRef = useRef<string | null>(activePageId);
    const injectCaptureRef = useRef<(() => Promise<void>) | null>(null);
    const composerRequestsRef = useRef<
      Map<
        string,
        {
          request: AuthoringRequest;
          preview: AuthoringPreview;
          chat: AuthoringTurn[];
          history: Array<{ preview: AuthoringPreview; chat: AuthoringTurn[] }>;
        }
      >
    >(new Map());

    useEffect(() => {
      isPausedRef.current = isPaused;
      sheetOpenRef.current = sheetOpen;
      if (isPaused || sheetOpen) {
        for (const timer of tabOpenTimersRef.current.values()) window.clearTimeout(timer);
        tabOpenTimersRef.current.clear();
        for (const timer of navigationTimersRef.current.values()) window.clearTimeout(timer);
        navigationTimersRef.current.clear();
        recentClicksRef.current = [];
      }
    }, [isPaused, sheetOpen]);

    useEffect(() => {
      isRecordingRef.current = isRecording;
      if (!isRecording) return;
      knownTabsRef.current.clear();
      tabOrderRef.current = [];
      tabsInitializedRef.current = false;
      recentClicksRef.current = [];
      clickOpenedPagesRef.current.clear();
      tabOpenWithUrlRef.current.clear();
      openedPagesRef.current.clear();
      for (const timer of tabOpenTimersRef.current.values()) window.clearTimeout(timer);
      tabOpenTimersRef.current.clear();
    }, [isRecording]);

    useEffect(() => {
      activePageIdRef.current = activePageId;
      if (activePageId && !tabOrderRef.current.includes(activePageId)) {
        tabOrderRef.current.push(activePageId);
      }
    }, [activePageId]);

    const rememberActiveTab = useCallback((id: string | null) => {
      if (!id) return;
      tabOrderRef.current = [...tabOrderRef.current.filter((pageId) => pageId !== id), id];
    }, []);

    const reconcileTabs = useCallback(
      (pages: PageModel[]) => {
        if (!isRecordingRef.current) return;
        const canRecord = !isPausedRef.current && !sheetOpenRef.current;
        const liveIds = new Set(pages.map((page) => page.pageId));
        for (const [pageId, info] of [...knownTabsRef.current.entries()]) {
          if (liveIds.has(pageId)) continue;
          knownTabsRef.current.delete(pageId);
          clickOpenedPagesRef.current.delete(pageId);
          tabOpenWithUrlRef.current.delete(pageId);
          openedPagesRef.current.delete(pageId);
          tabOrderRef.current = tabOrderRef.current.filter((id) => id !== pageId);
          const timer = tabOpenTimersRef.current.get(pageId);
          if (timer) {
            window.clearTimeout(timer);
            tabOpenTimersRef.current.delete(pageId);
          }
          if (tabsInitializedRef.current && canRecord) {
            addStepRaw(
              newStep("tabClose", {
                value: info.name,
                label: `Close tab → ${info.name}`,
                meta: { target: info.name, ...(info.url ? { targetUrl: info.url } : {}) },
              }),
            );
          }
          if (activePageIdRef.current === pageId) {
            const previous =
              [...tabOrderRef.current].reverse().find((id) => liveIds.has(id)) ??
              pages.find((page) => page.state === "ACTIVE")?.pageId ??
              pages[0]?.pageId ??
              null;
            if (previous) {
              activePageIdRef.current = previous;
              rememberActiveTab(previous);
              setActivePageId(previous);
              if (sessionId) void activatePage(sessionId, previous).catch(() => {});
            }
          }
        }

        for (const page of pages) {
          const known = knownTabsRef.current.get(page.pageId);
          if (!known) {
            const name = draftRef.current.registerTab(
              page.pageId,
              page.title?.trim() ? page.title.trim().slice(0, 24) : null,
            );
            const info: CaptureTabInfo = {
              url: page.url ?? "",
              title: page.title ?? "",
              name,
            };
            knownTabsRef.current.set(page.pageId, info);
            if (page.state === "ACTIVE") {
              activePageIdRef.current = page.pageId;
              rememberActiveTab(page.pageId);
              setActivePageId(page.pageId);
            }
            if (tabsInitializedRef.current) {
              openedPagesRef.current.add(page.pageId);
              if (!canRecord) continue;
              const timer = window.setTimeout(() => {
                tabOpenTimersRef.current.delete(page.pageId);
                if (
                  !isRecordingRef.current ||
                  isPausedRef.current ||
                  sheetOpenRef.current ||
                  !knownTabsRef.current.has(page.pageId)
                )
                  return;
                const clicked = recentClicksRef.current.some(
                  (click) =>
                    Date.now() - click.at < 1800 &&
                    (click.target === "_blank" ||
                      (!!click.href && !!info.url && click.href === info.url)),
                );
                if (clicked) {
                  clickOpenedPagesRef.current.add(page.pageId);
                  return;
                }
                const openedUrl = info.url || null;
                addStepRaw(
                  newStep("tabOpen", {
                    url: openedUrl,
                    value: info.name,
                    label: `Open tab → ${info.name}`,
                    meta: {
                      target: info.name,
                      ...(openedUrl ? { targetUrl: openedUrl } : {}),
                    },
                  }),
                );
                if (openedUrl) tabOpenWithUrlRef.current.set(page.pageId, openedUrl);
              }, 900);
              tabOpenTimersRef.current.set(page.pageId, timer);
              window.setTimeout(() => void injectCaptureRef.current?.(), 80);
            }
            continue;
          }

          if (known.url !== page.url && page.url && !isPrivilegedPage(page.url)) {
            const previousUrl = known.url;
            known.url = page.url;
            known.title = page.title ?? known.title;
            if (previousUrl && tabsInitializedRef.current && canRecord) {
              const navigationTimer = window.setTimeout(() => {
                navigationTimersRef.current.delete(page.pageId);
                if (
                  !isRecordingRef.current ||
                  isPausedRef.current ||
                  sheetOpenRef.current ||
                  !knownTabsRef.current.has(page.pageId)
                )
                  return;
                if (clickOpenedPagesRef.current.delete(page.pageId)) return;
                if (tabOpenWithUrlRef.current.get(page.pageId) === page.url) {
                  tabOpenWithUrlRef.current.delete(page.pageId);
                  return;
                }
                const recentClick = recentClicksRef.current.some(
                  (click) => click.pageId === page.pageId && Date.now() - click.at < 1800,
                );
                if (recentClick) return;
                addStepRaw(
                  newStep("navigate", {
                    url: page.url,
                    pageUrl: page.url,
                    label: `Open ${page.url.replace(/^https?:\/\//, "").slice(0, 48)}`,
                    meta: { capture: "navigation-fallback" },
                  }),
                );
              }, 950);
              navigationTimersRef.current.set(page.pageId, navigationTimer);
            }
          } else {
            known.url = page.url || known.url;
            known.title = page.title ?? known.title;
          }
        }
        tabsInitializedRef.current = true;
      },
      [addStepRaw, rememberActiveTab, sessionId, setActivePageId],
    );

    useEffect(() => {
      if (!sessionId || !isRecording) return;
      let disposed = false;
      let unlisten: (() => void) | null = null;
      const refresh = () => {
        if (tabRefreshTimerRef.current) window.clearTimeout(tabRefreshTimerRef.current);
        tabRefreshTimerRef.current = window.setTimeout(() => {
          void (async () => {
            try {
              const pages = await soon(listPages(sessionId), 15000, "tab list");
              if (!disposed) reconcileTabs(pages);
            } catch {
              /* the recorder poll retries */
            }
          })();
        }, 60);
      };
      void subscribeSessionEvents((payload) => {
        if (disposed || payload.sessionId !== sessionId) return;
        if (
          payload.type === "PAGE_CREATED" ||
          payload.type === "PAGE_CLOSED" ||
          payload.type === "PAGE_UPDATED"
        ) {
          refresh();
        }
      })
        .then((stop) => {
          if (disposed) stop();
          else unlisten = stop;
        })
        .catch(() => {
          /* old engine/event bridge: polling still reconciles */
        });
      return () => {
        disposed = true;
        if (tabRefreshTimerRef.current) window.clearTimeout(tabRefreshTimerRef.current);
        unlisten?.();
      };
    }, [sessionId, isRecording, reconcileTabs]);

    // Best-effort one-shot script to every live page (pause/resume/clear).
    // Fire-and-forget per page so one wedged tab can't stall the others.
    // Bounded throughout: pause/stop buttons must never hook behind a stuck page.
    const broadcastPageScript = useCallback(
      async (script: string) => {
        if (!sessionId) return;
        try {
          const pages = await soon(listPages(sessionId), 15000, "tab list");
          await Promise.all(
            pages.map(async (p) => {
              if (isPrivilegedPage(p.url)) return;
              try {
                await runAutomationSoon(
                  sessionId,
                  { type: "evaluate", pageId: p.pageId, script },
                  10000,
                );
              } catch {
                /* ignore per page */
              }
            }),
          );
        } catch {
          /* ignore */
        }
      },
      [sessionId],
    );

    // Pause really pauses: the poll stops AND pages drop interactions, so
    // clicks made while paused never become steps — neither live nor on resume.
    const togglePause = useCallback(async () => {
      const next = !isPausedRef.current;
      isPausedRef.current = next;
      onPauseChange?.(next);
      if (!sessionId) {
        setIsPaused(next);
        return;
      }
      if (!next) {
        acceptFromTsRef.current = Date.now();
        setIsPaused(false);
        try {
          await broadcastPageScript(await getResumeScript());
        } catch {
          /* timestamp filter covers pages the broadcast missed */
        }
      } else {
        setIsPaused(true);
        try {
          await broadcastPageScript(await getPauseScript());
        } catch {
          /* drain already stopped; resume clears whatever queued */
        }
      }
    }, [sessionId, broadcastPageScript, onPauseChange]);

    const processOverlayCommands = useCallback(
      (commands: Array<Record<string, unknown>>) => {
        for (const command of commands) {
          const type = String(command.type ?? "");
          const id = String(command.id ?? "") || `${type}:${String(command.ts ?? "")}`;
          if (!type || overlaySeenRef.current.has(id)) continue;
          overlaySeenRef.current.add(id);
          if (overlaySeenRef.current.size > 200) overlaySeenRef.current.clear();
          if (type === "pause" && !isPausedRef.current) void togglePause();
          else if (type === "resume" && isPausedRef.current) void togglePause();
          else if (type === "finish") setIsRecording(false);
          else if (type === "compose_step") void composeBrowserStep(command);
          else if (type === "refine_compose_step") void refineBrowserStep(command);
          else if (type === "undo_compose_step") void undoBrowserStep(command);
          else if (type === "add_composed_step") void addBrowserStep(command);
          else if (type === "pick_element") void pickBrowserStep(command);
          else if (type === "add_alert_from_page") addAlertFromPage(command);
          else if (type === "test_alert_from_page") void testAlertFromPage(command);
        }
      },
      [
        togglePause,
        composeBrowserStep,
        refineBrowserStep,
        undoBrowserStep,
        addBrowserStep,
        addAlertFromPage,
        testAlertFromPage,
        pickBrowserStep,
      ],
    );
    // Record starts from a clean slate: no pause left over, no queues from a
    // previous run, events accepted only from now on.
    const startRecording = useCallback(async () => {
      reportAttachIssues([]);
      installedRef.current.clear();
      failStreakRef.current.clear();
      eventsSeenRef.current.clear();
      scriptCacheRef.current = null;
      acceptFromTsRef.current = Date.now();
      visibleStreakRef.current = { pageId: null, count: 0 };
      setIsPaused(false);
      setIsRecording(true);
      try {
        await broadcastPageScript(await getClearCaptureScript());
      } catch {
        /* accept-timestamp already guards the queue */
      }
    }, [broadcastPageScript, reportAttachIssues]);

    const autoStartedRef = useRef(false);
    useImperativeHandle(
      ref,
      () => ({
        start: () => void startRecording(),
        stop: () => setIsRecording(false),
        pause: () => void togglePause(),
      }),
      [startRecording, togglePause],
    );
    useEffect(() => {
      if (!captureOnly || !autoStart || autoStartedRef.current) return;
      if (!sessionId || !pageId) return;
      autoStartedRef.current = true;
      void startRecording();
    }, [captureOnly, autoStart, sessionId, pageId, startRecording]);

    // Stop scrubs every page so the next recording never inherits ghost steps.
    useEffect(() => {
      if (wasRecordingRef.current && !isRecording) {
        reportAttachIssues([]);
        installedRef.current.clear();
        failStreakRef.current.clear();
        eventsSeenRef.current.clear();
        scriptCacheRef.current = null;
        void (async () => {
          try {
            await broadcastPageScript(await getClearCaptureScript());
          } catch {
            /* ignore */
          }
        })();
        onStopped?.();
      }
      wasRecordingRef.current = isRecording;
    }, [isRecording, broadcastPageScript, reportAttachIssues, onStopped]);

    // tabNames derived from draft + steps history (kept for future UI — currently rendered inline)

    const saveStore = useHumanRecordingStore((s) => s.save);
    const canSave = name.trim().length > 0 && steps.length > 0;
    const canPlay = steps.length > 0;
    const wrapAddStep = useCallback(
      (input: DraftStep | DraftStep[], produced?: Record<string, string>) => {
        const steps = Array.isArray(input) ? input : [input];
        // Any value the preview actually produced travels with the step, so a
        // smart step on one tab can feed a smart step on another tab.
        if (produced && Object.keys(produced).length) {
          draft.setVarValues({ ...draft.varValues, ...produced });
        }
        for (const step of steps) {
          // capture live variable values so AI preview has real inputs
          if (step.kind === "extract" && step.variable && step.text)
            draft.setVarValue(step.variable!, step.text);
          if (step.kind === "setVariable" && step.variable && step.value)
            draft.setVarValue(step.variable!, step.value);
          addStepRaw(step);
        }
      },
      [addStepRaw, draft],
    );
    // When the If builder is open we suppress auto-capture so only manually
    // picked then-do actions are added. We broadcast window.__keresIfBuilding
    // to every page and also skip draining locally.
    const suppressCaptureForIf = useCallback(
      async (suppress: boolean) => {
        if (!sessionId) return;
        const flag = suppress ? "true" : "false";
        const script = `(() => { window.__keresIfBuilding = ${flag}; window.__keresSuppressCapture = ${flag} === "true" ? true : false; return window.__keresIfBuilding; })()`;
        try {
          const pages = await soon(listPages(sessionId), 15000, "tab list");
          await Promise.all(
            pages.map(async (p) => {
              try {
                await runAutomationSoon(
                  sessionId,
                  { type: "evaluate", pageId: p.pageId, script },
                  10000,
                );
              } catch {
                /* ignore per page */
              }
            }),
          );
        } catch {
          /* ignore */
        }
      },
      [sessionId],
    );

    useEffect(() => {
      void suppressCaptureForIf(showLogic);
    }, [showLogic, suppressCaptureForIf]);

    const injectCapture = useCallback(async () => {
      // Inject the capture script into every page so the recorder follows whichever
      // tab the user is actually on — including tabs switched to manually.
      // Engine-neutral: works via CDP (Chromium) and BiDi (Gecko/Camoufox) evaluate.
      if (!sessionId) return;
      try {
        if (!scriptCacheRef.current) {
          const [cap, drain] = await Promise.all([getCaptureScript(), getDrainScript()]);
          scriptCacheRef.current = { cap, drain };
        }
        const script = scriptCacheRef.current.cap;
        const pages = await listPages(sessionId);
        const liveIds = new Set(pages.map((p) => p.pageId));
        const issues: AttachIssue[] = [];
        const installed = installedRef.current;
        for (const id of [...installed.keys()]) {
          if (!liveIds.has(id)) installed.delete(id);
        }
        await Promise.all(
          pages.map(async (p) => {
            if (isPrivilegedPage(p.url)) return;
            try {
              const res = await runAutomationSoon(
                sessionId,
                {
                  type: "evaluate",
                  pageId: p.pageId,
                  script,
                },
                15000,
              );
              const failure = evaluateFailure(res, null);
              if (failure) issues.push({ pageId: p.pageId, reason: `couldn't attach: ${failure}` });
              else {
                installed.set(p.pageId, p.url);
                // A page opened while the recorder is paused must still show the
                // pill, and it must start paused so its gap-era clicks never land.
                if (isPausedRef.current) {
                  try {
                    const pause = await getPauseScript();
                    await runAutomationSoon(
                      sessionId,
                      { type: "evaluate", pageId: p.pageId, script: pause },
                      8000,
                    );
                  } catch {
                    /* the next attach cycle retries */
                  }
                }
              }
            } catch (e) {
              const failure = evaluateFailure(null, e);
              if (failure) issues.push({ pageId: p.pageId, reason: `couldn't attach: ${failure}` });
            }
          }),
        );
        // A tab that vanished mid-cycle is gone, not broken — it cleans itself
        // on the next listing instead of sticking a permanent banner.
        reportAttachIssues(issues.filter((i) => liveIds.has(i.pageId)));
      } catch {
        /* ignore */
      }
    }, [sessionId, reportAttachIssues]);
    injectCaptureRef.current = injectCapture;

    const drainEvents = useCallback(async () => {
      if (!sessionId || isPaused || sheetOpen) return;
      // A picker is driving the page — stay out of its way this cycle.
      if (pickerBus.active) return;
      // Never stack cycles: a slow page (challenge, heavy JS) must delay the
      // next poll, not pile invokes behind it — piled-up round-trips are what
      // made the browser feel "not responding".
      if (drainingRef.current) return;
      drainingRef.current = true;
      try {
        if (!scriptCacheRef.current) {
          const [cap, drain] = await Promise.all([getCaptureScript(), getDrainScript()]);
          scriptCacheRef.current = { cap, drain };
        }
        const capScript = scriptCacheRef.current.cap;
        const drainScript = scriptCacheRef.current.drain;
        let pages: PageModel[] = [];
        try {
          pages = await soon(listPages(sessionId), 15000, "tab list");
        } catch {
          return;
        }
        reconcileTabs(pages);
        const liveIds = new Set(pages.map((p) => p.pageId));
        const titleById = new Map(pages.map((p) => [p.pageId, p.title] as const));
        const installed = installedRef.current;
        const failStreak = failStreakRef.current;
        for (const id of [...installed.keys()]) {
          if (!liveIds.has(id)) {
            installed.delete(id);
            failStreak.delete(id);
          }
        }
        const attachIssues: AttachIssue[] = [];
        const noteFailure = (pageId: string, reason: string) => {
          // One bad cycle is a blip (nav races, busy page) — the banner only
          // names a tab after consecutive failures, and a tab that vanished
          // mid-cycle never surfaces at all (it's gone, not broken).
          const n = (failStreak.get(pageId) ?? 0) + 1;
          failStreak.set(pageId, n);
          installed.delete(pageId);
          if (n >= 2) attachIssues.push({ pageId, reason });
        };
        // Re-install capture only where it's missing (new tabs, navigations):
        // the old code re-injected every tab every 700 ms, doubling traffic.
        await Promise.all(
          pages.map(async (p) => {
            if (isPrivilegedPage(p.url)) return;
            if (installed.get(p.pageId) === p.url) {
              failStreak.delete(p.pageId);
              return;
            }
            try {
              // Bounded: a wedged page costs a strike, never the loop.
              const res = await runAutomationSoon(
                sessionId,
                {
                  type: "evaluate",
                  pageId: p.pageId,
                  script: capScript,
                },
                15000,
              );
              const failure = evaluateFailure(res, null);
              if (failure) noteFailure(p.pageId, `couldn't attach: ${failure}`);
              else {
                installed.set(p.pageId, p.url);
                failStreak.delete(p.pageId);
              }
            } catch (e) {
              noteFailure(p.pageId, `couldn't attach: ${evaluateFailure(null, e)}`);
            }
          }),
        );
        // Drain every page; the envelope reports events + which tab is visible.
        const items: DrainedPageItem[] = [];
        const visibleByPage = new Map<string, boolean>();
        const overlayCommands: Array<Record<string, unknown>> = [];
        await Promise.all(
          pages.map(async (p) => {
            if (isPrivilegedPage(p.url)) return;
            let res: ActionResult | null = null;
            try {
              res = await runAutomationSoon(
                sessionId,
                {
                  type: "evaluate",
                  pageId: p.pageId,
                  script: drainScript,
                },
                15000,
              );
            } catch (e) {
              noteFailure(p.pageId, `couldn't read: ${evaluateFailure(null, e)}`);
              return;
            }
            const failure = evaluateFailure(res, null);
            if (failure) {
              noteFailure(p.pageId, `couldn't read: ${failure}`);
              return;
            }
            failStreak.delete(p.pageId);
            const raw = (res?.data as string) ?? "";
            const text = typeof raw === "string" ? raw : JSON.stringify(raw);
            let parsed:
              | {
                  events?: unknown;
                  commands?: unknown;
                  visible?: unknown;
                  url?: unknown;
                  title?: unknown;
                }
              | Array<unknown>
              | null = null;
            try {
              parsed = JSON.parse(text);
            } catch {
              return;
            }
            let events: Array<Record<string, unknown>> = [];
            let visible = false;
            let url = p.url;
            let title = p.title;
            if (Array.isArray(parsed)) {
              events = parsed as Array<Record<string, unknown>>;
            } else if (parsed && typeof parsed === "object") {
              const env = parsed as {
                events?: unknown;
                commands?: unknown;
                visible?: unknown;
                url?: unknown;
                title?: unknown;
              };
              events = Array.isArray(env.events)
                ? (env.events as Array<Record<string, unknown>>)
                : [];
              if (Array.isArray(env.commands)) {
                overlayCommands.push(...(env.commands as Array<Record<string, unknown>>));
              }
              visible = Boolean(env.visible);
              if (typeof env.url === "string" && env.url) url = env.url;
              if (typeof env.title === "string" && env.title) title = env.title;
            }
            visibleByPage.set(p.pageId, visible);
            for (const ev of events) items.push({ pageId: p.pageId, url, title, visible, ev });
          }),
        );
        // In-page pill commands are processed once across all pages. Pause/
        // resume and Done stay in sync with Keres controls.
        processOverlayCommands(overlayCommands);
        reportAttachIssues(attachIssues.filter((i) => liveIds.has(i.pageId)));
        let effectiveActive = activePageIdRef.current ?? activePageId;
        const registerIfNew = (pageId: string) => {
          if (!draftRef.current.tabNames[pageId]) {
            const t = (titleById.get(pageId) ?? "").trim().slice(0, 24) || null;
            draftRef.current.registerTab(pageId, t);
          }
        };
        // Stale working tab (closed in the browser): the backend prunes it from
        // the listing, so adopt whatever is visible — silently, no step added.
        if (effectiveActive && !liveIds.has(effectiveActive)) {
          const next =
            pages.find((p) => visibleByPage.get(p.pageId))?.pageId ??
            pages.find((p) => !isPrivilegedPage(p.url))?.pageId ??
            null;
          if (next) {
            console.log("[HumanRecorder] stale tab auto-cleaned", {
              from: effectiveActive,
              to: next,
            });
            effectiveActive = next;
            registerIfNew(next);
            setActivePageId(next);
            visibleStreakRef.current = { pageId: next, count: 2 };
          }
        }
        // Drop pause-gap-era events: interactions queued while the recorder was
        // paused (pages the pause broadcast missed) must never become steps.
        const acceptFrom = acceptFromTsRef.current;
        const fresh =
          acceptFrom > 0
            ? items.filter((i) => {
                const ts = i.ev["ts"];
                return typeof ts !== "number" || ts >= acceptFrom;
              })
            : items;
        // A click that navigates can be read by the old document and restored
        // by the new one in the same cycle. Event ids (persisted with the
        // queue) make that race harmless instead of adding the same step twice.
        const seenEvents = eventsSeenRef.current;
        const unique = fresh.filter((i) => {
          const id = String(i.ev["id"] ?? "");
          if (!id) return true;
          if (seenEvents.has(id)) return false;
          seenEvents.add(id);
          return true;
        });
        if (seenEvents.size > 2000) seenEvents.clear();
        fresh.length = 0;
        fresh.push(...unique);
        // Silent visible-follow: the working tab tracks the browser even when
        // the user just looks at another tab (no events needed). Tabs with
        // events keep the existing follow-with-step path below; a recent
        // dropdown switch suppresses this so a slow visible-flag flip can't
        // yank the tab back.
        const visibleNow = pages.find((p) => visibleByPage.get(p.pageId))?.pageId ?? null;
        const streak = visibleStreakRef.current;
        visibleStreakRef.current =
          visibleNow === streak.pageId
            ? { pageId: visibleNow, count: streak.count + 1 }
            : { pageId: visibleNow, count: 1 };
        if (
          visibleNow &&
          visibleNow !== effectiveActive &&
          liveIds.has(visibleNow) &&
          !fresh.some((i) => i.pageId === visibleNow) &&
          Date.now() - manualSwitchAtRef.current >= 2000
        ) {
          registerIfNew(visibleNow);
          setActivePageId(visibleNow);
          effectiveActive = visibleNow;
        }
        if (!fresh.length) return;
        // Debug: trace tab-following decisions (helps diagnose second new-tab / switch-tab issues)
        console.log("[HumanRecorder drain]", {
          activePageId: effectiveActive,
          items: fresh.map((i) => ({
            pageId: i.pageId,
            visible: i.visible,
            kind: String(i.ev["kind"] ?? "?"),
          })),
          tabNames: draftRef.current.tabNames,
        });
        const watchDraft = draftRef.current.watchDraft;
        const dynamicBinding =
          draftRef.current.dynamicNextClick && watchDraft
            ? {
                containerSelector: watchDraft.target.selector,
                itemSelector: watchDraft.itemSelector ?? null,
                keyAttribute: watchDraft.itemKeyAttribute || "href",
                matchMode:
                  watchDraft.itemKeyAttribute === "text"
                    ? ("text" as const)
                    : ("attribute" as const),
                frameSelector: watchDraft.target.frameSelector ?? null,
              }
            : null;
        const { built, followedPageId, usedDynamic } = processDrainedEvents(
          fresh,
          effectiveActive,
          draftRef.current.tabNames,
          dynamicBinding,
        );
        if (usedDynamic) {
          draftRef.current.setDynamicNextClick(false);
          toast("success", "This click will follow each new item in the watched area.");
        }
        if (built.length || followedPageId)
          console.log("[HumanRecorder drain result]", {
            built: built.map((s) => `${s.kind}:${s.value ?? s.selector ?? ""}`),
            followedPageId,
          });
        for (const item of fresh) {
          if (String(item.ev["kind"] ?? "") !== "click") continue;
          recentClicksRef.current.push({
            href: (item.ev["href"] as string | null) ?? null,
            target: (item.ev["target"] as string | null) ?? null,
            pageId: item.pageId,
            at: Date.now(),
          });
        }
        recentClicksRef.current = recentClicksRef.current.slice(-40);
        for (const s of built) addStepRaw(s);
        if (followedPageId && followedPageId !== effectiveActive) {
          console.log("[HumanRecorder] following visible tab", {
            from: effectiveActive,
            to: followedPageId,
          });
          activePageIdRef.current = followedPageId;
          setActivePageId(followedPageId);
        }
      } catch {
        /* ignore */
      } finally {
        drainingRef.current = false;
      }
    }, [
      sessionId,
      isPaused,
      sheetOpen,
      activePageId,
      addStepRaw,
      reconcileTabs,
      setActivePageId,
      reportAttachIssues,
      processOverlayCommands,
    ]);
    const drainCommandsOnly = useCallback(async () => {
      if (!sessionId) return;
      try {
        if (!scriptCacheRef.current) {
          const [cap, drain] = await Promise.all([getCaptureScript(), getDrainScript()]);
          scriptCacheRef.current = { cap, drain };
        }
        const pages = await soon(listPages(sessionId), 15000, "tab list");
        const commands: Array<Record<string, unknown>> = [];
        await Promise.all(
          pages.map(async (page) => {
            if (isPrivilegedPage(page.url)) return;
            try {
              const res = await runAutomationSoon(
                sessionId,
                { type: "evaluate", pageId: page.pageId, script: scriptCacheRef.current!.drain },
                5000,
              );
              const raw = (res?.data as string) ?? "";
              const parsed = JSON.parse(typeof raw === "string" ? raw : JSON.stringify(raw)) as {
                commands?: unknown;
              };
              if (Array.isArray(parsed.commands)) {
                commands.push(...(parsed.commands as Array<Record<string, unknown>>));
              }
            } catch {
              /* retry next paused poll */
            }
          }),
        );
        if (commands.length) processOverlayCommands(commands);
      } catch {
        /* normal draining resumes after unpause */
      }
    }, [sessionId, processOverlayCommands]);

    useEffect(() => {
      if (!isRecording || !isPaused) return;
      const id = window.setInterval(() => void drainCommandsOnly(), 500);
      return () => window.clearInterval(id);
    }, [isRecording, isPaused, drainCommandsOnly]);

    // Pill attachment is independent of draining. Paused/dialog-open tabs must
    // still receive the pill on navigation, otherwise the recorder looks gone.
    useEffect(() => {
      if (!isRecording) return;
      void injectCapture();
      const id = window.setInterval(() => void injectCapture(), 1000);
      return () => window.clearInterval(id);
    }, [isRecording, injectCapture]);

    useEffect(() => {
      if (!isRecording || isPaused || sheetOpen) {
        if (pollRef.current) window.clearInterval(pollRef.current);
        pollRef.current = null;
        return;
      }
      void drainEvents();
      pollRef.current = window.setInterval(() => void drainEvents(), 700);
      return () => {
        if (pollRef.current) window.clearInterval(pollRef.current);
      };
    }, [isRecording, isPaused, sheetOpen, drainEvents]);

    // AI steps can produce several vars as one comma-separated token.
    // Every variable the recording makes available is exposed to the in-page
    // composer and alert sheet.
    const variables = useMemo(() => collectStepVariables(steps), [steps]);
    const alertVariables = useMemo(
      () =>
        draft.watchDraft
          ? [...variables, "event_text", "event_href", "event_url", "event_title", "event_time"]
          : variables,
      [variables, draft.watchDraft],
    );
    const [alertChannels, setAlertChannels] = useState<DeliveryChannel[]>([]);
    useEffect(() => {
      try {
        const raw = localStorage.getItem("keres_alert_channels");
        if (raw) setAlertChannels(JSON.parse(raw) as DeliveryChannel[]);
      } catch {
        /* channels are optional */
      }
    }, [isRecording, showAlert]);

    // External agent-owned capture: keep the pill visible but suppress DOM
    // event capture so MCP operations are the single source of truth.
    useEffect(() => {
      if (!sessionId || !isRecording || !suppressCapture) return;
      const script = "(() => { window.__keresSuppressCapture = true; return 'ok'; })()";
      void broadcastPageScript(script);
      const id = window.setInterval(() => void broadcastPageScript(script), 1200);
      return () => window.clearInterval(id);
    }, [sessionId, isRecording, suppressCapture, broadcastPageScript]);

    // Keep the in-page pill in sync (step count, paused state, tokens, apps).
    // Broadcast is best-effort; a wedged tab must never block the recorder UI.
    useEffect(() => {
      if (!sessionId) return;
      const tokens = [
        { label: "Task name", token: "{{task_name}}" },
        { label: "Step", token: "{{step}}" },
        ...alertVariables.map((name) => ({ label: name, token: `{{${name}}}` })),
      ];
      const script = overlayStateScript({
        recording: isRecording,
        paused: isPaused,
        steps: steps.length,
        tokens,
        channels: alertChannels,
      });
      void broadcastPageScript(script);
    }, [
      sessionId,
      isRecording,
      isPaused,
      steps.length,
      alertVariables,
      alertChannels,
      broadcastPageScript,
    ]);

    const handleSave = async () => {
      if (!canSave) return;
      const now = Date.now();
      const recording: HumanRecording = {
        schemaVersion: 2,
        recordingId: `hrec_${now}_${Math.floor(Math.random() * 1000)}`,
        name: name.trim(),
        profileId,
        engine: null,
        status: "completed",
        createdAtMs: now,
        updatedAtMs: now,
        durationMs: 0,
        aiFixBudget: draft.aiFixBudget ?? null,
        steps: normalizeStepsForIpc(steps),
      };
      const watchBeforeSave = draft.watchDraft;
      const saved = await saveStore(recording);
      if (saved) {
        toast("success", `Saved "${saved.name}" - ${saved.steps.length} steps.`);
        draft.clear();
        // Keep the watch intent attached to the saved flow so the New Task
        // dialog can offer "watch this page" immediately.
        if (watchBeforeSave) {
          draft.setWatchDraft(watchBeforeSave);
          draft.setWatchDraftRecordingId(saved.recordingId);
        }
        onSaved();
      } else toast("error", useHumanRecordingStore.getState().error ?? "Could not save recording");
    };

    const handleWatchArea = async () => {
      if (!sessionId || !activePageId) {
        toast("error", "Open a page in this profile before choosing a watched area.");
        return;
      }
      pickerBus.active = true;
      try {
        const container = await pickContainer(sessionId, activePageId);
        if (!container || !container.selector) {
          toast("info", "No area was selected. Click the part of the page that changes.");
          return;
        }
        const tabUrl = workingTabs.find((tab) => tab.pageId === activePageId)?.url ?? "";
        setPillWatchArea({ ...container, pageUrl: container.pageUrl ?? tabUrl });
      } catch (cause) {
        toast("error", cause instanceof Error ? cause.message : "Could not pick the watched area.");
      } finally {
        pickerBus.active = false;
      }
    };
    useEffect(() => {
      watchAreaRef.current = handleWatchArea;
    });

    // Play directly from the editor's current draft (no required save). This
    // replays exactly what is in the step list — edits are included — via an
    // ephemeral draft replay that does not pollute the saved recordings list.
    const [replaying, setReplaying] = useState(false);
    // Run id stashed when the draft replay starts so the live log below
    // follows this run (the store sets it synchronously inside replayDraft()).
    const [playRunId, setPlayRunId] = useState<string | null>(null);
    const handlePlay = async () => {
      if (!canPlay) {
        toast("error", "Add steps first");
        return;
      }
      // Stop any active recording so its capture poll doesn't run on the same
      // session while playback navigates the browser.
      if (isRecording) setIsRecording(false);
      if (showLogic) {
        toast("error", "Close the If builder first");
        return;
      }
      // Repeat blocks must balance — the backend stops honestly too, but
      // catching it here names the fix before a browser even launches.
      {
        let depth = 0;
        for (const s of steps) {
          if (s.kind === "loop") depth += 1;
          if (s.kind === "loopEnd") {
            depth -= 1;
            if (depth < 0) break;
          }
        }
        if (depth !== 0) {
          toast(
            "error",
            depth > 0
              ? "A Repeat step has no End repeat — add one after the steps to repeat."
              : "An End repeat step has no Repeat — remove it or add the Repeat first.",
          );
          return;
        }
      }
      setReplaying(true);
      try {
        const draftSteps = normalizeStepsForIpc(steps);
        const displayName = name.trim() || "draft-play";
        logInfo(
          `[human-play] draft replay for profile ${profileId} (${draftSteps.length} steps) name=${displayName}`,
        );
        toast("info", `Replaying ${draftSteps.length} step(s) from editor…`);
        setPlayRunId(null);
        const pending = useHumanRecordingStore
          .getState()
          .replayDraft(profileId, draftSteps, displayName, draft.aiFixBudget ?? null);
        setPlayRunId(useHumanRecordingStore.getState().activeRun?.runId ?? null);
        const result = await pending;
        // Continue where the run left off: adopt its final tab and refresh
        // live values — no tab-switch step needed just to keep recording.
        // Runs even on failure (continue from where it stopped).
        if (result) {
          const adopted = await adoptReplayFinalPage({
            sessionId,
            finalPageId: result.finalPageId ?? null,
            variables: result.variables ?? null,
            varValues: draft.varValues,
            tabNames: draft.tabNames,
            registerTab: (pageId, tag) => draft.registerTab(pageId, tag),
            setActivePageId,
            setVarValues: (map) => draft.setVarValues(map),
          });
          if (adopted) {
            toast("info", `Continuing on “${adopted}” — no extra steps added.`);
          }
        }
        logInfo(
          `[human-play] draft replay returned ${result ? `failedStep=${result.failedStep} completed=${result.completed}/${result.total} error=${result.error}` : "null"}`,
        );
        if (!result) {
          toast("error", useHumanRecordingStore.getState().error ?? "Replay failed");
        } else if (result.error === REPLAY_STOPPED_MESSAGE && !result.failedStep) {
          toast("info", "Replay stopped.");
        } else if (result.failedStep) {
          toast(
            "error",
            `Stopped at step ${result.failedStep}: ${result.error ?? "unknown"}${assistSummary(result)}`,
          );
        } else {
          toast(
            "success",
            `Replay finished — ${result.completed}/${result.total} steps${assistSummary(result)}.`,
          );
        }
      } catch (cause) {
        logError("[human-play] draft replay threw", cause);
        toast("error", useHumanRecordingStore.getState().error ?? "Replay failed");
      } finally {
        setReplaying(false);
      }
    };

    const watchAreaDialog = (
      <WatchAreaDialog
        open={pillWatchArea !== null}
        profileId={profileId}
        pageUrl={pillWatchArea?.pageUrl ?? ""}
        area={pillWatchArea}
        onClose={() => setPillWatchArea(null)}
        onStarted={() => setPillWatchArea(null)}
        onRecord={(watch) => {
          draft.setWatchDraft(watch);
          draft.setDynamicNextClick(true);
          setPillWatchArea(null);
          toast(
            "success",
            "Watch area saved. Now click the item that should open for each new entry.",
          );
        }}
      />
    );

    if (captureOnly) {
      return null;
    }

    return (
      <div className="space-y-4">
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-2 rounded-full border border-line bg-surface px-3 py-1.5">
            <span
              className={`h-2.5 w-2.5 rounded-full ${isRecording && !isPaused ? "animate-pulse bg-danger" : "bg-faint"}`}
            />
            <span className="text-xs font-medium text-text">
              {isRecording ? (isPaused ? "Paused" : "Recording") : "Ready"}
            </span>
            <span className="text-xs text-faint">{steps.length} steps</span>
          </div>
          <span
            className="flex items-center gap-1.5 rounded-full border border-line bg-surface px-3 py-1.5"
            title={
              aiReady
                ? "An AI provider is connected — AI can repair broken steps during replay."
                : "No AI provider connected — connect one under Workflows → AI providers so AI can repair broken steps. Replays pause on AI steps until then."
            }
          >
            <Sparkles
              size={12}
              className={aiReady ? "text-brand-500" : "text-faint"}
              aria-hidden="true"
            />
            <span className="text-xs font-medium text-text">
              {aiReady == null ? "Checking AI…" : aiReady ? "AI ready" : "No AI provider"}
            </span>
          </span>
          <div className="ml-auto flex items-center gap-1.5">
            {!isRecording ? (
              <Button
                size="sm"
                variant="primary"
                onClick={() => void startRecording()}
                disabled={!sessionId || !pageId}
                data-testid="human-record-start"
              >
                <Play size={12} /> Record
              </Button>
            ) : (
              <>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => void togglePause()}
                  data-testid="human-record-pause"
                >
                  {isPaused ? <Play size={12} /> : <Pause size={12} />}{" "}
                  {isPaused ? "Resume" : "Pause"}
                </Button>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => setIsRecording(false)}
                  data-testid="human-record-stop"
                >
                  <Square size={12} /> Stop
                </Button>
              </>
            )}
            <Button
              size="sm"
              variant="ghost"
              onClick={() => {
                if (steps.length > 0) setShowConfirmClose(true);
                else onClose();
              }}
            >
              Close
            </Button>
          </div>
        </div>

        {sessionId && workingTabs.length > 0 ? (
          <label
            className="flex items-center gap-2 rounded-xl border border-line bg-surface px-3 py-1.5"
            title="Move the recorder to another open tab. This never adds a step — recorded tab switches stay reserved for the flow itself."
          >
            <span className="shrink-0 text-xs text-faint">Working tab</span>
            <select
              value={activePageId ?? ""}
              onChange={(e) => void switchWorkingTab(e.target.value)}
              className="min-w-0 flex-1 bg-transparent text-xs font-medium text-text focus:outline-none"
              data-testid="human-working-tab"
            >
              {activePageId && !workingTabs.some((tab) => tab.pageId === activePageId) ? (
                <option value={activePageId}>
                  {draft.tabNames[activePageId] ?? "Current tab"}
                </option>
              ) : null}
              {workingTabs.map((tab) => {
                const tabName =
                  draft.tabNames[tab.pageId] ?? tab.title?.trim()?.slice(0, 24) ?? tab.pageId;
                let host = "";
                try {
                  host = new URL(tab.url).hostname;
                } catch {
                  host = tab.url.slice(0, 24);
                }
                return (
                  <option key={tab.pageId} value={tab.pageId}>
                    {tabName}
                    {host ? ` — ${host}` : ""}
                    {tab.active ? " ●" : ""}
                  </option>
                );
              })}
            </select>
          </label>
        ) : null}

        <div className="flex items-center gap-2">
          <Input
            placeholder="Task name — e.g. Check inbox and save email"
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="flex-1"
            data-testid="human-record-name"
          />
          <Button
            size="sm"
            variant="secondary"
            onClick={() => setShowLoad(true)}
            data-testid="human-record-load"
          >
            <FolderOpen size={12} /> Load
          </Button>
          <Button
            size="sm"
            variant="primary"
            onClick={() => void handleSave()}
            disabled={!canSave}
            data-testid="human-record-save"
          >
            <Save size={12} /> Save
          </Button>
          <Button
            size="sm"
            variant={draft.watchDraft ? "primary" : "secondary"}
            onClick={() => void handleWatchArea()}
            disabled={!sessionId || !activePageId}
            title="Choose the list/feed that changes, then click the item to open for each new entry"
            data-testid="human-record-watch"
          >
            <Eye size={12} /> {draft.watchDraft ? "Change watch" : "Watch"}
          </Button>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => void handlePlay()}
            disabled={!canPlay || replaying}
            title="Replay the steps currently in the editor (no save needed)"
            data-testid="human-record-play"
          >
            {replaying ? <Loader2 size={12} className="animate-spin" /> : <Play size={12} />}{" "}
            {replaying ? "Replaying…" : "Play"}
          </Button>
          {steps.length > 0 ? (
            <Button size="sm" variant="ghost" onClick={() => setShowConfirmClear(true)}>
              Clear
            </Button>
          ) : null}
        </div>

        {draft.watchDraft ? (
          <div
            className="flex items-center gap-3 rounded-xl border border-brand-500/30 bg-brand-500/5 px-3 py-2 text-xs"
            data-testid="human-watch-draft"
          >
            <Eye size={13} className="shrink-0 text-brand-500" aria-hidden="true" />
            <p className="min-w-0 flex-1 text-text">
              Watching the selected area.{" "}
              {draft.dynamicNextClick
                ? "Now click the item that should open for each new entry."
                : "The next matching click follows the new item."}
            </p>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => {
                draft.setWatchDraft(null);
                draft.setDynamicNextClick(false);
              }}
            >
              Stop
            </Button>
          </div>
        ) : null}

        <ReplayProgressLog runId={playRunId} />

        {!sessionId || !pageId ? (
          <p className="rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-800 dark:bg-amber-950/30 dark:text-amber-200">
            Start the browser for this profile first — the task captures real clicks and typing in
            the live page.
          </p>
        ) : null}

        {isRecording && attachIssues.length > 0 ? (
          <p
            className="rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-800 dark:bg-amber-950/30 dark:text-amber-200"
            data-testid="human-attach-issues"
            title={attachIssues.map((i) => `${i.pageId.slice(0, 8)}: ${i.reason}`).join("\n")}
          >
            Can't listen on {attachIssues.length} tab{attachIssues.length === 1 ? "" : "s"}:{" "}
            {attachIssues[0]?.reason} — steps there won't record.
          </p>
        ) : null}

        <Card className="flex max-h-[42vh] flex-col">
          <div className="flex items-center justify-between border-b border-line px-4 py-3">
            <h3 className="text-sm font-medium text-text">Steps</h3>
            <div className="flex flex-wrap items-center gap-1">
              <label
                className="mr-1 flex items-center gap-1 text-[11px] text-faint"
                title="How many times AI may step in to fix a broken step per replay. Off means replays stop at the first broken step instead."
              >
                AI repairs
                <select
                  value={draft.aiFixBudget == null ? "" : String(draft.aiFixBudget)}
                  onChange={(e) =>
                    draft.setAiFixBudget(e.target.value === "" ? null : Number(e.target.value))
                  }
                  className="rounded-lg border border-line bg-surface px-1.5 py-1 text-[11px] text-text"
                  data-testid="human-ai-budget"
                >
                  <option value="">Up to 5</option>
                  <option value="0">Off</option>
                  <option value="3">Up to 3</option>
                  <option value="10">Up to 10</option>
                </select>
              </label>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => setShowAdd(true)}
                data-testid="human-add-step"
                title="Add a manual step — navigation, clicks, typing, extracts and conditions"
              >
                <Plus size={12} /> Add
              </Button>
              <Button
                size="sm"
                variant="secondary"
                onClick={() => setShowAlert(true)}
                data-testid="human-alert-step"
                title="Tell me when this point in the workflow is reached"
              >
                <Bell size={12} /> Alert me
              </Button>
              <Button
                size="sm"
                variant="primary"
                onClick={() => setShowRouter(true)}
                data-testid="human-agent-step"
                title="Add logic or AI — a Smart step (AI writes Rhai once, replays free) or an AI step (thinks every run)"
              >
                <Sparkles size={12} /> Add logic / AI
              </Button>
            </div>
          </div>

          {selectedSeqs.length > 0 ? (
            <div
              className="flex flex-wrap items-center gap-2 border-b border-line bg-brand-500/5 px-4 py-2"
              data-testid="human-bulk-bar"
            >
              <span className="text-xs font-medium text-text">{selectedSeqs.length} selected</span>
              <Button
                size="sm"
                variant="secondary"
                onClick={() => void handleRepeatSelected()}
                data-testid="human-bulk-repeat"
                title="Wrap the selected steps in a Repeat block (choose rows, N times, or while)"
              >
                <Repeat size={12} /> Repeat
              </Button>
              <button
                type="button"
                onClick={() => setSelectedSeqs([])}
                className="text-[11px] text-faint hover:text-text"
              >
                Clear
              </button>
            </div>
          ) : null}
          {steps.length === 0 ? (
            <div className="px-4 py-10 text-center">
              <MousePointer2 size={20} className="mx-auto text-faint" />
              <p className="mt-2 text-sm text-muted">No steps yet</p>
              <p className="mx-auto mt-1 max-w-sm text-xs text-faint">
                Hit Record and use the browser normally — clicks and typing are captured. Or use Add
                (New tab is first), and Copy to save page text as variables. Tick steps to repeat
                them together.
              </p>
            </div>
          ) : (
            <ul className="flex-1 overflow-y-auto divide-y divide-line pb-8">
              {steps.map((step, idx) => {
                const Icon = KIND_ICON[step.kind] ?? Eye;
                const depth = blockDepths[idx] ?? 0;
                const selected = selectedSeqs.includes(step.seq);
                return (
                  <li
                    key={step.seq}
                    draggable
                    onDragStart={(e) => {
                      e.dataTransfer.setData("text/plain", String(step.seq));
                      e.dataTransfer.effectAllowed = "move";
                      setDragSeq(step.seq);
                    }}
                    onDragEnd={() => {
                      setDragSeq(null);
                      setDropIdx(null);
                    }}
                    onDragOver={(e) => {
                      e.preventDefault();
                      e.dataTransfer.dropEffect = "move";
                      setDropIdx(idx);
                    }}
                    onDrop={(e) => {
                      e.preventDefault();
                      const from = Number(e.dataTransfer.getData("text/plain"));
                      if (Number.isFinite(from) && from !== step.seq) draft.moveStep(from, idx);
                      setDragSeq(null);
                      setDropIdx(null);
                    }}
                    className={`flex items-start gap-2 px-4 py-2.5 transition-colors ${
                      dropIdx === idx && dragSeq !== null && dragSeq !== step.seq
                        ? "bg-brand-500/10"
                        : ""
                    } ${dragSeq === step.seq ? "opacity-40" : ""} ${
                      selected ? "bg-brand-500/5" : ""
                    } ${depth > 0 ? "border-l-2 border-brand-500/40" : ""}`}
                    style={depth > 0 ? { marginLeft: `${Math.min(depth, 3) * 12}px` } : undefined}
                  >
                    <input
                      type="checkbox"
                      checked={selected}
                      onChange={() => toggleSelectStep(step.seq)}
                      aria-label={`Select step ${idx + 1}`}
                      data-testid={`human-select-${step.seq}`}
                      className="mt-1 shrink-0 accent-brand-500"
                    />
                    <span
                      className="mt-0.5 flex shrink-0 cursor-grab items-center gap-0.5 text-faint active:cursor-grabbing"
                      title="Drag to reorder"
                      aria-hidden="true"
                    >
                      <GripVertical size={13} />
                    </span>
                    <span className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-lg bg-surface2 text-faint">
                      <Icon size={13} />
                    </span>
                    <div className="min-w-0 flex-1">
                      <p className="flex flex-wrap items-center gap-2 text-xs font-medium text-text">
                        <span>
                          {idx + 1}. {step.label ?? KIND_LABEL[step.kind]}
                        </span>
                        {step.variable ? (
                          <span className="rounded-full bg-brand-500/10 px-2 py-0.5 text-[11px] font-medium text-brand-600 dark:text-brand-300">
                            {step.variable}
                          </span>
                        ) : null}
                        {resilienceBadge(step) ? (
                          <span className="inline-flex items-center gap-1 rounded-full bg-surface2 px-2 py-0.5 text-[11px] font-medium text-muted">
                            <Wrench size={10} aria-hidden="true" />
                            {resilienceBadge(step)}
                          </span>
                        ) : null}
                        {step.frameSelector ? (
                          <span
                            className="rounded-full bg-brand-500/10 px-2 py-0.5 text-[11px] font-medium text-brand-600 dark:text-brand-300"
                            title={`Inside iframe: ${step.frameSelector}`}
                          >
                            in iframe
                          </span>
                        ) : null}
                        {step.dynamic ? (
                          <span
                            className="inline-flex items-center gap-1 rounded-full bg-brand-500/10 px-2 py-0.5 text-[11px] font-medium text-brand-600 dark:text-brand-300"
                            title="Follows each new item in the watched area"
                          >
                            <Eye size={10} aria-hidden="true" />
                            watched item
                            <button
                              type="button"
                              onClick={() => draft.updateStep(step.seq, { dynamic: null })}
                              className="ml-0.5 rounded-full px-1 text-brand-600 hover:bg-brand-500/20 dark:text-brand-300"
                              aria-label="Stop following the watched item"
                              title="Stop following the watched item"
                            >
                              &times;
                            </button>
                          </span>
                        ) : null}
                      </p>
                      <p
                        className="mt-0.5 truncate font-mono text-[11px] text-muted"
                        title={toDisplayValue(step)}
                      >
                        {toDisplayValue(step)}
                      </p>
                      {step.kind === "extract" ? (
                        <p className="mt-0.5 text-[11px] text-faint">
                          Saved as “{step.variable}” — use it in later steps
                        </p>
                      ) : null}
                    </div>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => setEditingStep(step)}
                        className="rounded-lg p-1 text-faint hover:bg-surface2 hover:text-text"
                        aria-label="Edit step"
                      >
                        <Pencil size={13} />
                      </button>
                      <button
                        type="button"
                        onClick={() => removeStep(step.seq)}
                        className="rounded-lg p-1 text-faint hover:bg-surface2 hover:text-danger"
                        aria-label="Remove step"
                      >
                        <Trash2 size={13} />
                      </button>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </Card>

        <p className="text-xs text-faint">
          Tip: <strong>Add a New tab</strong> first, then interact. Steps try hard to find their
          target on replay, and AI steps in automatically where allowed; tune per step with the edit
          button.
        </p>

        {showRouter ? (
          <StepRouterDialog
            open
            onClose={() => setShowRouter(false)}
            profileId={profileId}
            variables={variables}
            varValues={draft.varValues}
            nextSeq={steps.length + 1}
            onAdd={wrapAddStep}
            onOpenRecorder={() => setShowRouter(false)}
          />
        ) : null}

        <AlertStepDialog
          open={showAlert}
          onClose={() => setShowAlert(false)}
          onAdd={(step) => {
            wrapAddStep(step);
            setShowAlert(false);
          }}
          variables={alertVariables}
          sessionId={sessionId}
          pageId={activePageId}
        />

        {watchAreaDialog}

        {showAdd ? (
          <AddStepSheet
            onAdd={wrapAddStep}
            onClose={() => setShowAdd(false)}
            sessionId={sessionId}
            pageId={activePageId}
            profileId={profileId}
            onPageIdChange={setActivePageId}
            variables={variables}
            draft={draft}
            onRouteEditor={(routed) => {
              // Single entry point: the Add picker routes AI decides,
              // Conditions and Extract to their dedicated editors.
              setShowAdd(false);
              if (routed === "ai") setShowAi(true);
              else if (routed === "if") setShowLogic(true);
              else setShowExtract(true);
            }}
          />
        ) : null}
        {showAgent ? (
          <AgentStepSheet
            onAdd={wrapAddStep}
            onClose={() => setShowAgent(false)}
            variables={variables}
            varValues={draft.varValues}
            sessionId={sessionId}
            pageId={activePageId}
            profileId={profileId}
            onCondition={() => {
              setShowAgent(false);
              setShowLogic(true);
            }}
            onAi={() => {
              setShowAgent(false);
              setShowAi(true);
            }}
          />
        ) : null}
        {showExtract ? (
          <ExtractSheet
            onAdd={wrapAddStep}
            onClose={() => setShowExtract(false)}
            sessionId={sessionId}
            pageId={activePageId}
            variables={variables}
            draft={draft}
          />
        ) : null}
        {showAi ? (
          <AiSheet
            onAdd={wrapAddStep}
            onClose={() => setShowAi(false)}
            variables={variables}
            varValues={draft.varValues}
          />
        ) : null}
        {showLogic ? (
          <LogicSheet
            onAdd={wrapAddStep}
            onClose={() => setShowLogic(false)}
            sessionId={sessionId}
            pageId={activePageId}
            profileId={profileId}
            variables={variables}
            draft={draft}
          />
        ) : null}
        {showExport ? (
          <ExportSheet
            onClose={() => setShowExport(false)}
            sessionId={sessionId}
            pageId={activePageId}
            steps={steps}
          />
        ) : null}
        {showConfirmClear ? (
          <Modal open onClose={() => setShowConfirmClear(false)} title="Clear task?">
            <div className="space-y-3">
              <p className="text-sm text-muted">
                You have {steps.length} unsaved steps. Clearing will discard them permanently unless
                you save first.
              </p>
              <div className="flex justify-end gap-2">
                <Button variant="ghost" onClick={() => setShowConfirmClear(false)}>
                  Cancel
                </Button>
                <Button
                  variant="primary"
                  onClick={() => {
                    draft.clear();
                    toast("success", "Draft cleared");
                    setShowConfirmClear(false);
                  }}
                >
                  Clear anyway
                </Button>
              </div>
            </div>
          </Modal>
        ) : null}
        {showConfirmClose ? (
          <Modal open onClose={() => setShowConfirmClose(false)} title="Close without saving?">
            <div className="space-y-3">
              <p className="text-sm text-muted">
                You have {steps.length} unsaved steps. They stay persisted until you clear or save,
                but closing will hide the recorder. Save first?
              </p>
              <div className="flex justify-end gap-2">
                <Button variant="ghost" onClick={() => setShowConfirmClose(false)}>
                  Keep editing
                </Button>
                <Button
                  variant="secondary"
                  onClick={() => {
                    setShowConfirmClose(false);
                    onClose();
                  }}
                >
                  Close anyway
                </Button>
                <Button
                  variant="primary"
                  onClick={() => {
                    setShowConfirmClose(false);
                    void handleSave();
                  }}
                >
                  Save first
                </Button>
              </div>
            </div>
          </Modal>
        ) : null}
        {showLoad ? (
          <LoadSheet
            onClose={() => setShowLoad(false)}
            onLoad={(rec) => {
              draft.setSteps(rec.steps as DraftStep[]);
              draft.setName(rec.name);
              draft.setAiFixBudget(rec.aiFixBudget ?? null);
              setShowLoad(false);
              toast("success", `Loaded "${rec.name}" — continue editing.`);
            }}
          />
        ) : null}
        {editingStep ? (
          <EditStepSheet
            step={editingStep}
            sessionId={sessionId}
            pageId={activePageId}
            profileId={profileId}
            onPageIdChange={setActivePageId}
            variables={variables}
            varValues={draft.varValues}
            draft={draft}
            onSubmit={(s) => {
              draft.updateStep(editingStep.seq, { ...s, seq: editingStep.seq });
              toast("success", "Step updated");
              setEditingStep(null);
            }}
            onClose={() => setEditingStep(null)}
          />
        ) : null}
      </div>
    );
  },
);

/**
 * Edit router: editing reuses the exact same sheets as adding, prefilled from
 * the step. One UI to learn — submitting updates instead of adding.
 */
function EditStepSheet({
  step,
  sessionId,
  pageId,
  profileId,
  onPageIdChange,
  variables,
  varValues,
  draft,
  onSubmit,
  onClose,
}: {
  step: DraftStep;
  sessionId: string | null;
  pageId: string | null;
  profileId: string;
  onPageIdChange: (id: string | null) => void;
  variables: string[];
  varValues: Record<string, string>;
  draft: ReturnType<typeof useHumanRecorderDraft.getState>;
  onSubmit: (s: DraftStep) => void;
  onClose: () => void;
}) {
  const shared = { onAdd: onSubmit, onClose, variables, draft, initial: step };
  switch (step.kind) {
    case "extract":
      return <ExtractSheet {...shared} sessionId={sessionId} pageId={pageId} />;
    case "read":
      return <ReadFileSheet {...shared} />;
    case "write":
      return <WriteFileSheet {...shared} />;
    case "delete":
      return (
        <DeleteFileSheet
          onAdd={shared.onAdd}
          onClose={shared.onClose}
          variables={variables}
          initial={step}
        />
      );
    case "runRecording":
      return <RunRecordingSheet onAdd={shared.onAdd} onClose={shared.onClose} initial={step} />;
    case "script":
      return (
        <AgentStepSheet
          onAdd={onSubmit}
          onClose={onClose}
          variables={variables}
          varValues={varValues}
          initial={step}
          initialMode="script"
          sessionId={sessionId}
          pageId={pageId}
          profileId={profileId}
        />
      );
    case "ai":
      return <AiSheet {...shared} varValues={varValues} />;
    case "if":
      return <LogicSheet {...shared} sessionId={sessionId} pageId={pageId} profileId={profileId} />;
    default:
      return (
        <AddStepSheet
          {...shared}
          sessionId={sessionId}
          pageId={pageId}
          profileId={profileId}
          onPageIdChange={onPageIdChange}
        />
      );
  }
}

/** Step kinds that act on a page element — the only ones "getting stuck"
 * applies to. Navigation, waits, and AI judgments don't have targets. */
const TARGET_KINDS = new Set([
  "click",
  "doubleClick",
  "fill",
  "type",
  "press",
  "select",
  "hover",
  "extract",
]);

function LoadSheet({
  onClose,
  onLoad,
}: {
  onClose: () => void;
  onLoad: (r: HumanRecording) => void;
}) {
  const { recordings, loading, load } = useHumanRecordingStore();
  const [busyId, setBusyId] = useState<string | null>(null);
  useEffect(() => {
    void load();
  }, [load]);
  return (
    <Modal open onClose={onClose} title="Load previous task">
      <div className="space-y-2 max-h-[55vh] overflow-y-auto pr-1">
        {loading && recordings.length === 0 ? (
          <p className="text-sm text-muted">Loading tasks…</p>
        ) : null}
        {recordings.length === 0 ? (
          <p className="text-sm text-muted">No saved tasks yet.</p>
        ) : (
          recordings.map((r) => (
            <button
              key={r.recordingId}
              type="button"
              onClick={() => {
                if (busyId) return;
                setBusyId(r.recordingId);
                onLoad(r);
              }}
              disabled={busyId !== null}
              className="flex w-full items-center gap-3 rounded-xl border border-line bg-surface2/50 px-3 py-2 text-left hover:bg-surface2 disabled:opacity-50"
            >
              <FolderOpen size={14} className="shrink-0 text-faint" />
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm font-medium text-text">{r.name}</p>
                <p className="truncate text-[11px] text-faint">
                  {r.steps.length} steps · {new Date(r.createdAtMs).toLocaleString()}
                </p>
              </div>
            </button>
          ))
        )}
      </div>
      <div className="mt-3 flex justify-end">
        <Button variant="ghost" onClick={onClose}>
          Close
        </Button>
      </div>
    </Modal>
  );
}

export type SubFlowSelection = { recordingId: string; recordingName: string };

function RunRecordingFields({
  initial,
  onSelect,
}: {
  initial?: DraftStep | null;
  onSelect: (sel: SubFlowSelection | null) => void;
}) {
  const { recordings, loading, load } = useHumanRecordingStore();
  useEffect(() => {
    void load();
  }, [load]);
  const initialId = initial?.runRecording?.recordingId ?? initial?.meta?.["recordingId"] ?? "";
  const [selectedId, setSelectedId] = useState(initialId);
  // Report the initial selection once the list arrives (edit mode).
  useEffect(() => {
    if (!initialId) return;
    const found = recordings.find((r) => r.recordingId === initialId) ?? null;
    if (found) onSelect({ recordingId: found.recordingId, recordingName: found.name });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [recordings.length, initialId]);
  return (
    <div className="space-y-2">
      <p className="text-xs text-muted">
        Runs a saved flow right here, on the current page — its steps run in order and anything it
        saves stays saved for the steps after. Loops, conditions and AI steps inside it are refused
        at replay: keep those in the main flow.
      </p>
      {loading && recordings.length === 0 ? (
        <p className="text-sm text-muted">Loading tasks…</p>
      ) : null}
      {!loading && recordings.length === 0 ? (
        <p className="text-sm text-muted">No saved tasks yet.</p>
      ) : (
        <label className="block text-xs font-medium text-text">
          Saved flow
          <select
            value={selectedId}
            onChange={(e) => {
              const id = e.target.value;
              setSelectedId(id);
              const found = recordings.find((r) => r.recordingId === id) ?? null;
              onSelect(
                found ? { recordingId: found.recordingId, recordingName: found.name } : null,
              );
            }}
            className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            <option value="">Choose a saved flow…</option>
            {recordings.map((r) => (
              <option key={r.recordingId} value={r.recordingId}>
                {r.name} ({r.steps.length} steps)
              </option>
            ))}
          </select>
        </label>
      )}
    </div>
  );
}

function RunRecordingSheet({
  onAdd,
  onClose,
  initial,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
}) {
  const isEdit = !!initial;
  const [sel, setSel] = useState<SubFlowSelection | null>(null);
  return (
    <Modal open onClose={onClose} title={isEdit ? "Edit run step" : "Run another task"}>
      <div className="space-y-3">
        <RunRecordingFields initial={initial} onSelect={setSel} />
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={!sel}
            onClick={() => {
              if (!sel) return;
              onAdd(
                newStep("runRecording", {
                  label: `Run “${sel.recordingName}”`,
                  runRecording: {
                    recordingId: sel.recordingId,
                    recordingName: sel.recordingName,
                  },
                  meta: {
                    recordingId: sel.recordingId,
                    recordingName: sel.recordingName,
                  },
                }),
              );
              onClose();
            }}
          >
            {isEdit ? "Save changes" : "Add run step"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function AddStepSheet({
  onAdd,
  onClose,
  sessionId,
  pageId,
  profileId,
  onPageIdChange,
  variables,
  draft,
  initial,
  onRouteEditor,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  sessionId: string | null;
  pageId: string | null;
  profileId: string;
  onPageIdChange: (id: string | null) => void;
  variables: string[];
  draft: ReturnType<typeof useHumanRecorderDraft.getState>;
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
  /** AI decides, Conditions and Extract open their dedicated editors instead
   * of the generic form — the picker routes, never duplicates, them. */
  onRouteEditor?: (kind: "ai" | "if" | "extract") => void;
}) {
  const isEdit = !!initial;
  // Reordered: most-used first: New tab
  const [kind, setKind] = useState<HumanStepKind>(initial?.kind ?? "tabOpen");
  const routeEditor = (next: HumanStepKind): boolean => {
    if ((next === "ai" || next === "if" || next === "extract") && onRouteEditor) {
      onRouteEditor(next);
      return true;
    }
    return false;
  };
  const [url, setUrl] = useState(initial?.url ?? "");
  // A value that is exactly one saved-value token restores as the dropdown
  // choice (no syntax shown); mixed content stays free text.
  const initialSplit = useMemo(
    () => splitVarToken(initial?.value ?? ""),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );
  const splitKinds = ["fill", "type", "select"];
  const [value, setValue] = useState(
    initial?.kind === "wait"
      ? String(Number(initial?.value ?? "1500") / 1000)
      : initial && splitKinds.includes(initial.kind)
        ? initialSplit.value
        : (initial?.value ?? ""),
  );
  const [selectedVar, setSelectedVar] = useState(
    initial?.kind === "setVariable"
      ? (initial?.variable ?? "")
      : initial && splitKinds.includes(initial.kind)
        ? initialSplit.selectedVar
        : "",
  );
  const [key, setKey] = useState(initial?.key ?? "");
  const [scriptFrag, setScriptFrag] = useState<ScriptFragment | null>(
    initial?.kind === "script" && initial?.script
      ? {
          source: initial.script.source,
          variable: initial?.variable ?? "",
          hash: initial.script.verifiedOutputHash ?? null,
          verifiedFor: initial.script.verifiedOutputHash ? initial.script.source : null,
          batch: initial.script.batch ?? null,
        }
      : null,
  );
  // The script editor owns the proof; the parent asks for it when the step
  // is stored (there is no separate "Verify" button).
  const scriptEditorRef = useRef<ScriptStepEditorHandle>(null);
  const [subFlow, setSubFlow] = useState<SubFlowSelection | null>(
    initial?.kind === "runRecording"
      ? initial?.runRecording
        ? {
            recordingId: initial.runRecording.recordingId,
            recordingName: initial.runRecording.recordingName,
          }
        : initial?.meta?.["recordingId"]
          ? {
              recordingId: initial.meta["recordingId"],
              recordingName: initial.meta["recordingName"] ?? "saved flow",
            }
          : null
      : null,
  );
  // Copy: what to grab (picked element, highlighted text, whole page) and an
  // optional variable to keep it in. Paste: where it goes (picked element,
  // focused field, variable) plus an optional {{variable}} fallback value
  // used when the clipboard is empty.
  const [copySource, setCopySource] = useState<"element" | "selection" | "page">(
    (initial?.meta?.["copySource"] as "element" | "selection" | "page" | undefined) ?? "selection",
  );
  const [copyVar, setCopyVar] = useState(initial?.variable ?? "");
  const [shotMode, setShotMode] = useState<"viewport" | "fullPage" | "element">(
    (initial?.meta?.["mode"] as "viewport" | "fullPage" | "element" | undefined) ?? "viewport",
  );
  const [shotFormat, setShotFormat] = useState<"png" | "jpeg">(
    initial?.meta?.["format"] === "jpeg" ? "jpeg" : "png",
  );
  const [shotName, setShotName] = useState(initial?.meta?.["fileName"] ?? "");
  const [shotVar, setShotVar] = useState(initial?.variable ?? "");
  // Persistent highlight: the exact text + element captured live at build
  // time, so replay re-highlights and copies the same range instead of
  // depending on whatever happens to be selected then. Frame-aware: a
  // highlight inside a same-origin iframe records its frame too.
  const [copyText, setCopyText] = useState(initial?.meta?.["copyText"] ?? "");
  const [copySelector, setCopySelector] = useState(initial?.meta?.["copySelector"] ?? "");
  const [copyFrame, setCopyFrame] = useState(initial?.meta?.["copyFrame"] ?? "");
  const [capturing, setCapturing] = useState(false);
  const captureHighlight = async () => {
    if (!sessionId || !pageId) {
      toast("error", "Start the browser and highlight the text first");
      return;
    }
    setCapturing(true);
    try {
      const script = `(() => { function cssPathInRoot(e, root) { const parts = []; let cur = e; let depth = 0; while (cur && cur.nodeType === 1 && cur !== root && depth < 8) { let s = cur.tagName.toLowerCase(); const scope = (cur.getRootNode ? cur.getRootNode() : document); if (cur.id && scope.querySelectorAll) { const idSelectors = "#" + CSS.escape(cur.id); try { if (scope.querySelectorAll(idSelectors).length === 1) { parts.unshift(idSelectors); break; } } catch (_) {} } const parent = cur.parentElement; if (parent) { const sibs = Array.from(parent.children).filter((c) => c.tagName === cur.tagName); if (sibs.length > 1) s += ":nth-of-type(" + (sibs.indexOf(cur) + 1) + ")"; } parts.unshift(s); cur = parent; depth++; } return parts.join(" > "); } function cssPathIn(e, root) { if (!e || e.nodeType !== 1) return ""; const inner = cssPathInRoot(e, root); const scope = (e.getRootNode ? e.getRootNode() : null); if (scope && scope.host) { const outer = cssPathIn(scope.host, root); return (outer ? outer + " >>> " : "") + inner; } return inner; } function read(doc, frameSel) { let sel = null; try { sel = doc.getSelection ? doc.getSelection() : (doc.defaultView && doc.defaultView.getSelection ? doc.defaultView.getSelection() : null); } catch (_) { return null; } const text = sel ? sel.toString() : ""; if (!text.trim()) return null; let node = sel.anchorNode; const el = node ? (node.nodeType === 1 ? node : node.parentElement) : null; return { text: text.slice(0, 15000), selector: el ? cssPathIn(el, doc.documentElement) : "", frameSelector: frameSel || "" }; } const top = read(document, ""); if (top) return JSON.stringify(top); try { const frames = Array.from(document.querySelectorAll("iframe,frame")); for (const f of frames) { try { const d = f.contentDocument; if (!d) continue; const hit = read(d, cssPathIn(f, document.documentElement)); if (hit) return JSON.stringify(hit); } catch (_) {} } } catch (_) {} return JSON.stringify({ text: "" }); })()`;
      const res = await runAutomation(sessionId, { type: "evaluate", pageId, script });
      const parsed = parseEvaluateData(res.data) as {
        text?: unknown;
        selector?: unknown;
        frameSelector?: unknown;
      } | null;
      const text = typeof parsed?.text === "string" ? parsed.text : "";
      const selector = typeof parsed?.selector === "string" ? parsed.selector : "";
      const frameSelector = typeof parsed?.frameSelector === "string" ? parsed.frameSelector : "";
      if (!text.trim()) {
        toast("error", "Nothing highlighted — select the text on the page first.");
        return;
      }
      setCopyText(text);
      setCopySelector(selector);
      setCopyFrame(frameSelector);
      toast(
        "success",
        frameSelector
          ? "Highlight saved inside its frame — replay re-selects this exact text."
          : "Highlight saved — replay re-selects this exact text.",
      );
    } catch (e) {
      toast(
        "error",
        `Could not read the highlight: ${String((e as Error)?.message ?? e).slice(0, 120)}`,
      );
    } finally {
      setCapturing(false);
    }
  };
  const [pasteDest, setPasteDest] = useState<"focused" | "element" | "variable">(
    (initial?.meta?.["pasteDest"] as "focused" | "element" | "variable" | undefined) ?? "focused",
  );
  const [pasteVar, setPasteVar] = useState(
    initial?.meta?.["pasteDest"] === "variable" ? (initial?.variable ?? "") : "",
  );
  const copyNeedsPick = kind === "clipboardCopy" && copySource === "element";
  const pasteNeedsPick = kind === "clipboardPaste" && pasteDest === "element";
  // Repeat-block editing: count mode (times), rows mode (for each row in
  // a file — columns/keys map to variables), or while mode (compact
  // condition over a variable / page URL / title / constant).
  const [loopMode, setLoopMode] = useState<"count" | "rows" | "while">(
    initial?.kind === "loop" && initial?.meta?.["loopMode"] === "rows"
      ? "rows"
      : initial?.kind === "loop" && initial?.condition
        ? "while"
        : "count",
  );
  const [loopTimes, setLoopTimes] = useState(initial?.meta?.["times"] ?? "3");
  // Rows mode: the loop step owns its file (picked once here, like the
  // Read-file sheet) so users never wire a reader step first. Unmapped
  // columns default to their own header names at replay.
  const initialLoopMap = (key: string): Record<string, string> => {
    try {
      const parsed = JSON.parse(initial?.meta?.[key] ?? "{}") as unknown;
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        const out: Record<string, string> = {};
        for (const [k, v] of Object.entries(parsed as Record<string, unknown>))
          if (typeof v === "string") out[k] = v;
        return out;
      }
    } catch {
      /* fall through */
    }
    return {};
  };
  const [loopFilePath, setLoopFilePath] = useState(initial?.meta?.["filePath"] ?? "");
  const [loopFileName, setLoopFileName] = useState(
    (initial?.meta?.["filePath"] ?? "").split(/[/\\]/).pop() ?? "",
  );
  const [loopFormat, setLoopFormat] = useState<"txt" | "csv" | "xlsx" | "json">(
    (initial?.meta?.["format"] as "txt" | "csv" | "xlsx" | "json" | undefined) ?? "txt",
  );
  const [loopFields, setLoopFields] = useState<string[]>(() => {
    // Stored header/key list keeps edit mode working without re-reading.
    try {
      const parsed = JSON.parse(initial?.meta?.["headers"] ?? "[]") as unknown;
      if (Array.isArray(parsed)) return parsed.filter((h): h is string => typeof h === "string");
    } catch {
      /* fall through */
    }
    return Object.keys(initialLoopMap("columnMap"));
  });
  const [loopColMap, setLoopColMap] = useState<Record<string, string>>(() =>
    initialLoopMap("columnMap"),
  );
  const [loopRowVar, setLoopRowVar] = useState(initial?.meta?.["rowVar"] ?? "row");
  const [loopPicking, setLoopPicking] = useState(false);
  // Live row count + bound variables for the chosen file/mapping.
  const [loopMapped, setLoopMapped] = useState<MappedPreview | null>(null);
  useEffect(() => {
    if (loopMode !== "rows" || !loopFilePath.trim()) {
      setLoopMapped(null);
      return;
    }
    const timer = setTimeout(() => {
      mappedFilePreview({
        path: loopFilePath.trim(),
        format: loopFormat,
        mode: "whole",
        mapping: loopColMap,
        rowVar: loopRowVar || undefined,
      })
        .then((res) => setLoopMapped(res))
        .catch(() => setLoopMapped(null));
    }, 350);
    return () => clearTimeout(timer);
  }, [loopMode, loopFilePath, loopFormat, loopColMap, loopRowVar]);
  // Pick the rows file for for-each-row mode: format + columns/keys come
  // from a real preview so the mapping below matches the file.
  const pickLoopFile = async () => {
    setLoopPicking(true);
    try {
      const path = await tryOpenFilePicker("Data", ["txt", "csv", "json", "xlsx", "xls"]);
      if (!path) return;
      await inspectLoopFile(path);
    } finally {
      setLoopPicking(false);
    }
  };
  const [showLoopWorkspace, setShowLoopWorkspace] = useState(false);
  const inspectLoopFile = async (path: string) => {
    setLoopFilePath(path);
    const base = path.split(/[/\\]/).pop() ?? path;
    setLoopFileName(base);
    const ext = base.split(".").pop()?.toLowerCase() ?? "txt";
    try {
      const pv = await filePreview(path);
      const format = (
        pv.format === "xlsx" || pv.format === "csv" || pv.format === "json"
          ? pv.format
          : ext === "csv"
            ? "csv"
            : ext === "json"
              ? "json"
              : ext === "xlsx" || ext === "xls"
                ? "xlsx"
                : "txt"
      ) as typeof loopFormat;
      setLoopFormat(format);
      if (format === "csv" || format === "xlsx") {
        const headers = splitCsvLine(pv.content.split(/\r?\n/)[0] ?? "").filter(Boolean);
        setLoopFields(headers);
        const init: Record<string, string> = {};
        headers.forEach((h) => (init[h] = ""));
        setLoopColMap(init);
      } else if (format === "json") {
        try {
          const parsed = JSON.parse(pv.content) as unknown;
          const first =
            Array.isArray(parsed) && parsed[0] && typeof parsed[0] === "object"
              ? (parsed[0] as Record<string, unknown>)
              : null;
          const keys = first ? Object.keys(first) : [];
          setLoopFields(keys);
          const init: Record<string, string> = {};
          keys.forEach((k) => (init[k] = ""));
          setLoopColMap(init);
        } catch {
          setLoopFields([]);
          setLoopColMap({});
        }
      } else {
        setLoopFields([]);
        setLoopColMap({});
      }
    } catch {
      setLoopFilePath(path);
    }
  };
  const [loopSource, setLoopSource] = useState<HumanCondition["source"]>(
    initial?.condition?.source ?? "variable",
  );
  const [loopOperator, setLoopOperator] = useState<HumanCondition["operator"]>(
    initial?.condition?.operator ?? "equals",
  );
  const [loopExpected, setLoopExpected] = useState(initial?.condition?.expected ?? "");
  const [loopCheckVar, setLoopCheckVar] = useState(
    initial?.condition?.source === "variable" ? (initial?.condition?.selector ?? "") : "",
  );
  const [tag, setTag] = useState(
    initial?.kind === "tabOpen" ? (initial?.value ?? initial?.meta?.tag ?? "") : "",
  );
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const [staging, setStaging] = useState(false);
  const [busy, setBusy] = useState(false);
  // Stage an OS-picked file into the AI workspace; the step stores the
  // workspace name so replay (and AI upload calls) resolve it by name.
  const stagePickedFile = async () => {
    let picked: string | null = null;
    try {
      const mod: unknown = await import("@tauri-apps/plugin-dialog");
      const dlg = mod as { open: (opts: unknown) => Promise<string | string[] | null> };
      const res = await dlg.open({ multiple: false });
      picked = Array.isArray(res) ? (res[0] ?? null) : res;
    } catch {
      picked = null;
    }
    if (!picked) return;
    setStaging(true);
    try {
      const staged = await stageUploadFile(picked);
      setValue(staged.name);
      if (staged.name) setSelectedVar("");
      toast("success", `Staged ${staged.name} for upload`);
    } catch (e) {
      toast("error", `Could not stage file: ${String((e as Error)?.message ?? e).slice(0, 160)}`);
    } finally {
      setStaging(false);
    }
  };
  // Per-step resilience ("if this step gets stuck") — same controls in add
  // and edit; defaults stay silent in saved data.
  const [onStuck, setOnStuck] = useState<OnStuck>(initial?.resilience?.onStuck ?? "auto");
  const [skipIfMissing, setSkipIfMissing] = useState(initial?.resilience?.skipIfMissing ?? false);
  const [settle, setSettle] = useState((initial?.resilience?.settleBeforeMs ?? 0) > 0);
  // Live <select> options for the picked dropdown (select steps). Refreshed
  // whenever the pick changes; choosing one sets the step value exactly, so
  // the option always matches at replay. Falls back to typing when unreadable.
  const [selectOptions, setSelectOptions] = useState<Array<{ value: string; label: string }>>([]);
  useEffect(() => {
    if (kind !== "select" || !pick || !sessionId || !pageId) {
      setSelectOptions([]);
      return;
    }
    let cancelled = false;
    (async () => {
      try {
        const script = `(() => { ${SHADOW_RESOLVE_JS} const el = __keresResolveEl(${JSON.stringify(pick.selector)}); if (!el) return "[]"; let sel = el; if (sel.tagName !== "SELECT" && sel.shadowRoot) { sel = sel.shadowRoot.querySelector("select"); } if (!sel || sel.tagName !== "SELECT") return "[]"; return JSON.stringify(Array.from(sel.options).map((o) => ({ value: o.value, label: (o.text || o.value || "").trim() })) ); })()`;
        const res = await runAutomation(sessionId, { type: "evaluate", pageId, script });
        const parsed = parseEvaluateData(res.data);
        const list = Array.isArray(parsed) ? parsed : [];
        if (!cancelled) {
          setSelectOptions(
            list
              .filter((o): o is { value: unknown; label: unknown } => !!o && typeof o === "object")
              .map((o) => ({
                value: String((o as { value: unknown }).value ?? ""),
                label: String((o as { label: unknown }).label ?? ""),
              }))
              .filter((o) => o.value || o.label),
          );
        }
      } catch {
        if (!cancelled) setSelectOptions([]);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [kind, pick, sessionId, pageId]);
  const [liveTabs, setLiveTabs] = useState<Array<{ pageId: string; url: string; title: string }>>(
    [],
  );
  const isTabKind = kind === "tabOpen" || kind === "tabSwitch" || kind === "tabClose";
  const needsPick = [
    "click",
    "doubleClick",
    "hover",
    "fill",
    "type",
    "select",
    "upload",
    ...(kind === "screenshot" && shotMode === "element" ? ["screenshot"] : []),
    ...(copyNeedsPick ? ["clipboardCopy"] : []),
    ...(pasteNeedsPick ? ["clipboardPaste"] : []),
  ].includes(kind);
  const needsValueVar = ["fill", "type", "select"].includes(kind);
  const canLive = Boolean(sessionId);
  useEffect(() => {
    if (!sessionId || !isTabKind) return;
    let cancelled = false;
    (async () => {
      try {
        const pages = await listPages(sessionId);
        if (!cancelled) setLiveTabs(pages as unknown as typeof liveTabs);
      } catch {
        /* ignore */
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [sessionId, kind, isTabKind]);
  const tabOptions = useMemo(() => {
    const map = new Map<string, { value: string; label: string; pageId: string; url: string }>();
    for (const [pid, nm] of Object.entries(draft.tabNames)) {
      const key = nm.toLowerCase();
      if (!map.has(key)) {
        const live = liveTabs.find((t) => t.pageId === pid);
        let suffix = pid.slice(0, 6);
        if (live) {
          try {
            const u = new URL(live.url);
            suffix = u.hostname;
          } catch {
            suffix = live.url.slice(0, 24);
          }
        }
        map.set(key, {
          value: nm,
          label: `${nm} — ${suffix}`,
          pageId: pid,
          url: live?.url ?? "",
        });
      }
    }
    liveTabs.forEach((t, idx) => {
      const draftName = draft.tabNames[t.pageId];
      const nm = draftName ?? (t.title?.trim() ? t.title.trim().slice(0, 24) : `Tab ${idx + 1}`);
      const key = nm.toLowerCase();
      if (!map.has(key)) {
        let suffix = "";
        try {
          const u = new URL(t.url);
          suffix = u.hostname;
        } catch {
          suffix = t.url.slice(0, 24);
        }
        map.set(key, { value: nm, label: `${nm} — ${suffix}`, pageId: t.pageId, url: t.url });
      }
    });
    const syn = Array.from(
      new Set(
        draft.steps
          .filter((s) => s.kind === "tabOpen")
          .map((s) => (s.meta["tag"] ?? s.value) as string | null)
          .filter(Boolean) as string[],
      ),
    );
    syn.forEach((nm) => {
      const key = nm.toLowerCase();
      if (!map.has(key)) map.set(key, { value: nm, label: nm, pageId: "", url: "" });
    });
    return Array.from(map.values());
  }, [draft.tabNames, draft.steps, liveTabs]);
  // Resolve a picked tab name to its live page id — exact draft name first, then live tab match. No arbitrary fallback.
  const resolveTabPageId = useCallback(
    (hint: string): string | null => {
      const lower = hint.toLowerCase();
      const entry = Object.entries(draft.tabNames).find(([, nm]) => nm.toLowerCase() === lower);
      if (entry) return entry[0];
      const live = liveTabs.find(
        (t) =>
          t.title.toLowerCase().includes(lower) ||
          t.url.toLowerCase().includes(lower) ||
          t.pageId.toLowerCase().includes(lower),
      );
      return live ? live.pageId : null;
    },
    [draft.tabNames, liveTabs],
  );
  const handlePick = async () => {
    if (!sessionId || !pageId) {
      toast("error", "Start the browser to pick");
      return;
    }
    setPicking(true);
    const r = await pickOnPage(sessionId, pageId);
    setPicking(false);
    if (r) {
      setPick(r);
      toast("success", `Picked ${r.tag} — "${r.text.slice(0, 40)}"`);
    } else toast("error", "Pick cancelled");
  };
  // combined value: if variable selected use {{var}}, else raw value
  const resolvedValue = useMemo(() => {
    if (needsValueVar && selectedVar) return `{{${selectedVar}}}`;
    return value;
  }, [needsValueVar, selectedVar, value]);
  // Mirrors an element-based / input step into the live browser so the recorder feels
  // seamless. Resolves {{variables}} from the draft's live values. Capture is suppressed
  // around the action so it is not re-recorded as a duplicate step.
  const mirrorElementAction = useCallback(async (): Promise<void> => {
    if (!canLive || !sessionId || !pageId) {
      console.log("[HumanRecorder mirror] skip", { canLive, sessionId, pageId, kind });
      return;
    }
    const finalValue = resolveVars(resolvedValue || "", draft.varValues);
    console.log("[HumanRecorder mirror]", {
      kind,
      pageId,
      selector: pick?.selector,
      finalValue,
      resolvedValue,
      varValues: draft.varValues,
    });
    const sel = pick?.selector;
    let op: AutomationOperation | null = null;
    // Mirror with the same semantic preference replay uses: a structured
    // locator when the pick qualifies, plain CSS otherwise. Frame picks
    // mirror inside their iframe — the same wrapper replay applies.
    const semLoc = pick ? (semanticLocator(pick) ?? null) : null;
    if (sel && ["click", "doubleClick", "hover", "fill", "type", "select"].includes(kind)) {
      const inner: Locator = semLoc ?? { type: "css", selector: sel };
      const target: ElementTarget = pick?.frameSelector
        ? { type: "frame", frame: { type: "css", selector: pick.frameSelector }, locator: inner }
        : { type: "locator", locator: inner };
      if (kind === "click") op = { type: "click", pageId, target };
      else if (kind === "doubleClick") op = { type: "doubleClick", pageId, target };
      else if (kind === "hover") op = { type: "hover", pageId, target };
      else if (kind === "fill") op = { type: "fill", pageId, target, value: finalValue };
      else if (kind === "type") op = { type: "type", pageId, target, text: finalValue };
      else if (kind === "select")
        op = { type: "selectOption", pageId, target, values: [finalValue] };
    } else if (kind === "press" && (key || value)) {
      const target: ElementTarget = { type: "locator", locator: { type: "css", selector: "body" } };
      op = { type: "press", pageId, target, key: key || value || "" };
    } else if (kind === "scroll" && value) {
      const y = parseInt(value, 10);
      if (!Number.isNaN(y)) op = { type: "scroll", pageId, x: 0, y };
    }
    if (!op) {
      console.log("[HumanRecorder mirror] no op for", { kind, sel, hasPick: !!pick });
      return;
    }
    console.log("[HumanRecorder mirror] executing", op);
    try {
      try {
        await runAutomation(sessionId, {
          type: "evaluate",
          pageId,
          script: "(() => { window.__keresSuppressCapture = true; return 'ok'; })()",
        });
      } catch {
        /* ignore */
      }
      await runAutomation(sessionId, op);
      console.log("[HumanRecorder mirror] success", { kind, pageId });
    } catch (e) {
      console.error("[HumanRecorder mirror] failed", {
        kind,
        pageId,
        error: String((e as Error)?.message ?? e),
      });
      toast(
        "error",
        `${KIND_LABEL[kind]} live failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`,
      );
    } finally {
      try {
        await runAutomation(sessionId, {
          type: "evaluate",
          pageId,
          script: "(() => { window.__keresSuppressCapture = false; return 'ok'; })()",
        });
      } catch {
        /* ignore */
      }
    }
  }, [canLive, sessionId, pageId, kind, pick, resolvedValue, key, value, draft.varValues]);
  // Frame picks mirror inside their iframe — the same wrapper replay
  // applies, so record-time and replay-time resolve identically.
  const frameTarget = useCallback(
    (locator: Locator): ElementTarget =>
      pick?.frameSelector
        ? { type: "frame", frame: { type: "css", selector: pick.frameSelector }, locator }
        : { type: "locator", locator },
    [pick],
  );
  // Live copy: read the text exactly like replay does (picked element,
  // saved highlight, live selection, whole page) and put it on the OS
  // clipboard NOW — plus into the step's variable when one is named — so
  // what the user just copied is really copied, not only at replay.
  const mirrorClipboardCopy = useCallback(async (): Promise<void> => {
    if (!sessionId || !pageId) return;
    const semLoc = pick ? (semanticLocator(pick) ?? null) : null;
    const target: ElementTarget = frameTarget(
      semLoc ?? { type: "css", selector: pick?.selector ?? "body" },
    );
    try {
      let text = "";
      if (copySource === "element" && pick?.selector) {
        const res = await runAutomation(sessionId, { type: "getText", pageId, target });
        const parsed = parseEvaluateData(res.data);
        text = typeof parsed === "string" ? parsed : JSON.stringify(parsed ?? "");
      } else if (copySource === "selection" && copyText.trim()) {
        // Already captured live by "Capture highlight" — that IS the text.
        text = copyText;
      } else {
        const script =
          copySource === "page"
            ? "(() => { const t = document.body ? document.body.innerText : ''; return (t || '').slice(0, 15000); })()"
            : "(() => { try { const s = window.getSelection ? window.getSelection().toString() : ''; if (s && s.trim()) return s.slice(0, 15000); } catch (e) {} const t = document.body ? document.body.innerText : ''; return (t || '').slice(0, 15000); })()";
        const res = await runAutomation(sessionId, { type: "evaluate", pageId, script });
        const parsed = parseEvaluateData(res.data);
        text = typeof parsed === "string" ? parsed : "";
      }
      if (!text.trim()) {
        toast("error", "Nothing to copy — highlight text on the page first.");
        return;
      }
      await writeClipboardText(text);
      if (copyVar.trim()) draft.setVarValues({ ...draft.varValues, [copyVar.trim()]: text });
      const chars = text.trim().length;
      toast(
        "success",
        `Copied ${chars} character${chars === 1 ? "" : "s"} — on the clipboard now.`,
      );
    } catch (e) {
      toast("error", `Copy live failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`);
    }
  }, [sessionId, pageId, pick, copySource, copyText, copyVar, draft, frameTarget]);
  // Live paste: take the OS clipboard (falling back to the step's baked-in
  // value, exactly like replay) and put it into the destination NOW.
  const mirrorClipboardPaste = useCallback(async (): Promise<void> => {
    if (!sessionId || !pageId) return;
    try {
      const clip = await readClipboardText().catch(() => null);
      const fallback = resolveVars(resolvedValue || value || "", draft.varValues);
      const text = clip?.trim() ? clip : fallback;
      if (!text) {
        toast("error", "Clipboard is empty — copy something first or set a value.");
        return;
      }
      if (pasteDest === "variable") {
        if (pasteVar.trim()) {
          draft.setVarValues({ ...draft.varValues, [pasteVar.trim()]: text });
          toast(
            "success",
            `Saved ${text.length} character${text.length === 1 ? "" : "s"} into “${pasteVar.trim()}”.`,
          );
        }
        return;
      }
      const semLoc = pick ? (semanticLocator(pick) ?? null) : null;
      if (pasteDest === "element" && pick?.selector) {
        const target: ElementTarget = frameTarget(
          semLoc ?? { type: "css", selector: pick.selector },
        );
        await runAutomation(sessionId, { type: "fill", pageId, target, value: text });
      } else {
        try {
          await runAutomation(sessionId, { type: "insertText", pageId, text });
        } catch {
          const target: ElementTarget = {
            type: "locator",
            locator: { type: "css", selector: "body" },
          };
          await runAutomation(sessionId, { type: "fill", pageId, target, value: text });
        }
      }
      toast(
        "success",
        `Pasted ${text.length} character${text.length === 1 ? "" : "s"} into the page.`,
      );
    } catch (e) {
      toast("error", `Paste live failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`);
    }
  }, [sessionId, pageId, pick, pasteDest, pasteVar, resolvedValue, value, draft, frameTarget]);
  // Live upload: attach the staged workspace file to the picked file input
  // NOW (same resolver replay uses, so record and replay never disagree).
  const mirrorUpload = useCallback(async (): Promise<void> => {
    if (!sessionId || !pageId || !pick?.selector || !value.trim()) return;
    try {
      const abs = await resolveUploadPath(value.trim());
      const semLoc = semanticLocator(pick) ?? null;
      const target: ElementTarget = frameTarget(semLoc ?? { type: "css", selector: pick.selector });
      await runAutomation(sessionId, { type: "setInputFiles", pageId, target, files: [abs] });
      toast("success", `Attached “${value.trim()}” to the picked file input.`);
    } catch (e) {
      toast("error", `Upload live failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`);
    }
  }, [sessionId, pageId, pick, value, frameTarget]);
  return (
    <Modal
      open
      onClose={onClose}
      title={isEdit ? `Edit step — ${KIND_LABEL[initial?.kind ?? kind]}` : "Add step"}
    >
      <div className="space-y-3">
        <label className="block text-xs font-medium text-text">
          What to do
          <select
            value={kind}
            onChange={(e) => {
              const next = e.target.value as HumanStepKind;
              if (routeEditor(next)) return;
              setKind(next);
              setPick(null);
              setValue("");
              setSelectedVar("");
            }}
            className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            <optgroup label="Standard tools">
              {ADD_PICKER_KINDS.filter((k) => STANDARD_TOOL_KINDS.includes(k)).map((k) => (
                <option key={k} value={k}>
                  {KIND_LABEL[k]}
                </option>
              ))}
            </optgroup>
            <optgroup label="Advanced tools">
              {ADD_PICKER_KINDS.filter((k) => ADVANCED_TOOL_KINDS.includes(k)).map((k) => (
                <option key={k} value={k}>
                  {KIND_LABEL[k]}
                </option>
              ))}
            </optgroup>
          </select>
        </label>
        {needsPick ? (
          <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
            <p className="text-xs font-medium text-text">Pick what to {kind} on the page</p>
            {!pick ? (
              <>
                {isEdit && initial?.selector ? (
                  <div className="rounded-lg border border-line bg-surface px-3 py-2">
                    <p className="text-[11px] text-faint">Current target</p>
                    <TargetLine step={initial} />
                  </div>
                ) : null}
                <Button
                  variant="primary"
                  size="sm"
                  onClick={() => void handlePick()}
                  disabled={picking || !canLive}
                  className="w-full"
                >
                  <MousePointer2 size={12} />{" "}
                  {picking
                    ? "Move mouse & click on page…"
                    : isEdit && initial?.selector
                      ? "Pick again to replace the target"
                      : "Pick on page — hover then click"}
                </Button>
              </>
            ) : (
              <div className="rounded-lg border border-line bg-surface px-3 py-2">
                <PickTarget pick={pick} />
                {(pick.selector === "body" || pick.selector === "html") &&
                (kind === "clipboardCopy" || kind === "extract") ? (
                  <p className="mt-1 text-[11px] text-brand-500">
                    Picked the whole page body — replay copies everything inside it. For the full
                    page text, “Whole page” is the sturdier choice.
                  </p>
                ) : null}
                <div className="mt-2 flex gap-2">
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => void handlePick()}
                    disabled={picking}
                  >
                    Pick again
                  </Button>
                  <Button variant="ghost" size="sm" onClick={() => setPick(null)}>
                    Clear
                  </Button>
                </div>
              </div>
            )}
            <p className="text-[11px] text-faint">No selectors to type.</p>
          </div>
        ) : null}
        {kind === "navigate" ? (
          <>
            <Input
              placeholder="https://example.com?id={{id}}"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
            />
            <p className="text-[11px] text-faint">
              Parts that change go in {"{{braces}}"} — e.g.{" "}
              <code className="rounded bg-surface2 px-1">?id={"{{id}}"}</code> — and the run fills
              them in. Pick a saved value below.
            </p>
            <ValueAssist
              variables={variables}
              onInsertVar={(token) =>
                setUrl((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
              }
            />
          </>
        ) : null}
        {kind === "tabOpen" ? (
          <>
            <Input
              placeholder="https://example.com?id={{id}}  (new tab URL)"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
            />
            <p className="text-[11px] text-faint">
              Parts that change go in {"{{braces}}"}. Pick a saved value below.
            </p>
            <ValueAssist
              variables={variables}
              onInsertVar={(token) =>
                setUrl((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
              }
            />
            <Input
              placeholder="Tab name — e.g. inbox (auto: tab1, tab2 if empty)"
              value={tag}
              onChange={(e) => setTag(e.target.value)}
            />
            {canLive ? (
              <p className="text-[11px] text-faint">
                Will open live and be named {tag.trim() || `tab${draft.nextTabIndex}`}.
              </p>
            ) : null}
          </>
        ) : null}
        {kind === "tabSwitch" ? (
          <div className="space-y-2">
            <label className="block text-xs font-medium text-text">Switch to tab</label>
            <select
              value={value}
              onChange={(e) => setValue(e.target.value)}
              className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
            >
              <option value="">Choose a tab…</option>
              {tabOptions.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </select>
            {canLive ? (
              <p className="text-[11px] text-faint">
                Recorder will follow the tab switch live and stay there even if you click elsewhere
                in the browser.
              </p>
            ) : null}
          </div>
        ) : null}
        {kind === "tabClose" ? (
          <div className="space-y-2">
            <label className="block text-xs font-medium text-text">Close tab</label>
            <select
              value={value}
              onChange={(e) => setValue(e.target.value)}
              className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
            >
              <option value="">Choose a tab…</option>
              {tabOptions.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </select>
          </div>
        ) : null}
        {kind === "setVariable" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">
              Set a variable the recorder will use later
            </p>
            <VariableSelect
              value={selectedVar}
              onChange={setSelectedVar}
              variables={variables}
              placeholder="Variable to set (choose or create)"
            />
            <div className="flex items-center gap-2 text-[11px] text-faint">
              <span className="flex-1 border-t border-line" /> value (any text — even whole pages){" "}
              <span className="flex-1 border-t border-line" />
            </div>
            <textarea
              placeholder={
                selectedVar
                  ? `Value for “${selectedVar}” — can use another saved value`
                  : "Value — e.g. hello"
              }
              value={value}
              onChange={(e) => setValue(e.target.value)}
              rows={3}
              className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
            />
            <ValueAssist
              variables={variables}
              onInsertVar={(token) =>
                setValue((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
              }
            />
            {selectedVar ? (
              <p className="text-[11px] text-faint">
                Will save the value as “{selectedVar}” for later steps.
              </p>
            ) : null}
          </div>
        ) : null}
        {needsValueVar ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Value to {kind}</p>
            {kind === "select" && selectOptions.length > 0 ? (
              <label className="block text-xs font-medium text-text">
                Choose the option from the dropdown
                <select
                  value={value}
                  onChange={(e) => {
                    setValue(e.target.value);
                    if (e.target.value) setSelectedVar("");
                  }}
                  className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
                >
                  <option value="">Choose an option…</option>
                  {selectOptions.map((o, i) => (
                    <option key={`${o.value}-${i}`} value={o.value || o.label}>
                      {o.label || o.value}
                    </option>
                  ))}
                </select>
              </label>
            ) : null}
            {selectedVar ? (
              <p className="flex items-center gap-2 rounded-lg border border-line bg-surface2 px-3 py-2 text-xs text-text">
                Using the saved value <strong>“{selectedVar}”</strong> at replay
                <button
                  type="button"
                  onClick={() => setSelectedVar("")}
                  className="ml-auto text-faint hover:text-text"
                  aria-label="Type a value instead"
                >
                  ×
                </button>
              </p>
            ) : (
              <>
                {variables.length > 0 ? (
                  <VariableSelect
                    value={selectedVar}
                    onChange={setSelectedVar}
                    variables={variables}
                    placeholder="Choose a variable for the value"
                  />
                ) : null}
                <div className="flex items-center gap-2 text-[11px] text-faint">
                  <span className="flex-1 border-t border-line" /> or type{" "}
                  <span className="flex-1 border-t border-line" />
                </div>
                <Input
                  placeholder="Type a value"
                  value={value}
                  onChange={(e) => {
                    setValue(e.target.value);
                    if (e.target.value) setSelectedVar("");
                  }}
                />
                <ValueAssist
                  variables={variables}
                  onInsertVar={(token) => {
                    setValue((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`));
                    setSelectedVar("");
                  }}
                />
                <UnknownVarsHint
                  text={value}
                  variables={variables}
                  onFix={(token, suggestion) => {
                    const re = new RegExp(`\\{\\{\\s*${token}\\s*\\}\\}`, "g");
                    setValue((prev) => prev.replace(re, `{{${suggestion}}}`));
                    setSelectedVar("");
                  }}
                />
              </>
            )}
          </div>
        ) : null}
        {kind === "screenshot" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Screenshot</p>
            <div className="grid grid-cols-2 gap-2">
              <label className="block text-[11px] text-muted">
                Capture
                <select
                  value={shotMode}
                  onChange={(e) =>
                    setShotMode(e.target.value as "viewport" | "fullPage" | "element")
                  }
                  className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
                >
                  <option value="viewport">Visible viewport</option>
                  <option value="fullPage">Full page</option>
                  <option value="element">Picked element</option>
                </select>
              </label>
              <label className="block text-[11px] text-muted">
                Format
                <select
                  value={shotFormat}
                  onChange={(e) => setShotFormat(e.target.value as "png" | "jpeg")}
                  className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
                >
                  <option value="png">PNG</option>
                  <option value="jpeg">JPEG</option>
                </select>
              </label>
            </div>
            <label className="block text-[11px] text-muted">
              File name (optional)
              <Input
                value={shotName}
                onChange={(e) => setShotName(e.target.value)}
                placeholder={`step-${initial?.seq ?? "new"}`}
              />
            </label>
            <label className="block text-[11px] text-muted">
              Save the path into a variable (optional)
              <Input
                value={shotVar}
                onChange={(e) => setShotVar(e.target.value)}
                placeholder="e.g. shot"
              />
            </label>
            <p className="text-[11px] text-faint">
              Saved under Saved files &rarr; screenshots. Use Save a copy on the file to export it.
            </p>
            {shotMode === "element" ? (
              <p className="text-[11px] text-brand-500">
                Pick the element below; replay captures just that element.
              </p>
            ) : null}
          </div>
        ) : null}
        {kind === "upload" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">File to upload</p>
            <div className="flex gap-2">
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void stagePickedFile()}
                disabled={staging}
              >
                {staging ? "Staging…" : "Choose file…"}
              </Button>
              <Input
                placeholder="Workspace file name — e.g. resume.pdf"
                value={value}
                onChange={(e) => setValue(e.target.value)}
                className="flex-1"
              />
            </div>
            <ValueAssist
              variables={variables}
              onInsertVar={(token) =>
                setValue((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
              }
            />
            {value ? (
              <p className="text-[11px] text-faint">
                Will upload “{value}” from the AI workspace at replay. Pick a new file to re-stage
                it.
              </p>
            ) : (
              <p className="text-[11px] text-faint">
                Pick a file from your computer — it is copied into the AI workspace so the browser
                can attach it.
              </p>
            )}
          </div>
        ) : null}
        {kind === "clipboardCopy" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">What to copy</p>
            <div className="flex flex-wrap gap-4 text-xs">
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="radio"
                  checked={copySource === "selection"}
                  onChange={() => setCopySource("selection")}
                  className="accent-brand-500"
                />
                Highlighted text
              </label>
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="radio"
                  checked={copySource === "element"}
                  onChange={() => setCopySource("element")}
                  className="accent-brand-500"
                />
                Picked element
              </label>
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="radio"
                  checked={copySource === "page"}
                  onChange={() => setCopySource("page")}
                  className="accent-brand-500"
                />
                Whole page
              </label>
            </div>
            <p className="text-[11px] text-faint">
              {copySource === "selection"
                ? "Save the highlight below and replay re-selects the exact text. Without a saved highlight it copies whatever is selected when the step runs."
                : copySource === "element"
                  ? "Pick the element whose text to copy."
                  : "Copies the whole visible page text (up to 15k chars)."}
            </p>
            {copySource === "selection" ? (
              copyText ? (
                <p className="flex items-center gap-2 rounded-lg border border-line bg-surface2 px-3 py-2 text-xs text-text">
                  <span className="min-w-0 flex-1 truncate" title={copyText}>
                    Saved highlight: “{copyText.slice(0, 80)}
                    {copyText.length > 80 ? "…" : ""}”
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      setCopyText("");
                      setCopySelector("");
                    }}
                    className="ml-auto shrink-0 text-faint hover:text-text"
                    aria-label="Clear the saved highlight"
                  >
                    ×
                  </button>
                </p>
              ) : (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => void captureHighlight()}
                  disabled={capturing || !sessionId}
                  className="w-full"
                >
                  <MousePointer2 size={12} />{" "}
                  {capturing ? "Reading…" : "Save the text highlighted on the page now"}
                </Button>
              )
            ) : null}
            <VariableSelect
              value={copyVar}
              onChange={setCopyVar}
              variables={variables}
              placeholder="Also save into a variable (optional)"
            />
            {copyVar ? (
              <p className="text-[11px] text-faint">
                Copied text is also saved as “{copyVar}” for later steps.
              </p>
            ) : null}
          </div>
        ) : null}
        {kind === "clipboardPaste" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Where to paste</p>
            <div className="flex flex-wrap gap-4 text-xs">
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="radio"
                  checked={pasteDest === "focused"}
                  onChange={() => setPasteDest("focused")}
                  className="accent-brand-500"
                />
                Focused field
              </label>
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="radio"
                  checked={pasteDest === "element"}
                  onChange={() => setPasteDest("element")}
                  className="accent-brand-500"
                />
                Picked element
              </label>
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="radio"
                  checked={pasteDest === "variable"}
                  onChange={() => setPasteDest("variable")}
                  className="accent-brand-500"
                />
                Into a variable
              </label>
            </div>
            {pasteDest === "variable" ? (
              <>
                <VariableSelect
                  value={pasteVar}
                  onChange={setPasteVar}
                  variables={variables}
                  placeholder="Variable to save the clipboard into"
                />
                <p className="text-[11px] text-faint">
                  No page interaction — the clipboard text is saved as “{pasteVar || "…"}”.
                  Variables hold whole pages, so large pastes are fine.
                </p>
              </>
            ) : (
              <>
                <Input
                  placeholder="Fallback value if clipboard is empty — e.g. {{Name}}"
                  value={value}
                  onChange={(e) => setValue(e.target.value)}
                />
                <ValueAssist
                  variables={variables}
                  onInsertVar={(token) =>
                    setValue((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
                  }
                />
              </>
            )}
          </div>
        ) : null}
        {kind === "press" ? (
          <>
            <Input
              placeholder="Key — e.g. Enter, Tab, Ctrl+V"
              value={key}
              onChange={(e) => setKey(e.target.value)}
            />
            <ValueAssist
              variables={variables}
              onInsertVar={(token) =>
                setKey((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
              }
            />
          </>
        ) : null}
        {kind === "wait" ? (
          <div className="flex items-center gap-2">
            <Input
              placeholder="Seconds — e.g. 2"
              value={value}
              onChange={(e) => setValue(e.target.value.replace(/[^\d.]/g, ""))}
              className="w-28"
            />
            <span className="text-xs text-muted">seconds (sleep)</span>
          </div>
        ) : null}
        {kind === "script" ? (
          <ScriptStepEditor
            ref={scriptEditorRef}
            initialSource={scriptFrag?.source}
            initialVariable={scriptFrag?.variable}
            initialHash={scriptFrag?.hash}
            initialBatch={scriptFrag?.batch ?? null}
            variables={variables}
            varValues={draft.varValues}
            sessionId={sessionId}
            pageId={pageId}
            profileId={profileId}
            onChange={(frag) => setScriptFrag(frag)}
          />
        ) : null}
        {kind === "runRecording" ? (
          <RunRecordingFields
            initial={initial?.kind === "runRecording" ? initial : null}
            onSelect={setSubFlow}
          />
        ) : null}
        {kind === "loop" ? (
          <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
            <div className="flex flex-wrap gap-4 text-xs">
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="radio"
                  checked={loopMode === "rows"}
                  onChange={() => setLoopMode("rows")}
                  className="accent-brand-500"
                />
                For each row in a file
              </label>
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="radio"
                  checked={loopMode === "count"}
                  onChange={() => setLoopMode("count")}
                  className="accent-brand-500"
                />
                Repeat N times
              </label>
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="radio"
                  checked={loopMode === "while"}
                  onChange={() => setLoopMode("while")}
                  className="accent-brand-500"
                />
                Repeat while
              </label>
            </div>
            {loopMode === "rows" ? (
              <div className="space-y-2">
                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => void pickLoopFile()}
                    disabled={loopPicking}
                  >
                    {loopPicking ? "Picking…" : "Choose file…"}
                  </Button>
                  <Button size="sm" variant="secondary" onClick={() => setShowLoopWorkspace(true)}>
                    Browse saved
                  </Button>
                  <span className="min-w-0 flex-1 truncate text-xs text-muted" title={loopFilePath}>
                    {loopFileName || "No file chosen — txt, csv, json, or Excel"}
                  </span>
                </div>
                {showLoopWorkspace ? (
                  <WorkspaceFilePicker
                    onPick={(abs) => {
                      setShowLoopWorkspace(false);
                      void inspectLoopFile(abs);
                    }}
                    onClose={() => setShowLoopWorkspace(false)}
                    title="Choose the rows file"
                  />
                ) : null}
                {loopMapped ? (
                  <p className="rounded-lg border border-line bg-surface px-3 py-2 text-[11px] text-faint">
                    {loopMapped.totalRows} row{loopMapped.totalRows === 1 ? "" : "s"} will run the
                    steps below
                    {loopMapped.boundVars.length
                      ? ` — each pass fills ${loopMapped.boundVars.join(", ")}`
                      : ""}
                    .
                  </p>
                ) : null}
                {loopFormat === "txt" ? (
                  <label className="flex items-center gap-2 text-xs text-muted">
                    Each line goes into
                    <Input
                      value={loopRowVar}
                      onChange={(e) =>
                        setLoopRowVar(e.target.value.replace(/[^A-Za-z0-9_]/g, "") || "row")
                      }
                      placeholder="row"
                      className="w-28"
                    />
                  </label>
                ) : loopFields.length ? (
                  <div className="space-y-1">
                    <p className="text-[11px] text-faint">
                      Each row fills these saved values — rename freely, blank means “use the column
                      name”.
                    </p>
                    {loopFields.map((field) => (
                      <div key={field} className="flex items-center gap-2">
                        <code className="w-28 shrink-0 truncate rounded bg-surface px-2 py-1 text-[11px] text-text">
                          {field}
                        </code>
                        <span className="text-[11px] text-faint">to</span>
                        <Input
                          value={loopColMap[field] ?? ""}
                          onChange={(e) =>
                            setLoopColMap((prev) => ({
                              ...prev,
                              [field]: e.target.value.replace(/[^A-Za-z0-9_]/g, ""),
                            }))
                          }
                          placeholder={field.replace(/[^A-Za-z0-9_]/g, "_") || "value"}
                          className="flex-1"
                        />
                      </div>
                    ))}
                  </div>
                ) : (
                  <p className="text-[11px] text-faint">
                    Pick a file to see its columns and name each row’s saved values.
                  </p>
                )}
              </div>
            ) : null}
            {loopMode === "count" ? (
              <div className="flex items-center gap-2">
                <Input
                  placeholder="Times — e.g. 3"
                  value={loopTimes}
                  onChange={(e) => setLoopTimes(e.target.value.replace(/[^\d]/g, ""))}
                  className="w-28"
                />
                <span className="text-xs text-muted">times (1–1000)</span>
              </div>
            ) : (
              <div className="flex flex-wrap items-center gap-2">
                <select
                  aria-label="Repeat while source"
                  value={loopSource}
                  onChange={(e) => setLoopSource(e.target.value as HumanCondition["source"])}
                  className="rounded-xl border border-line bg-surface px-2 py-2 text-xs"
                >
                  <option value="variable">saved value</option>
                  <option value="pageUrl">page URL</option>
                  <option value="pageTitle">page title</option>
                  <option value="constant">text</option>
                </select>
                {loopSource === "variable" ? (
                  <select
                    aria-label="Repeat while variable"
                    value={loopCheckVar}
                    onChange={(e) => setLoopCheckVar(e.target.value)}
                    className="max-w-32 rounded-xl border border-line bg-surface px-2 py-2 text-xs"
                  >
                    <option value="">value…</option>
                    {variables.map((v) => (
                      <option key={v} value={v}>
                        {v}
                      </option>
                    ))}
                  </select>
                ) : null}
                <select
                  aria-label="Repeat while operator"
                  value={loopOperator}
                  onChange={(e) => setLoopOperator(e.target.value as HumanCondition["operator"])}
                  className="rounded-xl border border-line bg-surface px-2 py-2 text-xs"
                >
                  <option value="equals">equals</option>
                  <option value="notEquals">is not</option>
                  <option value="contains">contains</option>
                  <option value="notContains">omits</option>
                </select>
                <Input
                  placeholder="Expected value"
                  value={loopExpected}
                  onChange={(e) => setLoopExpected(e.target.value)}
                  className="w-32"
                />
                <ValueAssist
                  variables={variables}
                  onInsertVar={(token) =>
                    setLoopExpected((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
                  }
                />
              </div>
            )}
            <p className="text-[11px] text-faint">
              Steps between this Repeat and its End repeat run in order, then repeat. Easiest: tick
              steps in the list and press Repeat — this block is built around them.
            </p>
          </div>
        ) : null}
        {kind === "loopEnd" ? (
          <p className="text-xs text-muted">
            Closes the nearest Repeat above it. Unmatched ends stop the replay with an explanation.
          </p>
        ) : null}
        {TARGET_KINDS.has(kind) ? (
          <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
            <p className="text-xs font-medium text-text">If this step gets stuck</p>
            <div className="space-y-1.5" role="radiogroup" aria-label="If this step gets stuck">
              {(
                [
                  {
                    value: "auto",
                    label: "Fix it automatically",
                    hint: "Try hard to find the target, then let AI step in once.",
                  },
                  {
                    value: "noAi",
                    label: "Try hard without AI",
                    hint: "Never spend AI on this step — stop if the target can't be found.",
                  },
                  {
                    value: "stop",
                    label: "Stop the workflow",
                    hint: "Fail immediately at this step. Strictest.",
                  },
                ] as Array<{ value: OnStuck; label: string; hint: string }>
              ).map((opt) => (
                <label
                  key={opt.value}
                  className="flex cursor-pointer items-start gap-2 rounded-lg px-1 py-0.5 hover:bg-surface"
                >
                  <input
                    type="radio"
                    name={`stuck-${isEdit ? initial?.seq : "new"}`}
                    checked={onStuck === opt.value}
                    onChange={() => setOnStuck(opt.value)}
                    className="mt-1 accent-brand-500"
                  />
                  <span>
                    <span className="block text-xs font-medium text-text">
                      {opt.label}
                      {opt.value === "auto" ? " (default)" : ""}
                    </span>
                    <span className="block text-[11px] text-faint">{opt.hint}</span>
                  </span>
                </label>
              ))}
            </div>
            <label className="flex cursor-pointer items-start gap-2 rounded-lg px-1 py-0.5 hover:bg-surface">
              <input
                type="checkbox"
                checked={skipIfMissing}
                onChange={(e) => setSkipIfMissing(e.target.checked)}
                className="mt-1 accent-brand-500"
              />
              <span>
                <span className="block text-xs font-medium text-text">
                  Skip if its target is missing
                </span>
                <span className="block text-[11px] text-faint">
                  For popups or optional bits — the run carries on without this step.
                </span>
              </span>
            </label>
            <label className="flex cursor-pointer items-start gap-2 rounded-lg px-1 py-0.5 hover:bg-surface">
              <input
                type="checkbox"
                checked={settle}
                onChange={(e) => setSettle(e.target.checked)}
                className="mt-1 accent-brand-500"
              />
              <span>
                <span className="block text-xs font-medium text-text">
                  Wait for the page to settle first
                </span>
                <span className="block text-[11px] text-faint">
                  Pauses briefly before this step on slow pages.
                </span>
              </span>
            </label>
          </div>
        ) : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={
              busy ||
              (kind === "navigate" && !url.trim()) ||
              (kind === "tabOpen" && !url.trim()) ||
              (kind === "tabSwitch" && !value.trim()) ||
              (kind === "upload" && !value.trim()) ||
              (kind === "setVariable" && !selectedVar) ||
              (kind === "script" &&
                (!scriptFrag || !scriptFrag.source.trim() || !scriptFrag.variable.trim())) ||
              (kind === "runRecording" && !subFlow) ||
              (kind === "clipboardPaste" && pasteDest === "variable" && !pasteVar.trim()) ||
              (needsPick && !pick && !(isEdit && initial?.selector))
            }
            onClick={async () => {
              setBusy(true);
              try {
                // A script step is only stored when it PROVES: the editor
                // runs it against the live values right here (there is no
                // separate Verify button to forget).
                let scriptHash = scriptFrag?.hash ?? null;
                if (kind === "script" && scriptFrag) {
                  if (scriptFrag.verifiedFor !== scriptFrag.source) {
                    const proof = await scriptEditorRef.current?.verify();
                    if (!proof?.ok) {
                      toast(
                        "error",
                        proof?.error
                          ? `The script did not verify — ${proof.error}`
                          : "The script did not verify — fix the reported problem and add it again.",
                      );
                      return;
                    }
                    scriptHash = proof.hash ?? scriptHash;
                  }
                }
                // Edit mode never touches the live browser — it only rewrites
                // the step. Add mode mirrors into the page so the step is
                // immediately visible.
                if (!isEdit && canLive && sessionId) {
                  if (kind === "tabOpen") {
                    try {
                      console.log("[HumanRecorder tabOpen] creating", {
                        tag,
                        url,
                        sessionId,
                        pageId,
                      });
                      const newPage = await createPage(sessionId);
                      console.log("[HumanRecorder tabOpen] created", {
                        newPageId: newPage.pageId,
                        tag,
                        url,
                      });
                      const resolvedTag = tag.trim() || draft.registerTab(newPage.pageId, null);
                      if (!tag.trim()) draft.registerTab(newPage.pageId, resolvedTag);
                      else draft.setTabName(newPage.pageId, tag.trim());
                      if (url.trim()) {
                        try {
                          await runAutomation(sessionId, {
                            type: "navigate",
                            pageId: newPage.pageId,
                            url: resolveVars(url.trim(), draft.varValues),
                          });
                        } catch (e) {
                          toast(
                            "error",
                            `Navigate live failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`,
                          );
                        }
                      }
                      // Follow the new tab immediately (source of truth), then show it in the browser.
                      onPageIdChange(newPage.pageId);
                      console.log("[HumanRecorder tabOpen] following", {
                        newPageId: newPage.pageId,
                      });
                      try {
                        await activatePage(sessionId, newPage.pageId);
                      } catch (e) {
                        console.warn("[HumanRecorder tabOpen] activate failed", e);
                      }
                      // also mirror capture injection
                      setTimeout(
                        () =>
                          void (async () => {
                            try {
                              const s = await getCaptureScript();
                              await runAutomation(sessionId, {
                                type: "evaluate",
                                pageId: newPage.pageId,
                                script: s,
                              });
                            } catch {
                              /* capture injection is best-effort */
                            }
                          })(),
                        400,
                      );
                    } catch (e) {
                      toast(
                        "error",
                        `Tab open live failed: ${String((e as Error)?.message ?? e).slice(0, 200)}`,
                      );
                    }
                  } else if (kind === "tabSwitch") {
                    try {
                      const pages = await listPages(sessionId);
                      const pid = resolveTabPageId(value.trim());
                      const found = pid ? (pages.find((p) => p.pageId === pid) ?? null) : null;
                      if (found) {
                        console.log("[HumanRecorder tabSwitch] switching", {
                          from: pageId,
                          to: found.pageId,
                          value,
                        });
                        onPageIdChange(found.pageId);
                        // Actually show the tab in the browser and follow it.
                        try {
                          await activatePage(sessionId, found.pageId);
                        } catch (e) {
                          console.warn("[HumanRecorder tabSwitch] activate failed", e);
                        }
                        // inject capture on new page
                        try {
                          const s = await getCaptureScript();
                          await runAutomation(sessionId, {
                            type: "evaluate",
                            pageId: found.pageId,
                            script: s,
                          });
                        } catch {
                          void 0;
                        }
                        toast(
                          "success",
                          `Switched to ${draft.tabNames[found.pageId] ?? found.title ?? found.pageId}`,
                        );
                      } else {
                        console.warn("[HumanRecorder tabSwitch] not found", {
                          value,
                          liveTabs,
                          tabNames: draft.tabNames,
                        });
                        toast("error", `Could not find tab "${value.trim()}"`);
                      }
                    } catch {
                      void 0;
                    }
                  } else if (kind === "tabClose") {
                    try {
                      // find page by exact name/URL — never fall back to closing the current page
                      const pages = await listPages(sessionId);
                      const pid = resolveTabPageId(value.trim());
                      const target = pid ? (pages.find((p) => p.pageId === pid) ?? null) : null;
                      if (target) {
                        await closePage(sessionId, target.pageId);
                        // remove from draft mapping
                        // eslint-disable-next-line @typescript-eslint/no-unused-vars
                        const { [target.pageId]: __ignored, ...rest } = draft.tabNames;
                        // can't directly mutate draft.tabNames via store setter, use setTabName? we need to delete key
                        // hack: set via direct store
                        useHumanRecorderDraft.setState({ tabNames: rest } as unknown as never);
                        try {
                          localStorage.setItem(
                            "keres-human-recorder-draft",
                            JSON.stringify({
                              ...JSON.parse(
                                localStorage.getItem("keres-human-recorder-draft") ?? "{}",
                              ),
                              tabNames: rest,
                            }),
                          );
                        } catch {
                          void 0;
                        }
                        const fresh = await listPages(sessionId);
                        onPageIdChange(fresh[0]?.pageId ?? null);
                      } else {
                        toast("error", `Could not find tab "${value.trim()}" to close`);
                      }
                    } catch {
                      void 0;
                    }
                  } else if (kind === "navigate" && pageId && url.trim()) {
                    try {
                      await runAutomation(sessionId, {
                        type: "navigate",
                        pageId,
                        url: resolveVars(url.trim(), draft.varValues),
                      });
                    } catch (e) {
                      toast(
                        "error",
                        `Navigate live failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`,
                      );
                    }
                  } else if (kind === "clipboardCopy" && pageId) {
                    await mirrorClipboardCopy();
                  } else if (kind === "clipboardPaste" && pageId) {
                    await mirrorClipboardPaste();
                  } else if (kind === "upload" && pageId) {
                    await mirrorUpload();
                  } else if (kind === "screenshot" && pageId) {
                    try {
                      const res = await runAutomation(sessionId, {
                        type: "screenshot",
                        pageId,
                        options: {
                          mode: "VIEWPORT",
                          format: "PNG",
                          quality: null,
                          fullPage: false,
                        },
                      });
                      const data = res.data as { base64?: string; format?: string } | null;
                      if (data?.base64) {
                        const ext = data.format === "JPEG" ? "jpg" : "png";
                        const stamp = new Date().toISOString().replace(/[:.]/g, "-");
                        const rel = `screenshots/authoring/${stamp}.${ext}`;
                        await writeBytesFile(rel, data.base64);
                        toast("success", `Screenshot saved to ${rel}`);
                      }
                    } catch (e) {
                      toast(
                        "error",
                        `Screenshot failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`,
                      );
                    }
                  } else if (kind !== "screenshot") {
                    // Screenshot-kind steps are captured above; nothing to mirror.
                  } else {
                    // Element-based / input actions — mirror them in the browser so the
                    // recorded step is immediately visible, resolving {{variables}} live.
                    await mirrorElementAction();
                  }
                }
                const waitMs =
                  kind === "wait" ? String(Math.round((Number(value) || 1) * 1000)) : null;
                const loopTimesClean =
                  kind === "loop" && loopMode === "count"
                    ? String(Math.min(1000, Math.max(1, Number(loopTimes) || 3)))
                    : null;
                if (kind === "loop" && loopMode === "rows" && !loopFilePath.trim()) {
                  toast("error", "Choose the file whose rows drive this repeat first.");
                  return;
                }
                const loopRowsMeta: Record<string, string> | null =
                  kind === "loop" && loopMode === "rows"
                    ? {
                        loopMode: "rows",
                        filePath: loopFilePath.trim(),
                        format: loopFormat,
                        headers: JSON.stringify(loopFields),
                        columnMap: JSON.stringify(loopColMap),
                        rowVar: loopRowVar.trim() || "row",
                      }
                    : null;
                const loopCondition: HumanCondition | null =
                  kind === "loop" && loopMode === "while"
                    ? {
                        source: loopSource,
                        selector: loopSource === "variable" ? loopCheckVar || loopExpected : null,
                        locator: null,
                        attribute: null,
                        operator: loopOperator,
                        expected: loopExpected,
                        timeoutMs: 0,
                        elseAction: null,
                        thenDo: null,
                      }
                    : null;
                const nonDefaultResilience = onStuck !== "auto" || skipIfMissing || settle;
                const step = newStep(kind, {
                  label:
                    kind === "runRecording" && subFlow
                      ? `Run “${subFlow.recordingName}”`
                      : kind === "loop" && loopMode === "rows"
                        ? `Repeat each row in ${loopFileName || loopFilePath.split(/[/\\]/).pop() || "file"}`
                        : kind === "loop" && loopMode === "count"
                          ? `Repeat ${loopTimesClean}×`
                          : kind === "loop"
                            ? `Repeat while ${loopExpected || "condition"}`
                            : undefined,
                  condition: kind === "loop" ? loopCondition : null,
                  selector: pick?.selector || initial?.selector || null,
                  // Semantic-first: replay tries this before the CSS record.
                  // A fresh pick wins; otherwise the existing locator survives.
                  locator: pick
                    ? (semanticLocator(pick) ?? initial?.locator ?? null)
                    : (initial?.locator ?? null),
                  url: url || null,
                  value:
                    kind === "press"
                      ? key || value || null
                      : kind === "tabOpen"
                        ? tag || null
                        : kind === "setVariable"
                          ? value || null
                          : kind === "wait"
                            ? waitMs
                            : kind === "clipboardCopy"
                              ? null
                              : resolvedValue || null,
                  key: key || null,
                  script:
                    kind === "script" && scriptFrag
                      ? {
                          source: scriptFrag.source,
                          version: 1,
                          verifiedOutputHash: scriptHash,
                          batch: scriptFrag.batch ?? null,
                        }
                      : null,
                  runRecording:
                    kind === "runRecording" && subFlow
                      ? {
                          recordingId: subFlow.recordingId,
                          recordingName: subFlow.recordingName,
                        }
                      : null,
                  variable:
                    kind === "screenshot"
                      ? shotVar.trim() || null
                      : kind === "setVariable"
                        ? selectedVar || null
                        : kind === "clipboardCopy"
                          ? copyVar || null
                          : kind === "clipboardPaste" && pasteDest === "variable"
                            ? pasteVar || null
                            : kind === "script"
                              ? scriptFrag?.variable.trim() || null
                              : kind === "loop" && loopMode === "rows"
                                ? (() => {
                                    const bound = Object.values(loopColMap).filter(Boolean);
                                    if (loopFormat === "txt")
                                      bound.push(loopRowVar.trim() || "row");
                                    return bound.length ? bound.join(",") : null;
                                  })()
                                : null,
                  tag: pick?.tag || initial?.tag || null,
                  text: pick?.text || initial?.text || null,
                  name: pick?.name || initial?.name || null,
                  // Frame-aware pick: the replay resolves the target inside
                  // this iframe instead of the top document. Selection
                  // copies carry their highlight's frame the same way.
                  frameSelector:
                    pick?.frameSelector ||
                    initial?.frameSelector ||
                    (kind === "clipboardCopy" && copySource === "selection" && copyFrame.trim()
                      ? copyFrame.trim()
                      : null),
                  resilience: nonDefaultResilience
                    ? { onStuck, skipIfMissing, settleBeforeMs: settle ? 2000 : 0 }
                    : (initial?.resilience ?? null),
                  meta:
                    kind === "screenshot"
                      ? {
                          mode: shotMode,
                          format: shotFormat,
                          ...(shotName.trim() ? { fileName: shotName.trim() } : {}),
                          ...(pick?.href ? { href: pick.href } : {}),
                        }
                      : kind === "tabOpen"
                        ? { tag: tag.trim() || `tab${draft.nextTabIndex - 1}` }
                        : kind === "clipboardCopy"
                          ? {
                              copySource,
                              ...(copySource === "selection" && copyText.trim()
                                ? {
                                    copyText,
                                    copySelector,
                                    ...(copyFrame.trim() ? { copyFrame: copyFrame.trim() } : {}),
                                  }
                                : {}),
                              ...(pick?.href ? { href: pick.href } : {}),
                            }
                          : kind === "clipboardPaste"
                            ? {
                                pasteDest,
                                ...(pasteDest === "variable" && pasteVar
                                  ? { variable: pasteVar }
                                  : {}),
                                ...(pick?.href ? { href: pick.href } : {}),
                              }
                            : kind === "setVariable"
                              ? { variable: selectedVar || "" }
                              : kind === "runRecording" && subFlow
                                ? {
                                    recordingId: subFlow.recordingId,
                                    recordingName: subFlow.recordingName,
                                  }
                                : kind === "wait"
                                  ? { ms: waitMs ?? "1000", seconds: value || "1" }
                                  : kind === "loop" && loopRowsMeta
                                    ? loopRowsMeta
                                    : kind === "loop" && loopTimesClean
                                      ? { times: loopTimesClean }
                                      : pick?.href
                                        ? { href: pick.href }
                                        : kind === "tabSwitch" || kind === "tabClose"
                                          ? {
                                              target: value,
                                              ...(tabOptions.find((o) => o.value === value)?.url
                                                ? {
                                                    targetUrl: tabOptions.find(
                                                      (o) => o.value === value,
                                                    )!.url,
                                                  }
                                                : {}),
                                            }
                                          : {},
                });
                onAdd(step);
                // Set-variable steps seed the draft's live values so later
                // steps resolve {{it}} while building — same as replay order.
                if (!isEdit && kind === "setVariable" && selectedVar.trim()) {
                  draft.setVarValues({
                    ...draft.varValues,
                    [selectedVar.trim()]: resolveVars(value || "", draft.varValues),
                  });
                }
                const mirrored =
                  !isEdit &&
                  canLive &&
                  (isTabKind ||
                    kind === "navigate" ||
                    [
                      "click",
                      "doubleClick",
                      "hover",
                      "fill",
                      "type",
                      "select",
                      "press",
                      "scroll",
                      "clipboardCopy",
                      "clipboardPaste",
                      "upload",
                    ].includes(kind));
                toast(
                  "success",
                  isEdit
                    ? `${KIND_LABEL[kind]} step updated.`
                    : mirrored
                      ? `${KIND_LABEL[kind]} added and mirrored live.`
                      : `${KIND_LABEL[kind]} step added.`,
                );
              } finally {
                setBusy(false);
                onClose();
              }
            }}
          >
            {busy ? (isEdit ? "Saving…" : "Adding…") : isEdit ? "Save changes" : "Add step"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function ExtractSheet({
  onAdd,
  onClose,
  sessionId,
  pageId,
  variables,
  draft,
  initial,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  sessionId: string | null;
  pageId: string | null;
  variables: string[];
  draft: ReturnType<typeof useHumanRecorderDraft.getState>;
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
}) {
  const isEdit = !!initial;
  const [mode, setMode] = useState<"element" | "page" | "network">(
    initial?.meta?.["scope"] === "network"
      ? "network"
      : initial?.meta?.["scope"] === "page"
        ? "page"
        : "element",
  );
  const [netPattern, setNetPattern] = useState(initial?.meta?.["urlPattern"] ?? "");
  const [netMethod, setNetMethod] = useState(initial?.meta?.["method"] ?? "ANY");
  const [netTimeout, setNetTimeout] = useState(initial?.meta?.["timeoutMs"] ?? "30000");
  const [netMaxBytes, setNetMaxBytes] = useState(initial?.meta?.["maxBytes"] ?? "2097152");
  const [netIncludeExisting, setNetIncludeExisting] = useState(
    initial?.meta?.["includeExisting"] === "true",
  );
  const [variable, setVariable] = useState(initial?.variable ?? "");
  const [useExisting, setUseExisting] = useState("");
  const [attribute, setAttribute] = useState(initial?.attribute ?? "text");
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const canPick = Boolean(sessionId && pageId);
  const handlePick = async () => {
    if (!sessionId || !pageId) {
      toast("error", "Start the browser to pick");
      return;
    }
    setPicking(true);
    const r = await pickOnPage(sessionId, pageId);
    setPicking(false);
    if (r) {
      setPick(r);
      toast("success", `Picked ${r.tag}`);
    }
  };
  const finalVar = useExisting || variable;
  return (
    <Modal
      open
      onClose={onClose}
      title={
        isEdit ? `Edit extract — ${initial?.variable ?? ""}` : "Extract — save text as variable"
      }
    >
      <div className="space-y-3">
        <div className="flex gap-2">
          <Button
            variant={mode === "element" ? "primary" : "secondary"}
            size="sm"
            onClick={() => setMode("element")}
          >
            Pick element
          </Button>
          <Button
            variant={mode === "page" ? "primary" : "secondary"}
            size="sm"
            onClick={() => setMode("page")}
          >
            Page content
          </Button>
          <Button
            variant={mode === "network" ? "primary" : "secondary"}
            size="sm"
            onClick={() => setMode("network")}
          >
            API response
          </Button>
        </div>
        <p className="text-xs text-muted">
          {mode === "element"
            ? "Click Pick, hover the element and click - no code. Page content saves the whole page; choose text or its HTML source below."
            : mode === "network"
              ? "Wait for the page's own request to finish and save the JSON/text response. No cookies or auth headers are stored."
              : "Saves the whole page as a variable for AI, scripts, or later steps - text for reading, HTML source for Script parsing (up to 500k chars)."}
        </p>
        {mode === "network" ? (
          <div className="space-y-2">
            <label className="block text-[11px] text-muted">
              URL contains
              <Input
                value={netPattern}
                onChange={(e) => setNetPattern(e.target.value)}
                placeholder="/api/ or graphql"
              />
            </label>
            <div className="grid grid-cols-3 gap-2">
              <label className="block text-[11px] text-muted">
                Method
                <select
                  value={netMethod}
                  onChange={(e) => setNetMethod(e.target.value)}
                  className="mt-1 w-full rounded-xl border border-line bg-surface px-2 py-2 text-sm"
                >
                  <option value="ANY">Any</option>
                  <option value="GET">GET</option>
                  <option value="POST">POST</option>
                </select>
              </label>
              <label className="block text-[11px] text-muted">
                Timeout (ms)
                <Input
                  value={netTimeout}
                  onChange={(e) => setNetTimeout(e.target.value.replace(/[^0-9]/g, ""))}
                />
              </label>
              <label className="block text-[11px] text-muted">
                Max bytes
                <Input
                  value={netMaxBytes}
                  onChange={(e) => setNetMaxBytes(e.target.value.replace(/[^0-9]/g, ""))}
                />
              </label>
            </div>
            <label className="flex items-center gap-2 text-[11px] text-muted">
              <input
                type="checkbox"
                checked={netIncludeExisting}
                onChange={(e) => setNetIncludeExisting(e.target.checked)}
                className="accent-brand-500"
              />
              Include a request that already finished (use right after navigation)
            </label>
            <p className="text-[11px] text-faint">
              Add the click/scroll that triggers the request before this step. If the token expires,
              reload or replay that UI flow and capture the fresh response.
            </p>
          </div>
        ) : mode === "element" ? (
          !pick ? (
            <>
              {isEdit && initial?.selector ? (
                <div className="rounded-xl border border-line bg-surface2/50 p-3">
                  <p className="text-[11px] text-faint">Current target</p>
                  <TargetLine step={initial} />
                </div>
              ) : null}
              <Button
                variant="primary"
                size="sm"
                onClick={() => void handlePick()}
                disabled={picking || !canPick}
                className="w-full"
              >
                <MousePointer2 size={12} />{" "}
                {picking
                  ? "On page — hover then click…"
                  : isEdit && initial?.selector
                    ? "Pick again to replace the target"
                    : "Pick on page"}
              </Button>
            </>
          ) : (
            <div className="rounded-xl border border-line bg-surface2/50 p-3">
              <PickTarget pick={pick} />
              <div className="mt-2 flex gap-2">
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => void handlePick()}
                  disabled={picking}
                >
                  Pick again
                </Button>
                <Button variant="ghost" size="sm" onClick={() => setPick(null)}>
                  Clear
                </Button>
              </div>
            </div>
          )
        ) : (
          <p className="rounded-lg border border-line bg-surface2 px-3 py-2 text-xs text-muted">
            Will capture the entire page when this step runs — text, or its HTML source if HTML is
            chosen below.
          </p>
        )}
        <div className="flex gap-2">
          {mode !== "network" ? (
            <select
              value={attribute}
              onChange={(e) => setAttribute(e.target.value)}
              className="rounded-xl border border-line bg-surface px-3 py-2 text-sm"
            >
              <option value="text">Text</option>
              <option value="value">Value</option>
              <option value="href">Link</option>
              <option value="html">HTML</option>
            </select>
          ) : null}
          <div className="flex-1">
            {variables.length ? (
              <select
                value={useExisting}
                onChange={(e) => setUseExisting(e.target.value)}
                className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
              >
                <option value="">Pick existing or create new…</option>
                {variables.map((v) => (
                  <option key={v} value={v}>
                    {v}
                  </option>
                ))}
              </select>
            ) : null}
          </div>
        </div>
        {useExisting ? (
          <p className="flex items-center gap-2 rounded-lg border border-line bg-surface2 px-3 py-2 text-xs text-text">
            Saving into <strong>“{useExisting}”</strong>
            <button
              type="button"
              onClick={() => setUseExisting("")}
              className="ml-auto text-faint hover:text-text"
              aria-label="Choose a different variable"
            >
              ×
            </button>
          </p>
        ) : (
          <Input
            placeholder="Variable name — e.g. Email"
            value={variable}
            onChange={(e) => setVariable(e.target.value.replace(/[^A-Za-z0-9_]/g, ""))}
          />
        )}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              if (mode === "element" && !pick && !initial?.selector) return;
              const v = finalVar.trim();
              if (!v) {
                toast("error", "Variable name required");
                return;
              }
              if (mode === "network" && !netPattern.trim()) return;
              const sel =
                mode === "page" || mode === "network"
                  ? null
                  : (pick?.selector ?? initial?.selector ?? null);
              onAdd(
                newStep("extract", {
                  selector: sel,
                  // Semantic-first, same as action steps.
                  locator: pick
                    ? (semanticLocator(pick) ?? initial?.locator ?? null)
                    : (initial?.locator ?? null),
                  variable: v,
                  attribute: mode === "network" ? "network" : attribute,
                  tag: pick?.tag ?? initial?.tag ?? null,
                  text: pick?.text ?? initial?.text ?? null,
                  name: pick?.name ?? initial?.name ?? null,
                  resilience: initial?.resilience ?? null,
                  label: `Extract ${v}`,
                  meta:
                    mode === "network"
                      ? {
                          scope: "network",
                          urlPattern: netPattern.trim(),
                          method: netMethod,
                          timeoutMs: netTimeout || "30000",
                          maxBytes: netMaxBytes || "2097152",
                          ...(netIncludeExisting ? { includeExisting: "true" } : {}),
                        }
                      : { scope: mode },
                }),
              );
              if (mode === "element" && pick?.text) draft.setVarValue(v, pick.text);
              // Page mode: seed the live value NOW so later steps (Script
              // verify, AI previews) work with real data at authoring time.
              // Authoring seed is capped smaller than replay; replay reads fresh.
              if (!isEdit && mode === "page" && sessionId && pageId) {
                const seedScript =
                  attribute === "html"
                    ? '(() => { try { return (document.documentElement.outerHTML || "").slice(0,100000); } catch (_) { return ""; } })()'
                    : "(() => { let text = (document.body.innerText || document.documentElement.innerText || ''); return (text || '').slice(0, 15000); })()";
                void (async () => {
                  try {
                    const res = await runAutomation(sessionId, {
                      type: "evaluate",
                      pageId,
                      script: seedScript,
                    });
                    const parsed = parseEvaluateData(res.data);
                    if (typeof parsed === "string" && parsed) draft.setVarValue(v, parsed);
                  } catch {
                    /* authoring seed is best-effort; replay reads fresh */
                  }
                })();
              }
              toast(
                "success",
                isEdit ? `Extract updated — saves “${v}”.` : `Extract saves “${v}”.`,
              );
              onClose();
            }}
            disabled={
              (mode === "element" && !pick && !initial?.selector) ||
              (mode === "network" && !netPattern.trim()) ||
              !finalVar.trim()
            }
          >
            {isEdit ? "Save changes" : "Save extract"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function LogicSheet({
  onAdd,
  onClose,
  sessionId,
  pageId,
  profileId,
  variables,
  draft,
  initial,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  sessionId: string | null;
  pageId: string | null;
  profileId: string;
  variables: string[];
  draft: ReturnType<typeof useHumanRecorderDraft.getState>;
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
}) {
  const isEdit = !!initial;
  const initialCondition = initial?.condition ?? null;
  const branchSeq = useRef(0);
  const freshBranchId = () => `branch-${++branchSeq.current}`;
  const parseStepsJson = (raw: string | null | undefined): DraftStep[] => {
    if (!raw) return [];
    try {
      const parsed = JSON.parse(raw) as DraftStep[];
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  };
  const branchFromCondition = (cond: HumanCondition | null, actions: DraftStep[]): CondBranch => {
    const split = splitVarToken(cond?.expected ?? "");
    return {
      id: freshBranchId(),
      source: cond?.source ?? "variable",
      selector: cond?.selector ?? "",
      pick: null,
      frame: cond?.frameSelector ?? "",
      // WHICH variable to check (source === "variable")
      checkVar: cond?.source === "variable" ? (cond?.selector ?? "") : "",
      operator: cond?.operator ?? "equals",
      expected: split.value,
      expectedVar: split.selectedVar,
      actions,
    };
  };
  // Branches: restored from meta.branches for Conditions steps, or from the
  // legacy single condition (+ then-do) for old If steps. The first branch
  // always mirrors into step.condition so old readers keep working.
  const [branches, setBranches] = useState<CondBranch[]>(() => {
    try {
      const raw = initial?.meta?.["branches"] ?? "";
      if (raw) {
        const parsed = JSON.parse(raw) as Array<{
          condition: HumanCondition;
          actions: DraftStep[];
        }>;
        if (Array.isArray(parsed) && parsed.length) {
          return parsed.map((b) =>
            branchFromCondition(b.condition ?? null, Array.isArray(b.actions) ? b.actions : []),
          );
        }
      }
    } catch {
      /* fall through to legacy */
    }
    return [branchFromCondition(initialCondition, parseStepsJson(initialCondition?.thenDo))];
  });
  const [elseActions, setElseActions] = useState<DraftStep[]>(() =>
    parseStepsJson(initial?.meta?.["elseActions"]),
  );
  const [stopIfNone, setStopIfNone] = useState(
    (initial?.meta?.["stopIfNone"] ?? "").toLowerCase() === "true" ||
      initialCondition?.elseAction === "fail",
  );
  const [picking, setPicking] = useState(false);
  // Which list the shared action builder below appends to. Defaults to
  // the first check — actions a user builds first almost always belong to
  // the If, not the Otherwise (defaulting to Otherwise silently ran empty
  // branches and made replays "pass without performing").
  const [addTarget, setAddTarget] = useState<string>(() =>
    branches.length ? `branch:${branches[0].id}` : "else",
  );
  // A branch deleted while targeted falls back to the first survivor.
  const retargetAfterRemove = (removedId: string) => {
    if (addTarget !== `branch:${removedId}`) return;
    const kept = branches.filter((x) => x.id !== removedId);
    setAddTarget(kept.length ? `branch:${kept[0].id}` : "else");
  };
  // mini action builder — every branch-safe tool, standard first; the same
  // Advanced toggle as the Add sheet so conditions stay as calm to build.
  const [actKind, setActKind] = useState<HumanStepKind>("tabOpen");
  const [showAgent, setShowAgent] = useState(false);
  const [showAgentAi, setShowAgentAi] = useState(false);
  const [actUrl, setActUrl] = useState("");
  const [actTag, setActTag] = useState("");
  const [actTabTarget, setActTabTarget] = useState("");
  const [actValue, setActValue] = useState("");
  const [actVar, setActVar] = useState("");
  const [actKey, setActKey] = useState("");
  const [actSec, setActSec] = useState("2");
  const [actPick, setActPick] = useState<PickResult | null>(null);
  const [actPicking, setActPicking] = useState(false);
  const [actScriptFrag, setActScriptFrag] = useState<ScriptFragment | null>(null);
  const actScriptEditorRef = useRef<ScriptStepEditorHandle>(null);
  const [actSubFlow, setActSubFlow] = useState<SubFlowSelection | null>(null);
  const actNeedsPick = ["click", "doubleClick", "hover", "fill", "type", "select"].includes(
    actKind,
  );
  const actNeedsValueVar = ["fill", "type", "select"].includes(actKind);
  // Live browser tabs — the same synced source the recorder's working-tab
  // picker uses — so a switch/close action targets the tab actually open,
  // not a stale recorded name. Refreshed while the sheet is open.
  const [liveTabs, setLiveTabs] = useState<LiveTab[]>([]);
  useEffect(() => {
    if (!sessionId) {
      setLiveTabs([]);
      return;
    }
    let cancelled = false;
    let fails = 0;
    let polling = false;
    const poll = async () => {
      if (polling) return;
      polling = true;
      try {
        const tabs = await soon(fetchLiveTabs(sessionId), 15000, "tab list");
        fails = 0;
        if (!cancelled) setLiveTabs(tabs);
      } catch {
        fails += 1;
        if (!cancelled && fails >= 3) setLiveTabs([]);
      } finally {
        polling = false;
      }
    };
    void poll();
    const id = window.setInterval(() => void poll(), 2500);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [sessionId]);
  const tabOptions = useMemo(() => {
    const seen = new Set<string>();
    const opts: Array<{ value: string; label: string; url?: string }> = [];
    const hostSuffix = (url: string) => {
      try {
        return new URL(url).hostname;
      } catch {
        return url.slice(0, 24);
      }
    };
    // Live tabs first: title + host, carrying the URL so replay resolves by
    // URL even when titles shift.
    liveTabs.forEach((t, idx) => {
      const draftName = draft.tabNames[t.pageId];
      const nm = draftName ?? (t.title?.trim() ? t.title.trim().slice(0, 24) : `Tab ${idx + 1}`);
      const key = nm.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        opts.push({ value: nm, label: `${nm} — ${hostSuffix(t.url)}`, url: t.url });
      }
    });
    for (const nm of Object.values(draft.tabNames)) {
      const key = nm.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        opts.push({ value: nm, label: nm });
      }
    }
    for (const s of draft.steps) {
      if (s.kind === "tabOpen") {
        const nm = (s.meta["tag"] ?? s.value) as string | undefined;
        if (nm) {
          const key = nm.toLowerCase();
          if (!seen.has(key)) {
            seen.add(key);
            opts.push({ value: nm, label: nm });
          }
        }
      }
    }
    return opts;
  }, [draft.tabNames, draft.steps, liveTabs]);
  const patchBranch = (id: string, patch: Partial<CondBranch>) =>
    setBranches((prev) => prev.map((b) => (b.id === id ? { ...b, ...patch } : b)));
  const handlePick = async (branchId: string) => {
    if (!sessionId || !pageId) {
      toast("error", "Start browser to pick");
      return;
    }
    setPicking(true);
    const r = await pickOnPage(sessionId, pageId);
    setPicking(false);
    if (r) {
      patchBranch(branchId, { pick: r, selector: r.selector, frame: r.frameSelector ?? "" });
      toast("success", r.frameSelector ? `Picked ${r.tag} (in iframe)` : `Picked ${r.tag}`);
    }
  };
  const handleActPick = async () => {
    if (!sessionId || !pageId) {
      toast("error", "Start browser to pick");
      return;
    }
    setActPicking(true);
    const r = await pickOnPage(sessionId, pageId);
    setActPicking(false);
    if (r) setActPick(r);
  };
  const appendToTarget = (s: DraftStep) => {
    if (addTarget === "else") {
      setElseActions((prev) => [...prev, s]);
      return;
    }
    const id = addTarget.startsWith("branch:") ? addTarget.slice(7) : "";
    const targetId = branches.some((b) => b.id === id) ? id : (branches[0]?.id ?? "");
    if (!targetId) {
      setElseActions((prev) => [...prev, s]);
    } else {
      setBranches((prev) =>
        prev.map((b) => (b.id === targetId ? { ...b, actions: [...b.actions, s] } : b)),
      );
    }
  };
  const addThenAction = async () => {
    // Same rule as the top-level step: a script action is stored only when
    // it proves against the live values.
    let actScriptHash = actScriptFrag?.hash ?? null;
    if (
      actKind === "script" &&
      actScriptFrag &&
      actScriptFrag.verifiedFor !== actScriptFrag.source
    ) {
      const proof = await actScriptEditorRef.current?.verify();
      if (!proof?.ok) {
        toast(
          "error",
          proof?.error
            ? `The script did not verify — ${proof.error}`
            : "The script did not verify — fix the reported problem and add it again.",
        );
        return;
      }
      actScriptHash = proof.hash ?? actScriptHash;
    }
    const actValueResolved = actNeedsValueVar && actVar ? `{{${actVar}}}` : actValue;
    const meta: Record<string, string> = {};
    if (actKind === "runRecording" && actSubFlow) {
      meta["recordingId"] = actSubFlow.recordingId;
      meta["recordingName"] = actSubFlow.recordingName;
    }
    // Branch extracts read the whole page (no target to miss mid-condition).
    if (actKind === "extract") meta["scope"] = "page";
    if (actPick?.href) meta["href"] = actPick.href;
    if (actKind === "setVariable") meta["variable"] = actVar;
    if (actKind === "tabOpen") {
      if (actTag.trim()) meta["tag"] = actTag.trim();
    }
    if (actKind === "tabSwitch" || actKind === "tabClose") {
      meta["target"] = actTabTarget;
      // Live-tab picks carry their URL so replay resolves by URL even when
      // titles shift (same contract as the main Add sheet).
      const liveUrl = tabOptions.find((o) => o.value === actTabTarget)?.url;
      if (liveUrl) meta["targetUrl"] = liveUrl;
    }
    const s: DraftStep = newStep(actKind, {
      label:
        actKind === "runRecording" && actSubFlow ? `Run “${actSubFlow.recordingName}”` : undefined,
      selector: actNeedsPick ? (actPick?.selector ?? null) : null,
      locator: actPick ? (semanticLocator(actPick) ?? null) : null,
      frameSelector: actPick?.frameSelector ?? null,
      url: actKind === "navigate" || actKind === "tabOpen" ? actUrl || null : null,
      value:
        actKind === "press"
          ? actKey || actValue || null
          : actKind === "wait"
            ? String(Number(actSec) * 1000 || 2000)
            : actKind === "tabSwitch" || actKind === "tabClose"
              ? actTabTarget || null
              : actKind === "tabOpen"
                ? actTag || null
                : actKind === "setVariable"
                  ? actValue || null
                  : actValueResolved || null,
      key: actKind === "press" ? actKey || null : null,
      variable:
        actKind === "setVariable"
          ? actVar || null
          : actKind === "script"
            ? actScriptFrag?.variable.trim() || null
            : actKind === "extract"
              ? actVar || null
              : null,
      script:
        actKind === "script" && actScriptFrag
          ? {
              source: actScriptFrag.source,
              version: 1,
              verifiedOutputHash: actScriptHash,
            }
          : null,
      runRecording:
        actKind === "runRecording" && actSubFlow
          ? {
              recordingId: actSubFlow.recordingId,
              recordingName: actSubFlow.recordingName,
            }
          : null,
      tag: actPick?.tag ?? (actKind === "tabOpen" ? actTag || null : null),
      text: actPick?.text ?? null,
      name: actPick?.name ?? null,
      meta,
    });
    appendToTarget(s);
    setActPick(null);
    setActUrl("");
    setActTag("");
    setActTabTarget("");
    setActValue("");
    setActVar("");
    setActKey("");
    setActSec("2");
    setActScriptFrag(null);
    setActSubFlow(null);
  };
  const renumber = (list: DraftStep[]): DraftStep[] => list.map((x, i) => ({ ...x, seq: i + 1 }));
  const buildCondition = (b: CondBranch): HumanCondition => {
    const finalExpected = b.expectedVar ? `{{${b.expectedVar}}}` : b.expected;
    // Branches check once each (no waiting): fast, predictable, top to
    // bottom. Legacy single-if steps keep their wait via timeoutMs below.
    const timeoutMs = 1000;
    const pickedLocator = b.pick ? (semanticLocator(b.pick) ?? null) : null;
    const actionsJson = b.actions.length ? JSON.stringify(renumber(b.actions)) : undefined;
    if (b.source === "element" && b.operator === "exists") {
      return {
        source: b.source,
        selector: b.selector || null,
        locator: pickedLocator,
        frameSelector: b.pick?.frameSelector || b.frame || null,
        attribute: "text",
        operator: "exists",
        expected: "",
        timeoutMs,
        elseAction: "continue",
        thenDo: actionsJson,
      };
    }
    if (b.source === "element") {
      return {
        source: b.source,
        selector: b.selector || null,
        locator: pickedLocator,
        frameSelector: b.pick?.frameSelector || b.frame || null,
        attribute: "text",
        operator: b.operator,
        expected: finalExpected,
        timeoutMs,
        elseAction: "continue",
        thenDo: actionsJson,
      };
    }
    if (b.source === "variable") {
      return {
        source: b.source,
        selector: b.checkVar || null,
        locator: null,
        attribute: null,
        operator: b.operator,
        expected: finalExpected,
        timeoutMs,
        elseAction: "continue",
        thenDo: actionsJson,
      };
    }
    return {
      source: b.source,
      selector: b.selector || null,
      locator: null,
      attribute: null,
      operator: b.operator,
      expected: finalExpected,
      timeoutMs,
      elseAction: "continue",
      thenDo: actionsJson,
    };
  };
  const branchNeedsExpected = (b: CondBranch): boolean => {
    const isElementOp =
      b.operator === "exists" || b.operator === "visible" || b.operator === "hidden";
    return !(b.source === "element" && isElementOp) && b.source !== "constant";
  };
  const branchValid = (b: CondBranch): boolean => {
    if (b.source === "element" && b.operator !== "exists" && !b.selector.trim() && !b.pick)
      return false;
    if (branchNeedsExpected(b) && !b.expected.trim() && !b.expectedVar) return false;
    if (b.source === "variable" && !b.checkVar) return false;
    return true;
  };
  const apply = () => {
    const built = branches.map((b) => ({
      condition: buildCondition(b),
      actions: renumber(b.actions),
    }));
    const first = built[0];
    const totalActions = built.reduce((n, b) => n + b.actions.length, 0) + elseActions.length;
    const meta: Record<string, string> = {
      branches: JSON.stringify(built),
      elseActions: JSON.stringify(renumber(elseActions)),
    };
    if (stopIfNone) meta["stopIfNone"] = "true";
    const summary =
      branches.length === 1 && !elseActions.length && !stopIfNone
        ? `If ${branches[0].source === "variable" ? branches[0].checkVar : first.condition.expected || "element"} ${first.condition.operator}`
        : `Conditions: ${branches.length} check${branches.length === 1 ? "" : "s"}${elseActions.length ? " + otherwise" : ""}`;
    onAdd(
      newStep("if", {
        // First branch mirrors into condition/thenDo so old readers keep
        // working; the full tree lives in meta.
        condition: {
          ...first.condition,
          thenDo: first.actions.length ? JSON.stringify(first.actions) : undefined,
          elseAction: stopIfNone ? "fail" : "continue",
        },
        resilience: initial?.resilience ?? null,
        label: `${summary}${totalActions ? ` -> ${totalActions} action(s)` : ""}`,
        meta,
      }),
    );
    toast("success", isEdit ? "Conditions updated." : "Conditions added.");
    onClose();
  };
  const canAddThen = !(
    (actNeedsPick && !actPick) ||
    (actKind === "navigate" && !actUrl.trim()) ||
    (actKind === "tabOpen" && !actUrl.trim()) ||
    ((actKind === "tabSwitch" || actKind === "tabClose") && !actTabTarget.trim()) ||
    (actKind === "setVariable" && !actVar) ||
    (actKind === "extract" && !actVar) ||
    (actKind === "upload" && !actValue.trim()) ||
    (actKind === "script" &&
      (!actScriptFrag || !actScriptFrag.source.trim() || !actScriptFrag.variable.trim())) ||
    (actKind === "runRecording" && !actSubFlow) ||
    (actNeedsValueVar && !actVar && !actValue.trim())
  );
  const canApply = branches.length > 0 && branches.every(branchValid);
  const removeAction = (list: "else" | string, index: number) => {
    if (list === "else") setElseActions((prev) => prev.filter((_, x) => x !== index));
    else
      setBranches((prev) =>
        prev.map((b) =>
          b.id === list ? { ...b, actions: b.actions.filter((_, x) => x !== index) } : b,
        ),
      );
  };
  const actionRows = (list: "else" | string, actions: DraftStep[]) =>
    actions.length ? (
      <ul className="space-y-1">
        {actions.map((s, i) => (
          <li
            key={`${s.seq}-${i}`}
            className="flex items-center gap-2 rounded-lg bg-surface px-2 py-1 text-xs"
          >
            <span className="font-medium text-text">
              {i + 1}. {s.label ?? KIND_LABEL[s.kind]}
            </span>
            <span className="min-w-0 flex-1 truncate font-mono text-faint">
              {toDisplayValue(s)}
            </span>
            <button
              type="button"
              onClick={() => removeAction(list, i)}
              className="text-faint hover:text-danger"
              aria-label="Remove action"
            >
              ×
            </button>
          </li>
        ))}
      </ul>
    ) : (
      <p className="text-[11px] text-faint">No actions yet — build one below.</p>
    );
  return (
    <Modal
      open
      onClose={onClose}
      title={isEdit ? "Edit conditions" : "Conditions — if / otherwise"}
    >
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <p className="text-xs text-muted">
          Checks run top to bottom — the first match wins and runs its actions. Nothing matches? The
          Otherwise actions run (or the run simply carries on).
        </p>
        {branches.map((b, bi) => (
          <div key={b.id} className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
            <div className="flex items-center gap-2">
              <p className="text-xs font-medium text-text">{bi === 0 ? "If" : "Else if"}</p>
              {branches.length > 1 ? (
                <button
                  type="button"
                  onClick={() => {
                    retargetAfterRemove(b.id);
                    setBranches((prev) => prev.filter((x) => x.id !== b.id));
                  }}
                  className="ml-auto text-faint hover:text-danger"
                  aria-label="Remove this check"
                >
                  ×
                </button>
              ) : null}
            </div>
            <label className="block text-xs font-medium text-text">
              Check
              <select
                value={b.source}
                onChange={(e) => {
                  patchBranch(b.id, {
                    source: e.target.value as HumanCondition["source"],
                    checkVar: "",
                  });
                }}
                className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
              >
                <option value="variable">Variable value</option>
                <option value="element">Element on page</option>
                <option value="pageUrl">Page URL</option>
                <option value="pageTitle">Page title</option>
                <option value="clipboard">Clipboard</option>
                <option value="constant">Always true</option>
              </select>
            </label>
            {b.source === "variable" ? (
              <div className="space-y-2">
                <p className="text-xs font-medium text-text">Which variable to check</p>
                <VariableSelect
                  value={b.checkVar}
                  onChange={(v) => patchBranch(b.id, { checkVar: v })}
                  variables={variables}
                  placeholder="Choose variable to read"
                />
                {b.checkVar ? (
                  <p className="text-[11px] text-faint">
                    Reads the saved value “{b.checkVar}” at replay.
                  </p>
                ) : null}
              </div>
            ) : null}
            {b.source === "element" ? (
              !b.pick && !b.selector ? (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => void handlePick(b.id)}
                  disabled={picking || !sessionId}
                  className="w-full"
                >
                  <MousePointer2 size={12} />{" "}
                  {picking ? "On page — hover then click…" : "Pick element to watch"}
                </Button>
              ) : (
                <div className="rounded-xl border border-line bg-surface px-3 py-2">
                  {b.pick ? (
                    <PickTarget pick={b.pick} />
                  ) : (
                    <TargetLine step={{ selector: b.selector, locator: null }} />
                  )}
                  {(b.pick?.frameSelector || b.frame) && b.source === "element" ? (
                    <p className="mt-1 text-[11px] text-brand-500">
                      in iframe — replay checks inside it
                    </p>
                  ) : null}
                  <div className="mt-2 flex gap-2">
                    <Button
                      variant="secondary"
                      size="sm"
                      onClick={() => void handlePick(b.id)}
                      disabled={picking}
                    >
                      Pick again
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => patchBranch(b.id, { pick: null, selector: "", frame: "" })}
                    >
                      Clear
                    </Button>
                  </div>
                </div>
              )
            ) : null}
            <div className="flex gap-2">
              <select
                value={b.operator}
                onChange={(e) =>
                  patchBranch(b.id, { operator: e.target.value as HumanCondition["operator"] })
                }
                className="rounded-xl border border-line bg-surface px-3 py-2 text-sm"
              >
                <option value="contains">contains</option>
                <option value="equals">equals</option>
                <option value="notContains">does not contain</option>
                <option value="notEquals">not equal</option>
                {b.source === "element" ? <option value="exists">exists</option> : null}
                {b.source === "element" ? <option value="visible">visible</option> : null}
                {b.source === "element" ? <option value="hidden">hidden</option> : null}
              </select>
              <div className="flex-1">
                {branchNeedsExpected(b) ? (
                  b.expectedVar ? (
                    <p className="flex items-center gap-2 rounded-lg border border-line bg-surface2 px-3 py-2 text-xs text-text">
                      Compares against the live saved value <strong>“{b.expectedVar}”</strong>
                      <button
                        type="button"
                        onClick={() => patchBranch(b.id, { expectedVar: "" })}
                        className="ml-auto text-faint hover:text-text"
                        aria-label="Type a value instead"
                      >
                        ×
                      </button>
                    </p>
                  ) : (
                    <>
                      <Input
                        placeholder="Expected value"
                        value={b.expected}
                        onChange={(e) => {
                          patchBranch(b.id, {
                            expected: e.target.value,
                            ...(e.target.value ? { expectedVar: "" } : {}),
                          });
                        }}
                      />
                      <ValueAssist
                        variables={variables}
                        onInsertVar={(token) => {
                          patchBranch(b.id, {
                            expected: b.expected ? `${b.expected}{{${token}}}` : `{{${token}}}`,
                            expectedVar: "",
                          });
                        }}
                      />
                    </>
                  )
                ) : null}
              </div>
            </div>
            <div className="space-y-1">
              <div className="flex items-center gap-2">
                <p className="text-xs font-medium text-text">Then run these actions</p>
                {addTarget === `branch:${b.id}` ? (
                  <span className="text-[11px] font-medium text-brand-600">
                    New actions land here
                  </span>
                ) : (
                  <button
                    type="button"
                    onClick={() => setAddTarget(`branch:${b.id}`)}
                    className="text-[11px] text-faint underline hover:text-text"
                  >
                    Add actions here
                  </button>
                )}
              </div>
              {actionRows(b.id, b.actions)}
            </div>
          </div>
        ))}
        <Button
          variant="secondary"
          size="sm"
          onClick={() => {
            const nb = branchFromCondition(null, []);
            setBranches((prev) => [...prev, nb]);
            setAddTarget(`branch:${nb.id}`);
          }}
        >
          + Else-if check
        </Button>
        <div className="space-y-1 rounded-xl border border-line bg-surface2/50 p-3">
          <div className="flex items-center gap-2">
            <p className="text-xs font-medium text-text">Otherwise — nothing above matched</p>
            {addTarget === "else" ? (
              <span className="text-[11px] font-medium text-brand-600">New actions land here</span>
            ) : (
              <button
                type="button"
                onClick={() => setAddTarget("else")}
                className="text-[11px] text-faint underline hover:text-text"
              >
                Add actions here
              </button>
            )}
          </div>
          {actionRows("else", elseActions)}
          <label className="flex cursor-pointer items-center gap-2 pt-1 text-xs text-muted">
            <input
              type="checkbox"
              checked={stopIfNone}
              onChange={(e) => setStopIfNone(e.target.checked)}
              className="accent-brand-500"
            />
            Stop the run if nothing matches
          </label>
        </div>

        <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
          <div className="flex items-center gap-2">
            <p className="text-xs font-medium text-text">Build one action, then it lands in:</p>
            <select
              value={addTarget}
              onChange={(e) => setAddTarget(e.target.value)}
              className="rounded-xl border border-line bg-surface px-2 py-1.5 text-xs"
              aria-label="Add the action to"
            >
              {branches.map((b, bi) => (
                <option key={b.id} value={`branch:${b.id}`}>
                  {bi === 0 ? "If" : `Else-if #${bi + 1}`}
                </option>
              ))}
              <option value="else">Otherwise</option>
            </select>
          </div>
          <div className="flex gap-2">
            <select
              value={actKind}
              onChange={(e) => {
                setActKind(e.target.value as HumanStepKind);
                setActPick(null);
              }}
              className="rounded-xl border border-line bg-surface px-2 py-1.5 text-sm"
            >
              {LOGIC_PICKER_KINDS.filter((k) => STANDARD_TOOL_KINDS.includes(k)).length ? (
                <optgroup label="Standard tools">
                  {LOGIC_PICKER_KINDS.filter((k) => STANDARD_TOOL_KINDS.includes(k)).map((k) => (
                    <option key={k} value={k}>
                      {KIND_LABEL[k]}
                    </option>
                  ))}
                </optgroup>
              ) : null}
              {LOGIC_PICKER_KINDS.filter((k) => ADVANCED_TOOL_KINDS.includes(k)).length ? (
                <optgroup label="Advanced tools">
                  {LOGIC_PICKER_KINDS.filter((k) => ADVANCED_TOOL_KINDS.includes(k)).map((k) => (
                    <option key={k} value={k}>
                      {KIND_LABEL[k]}
                    </option>
                  ))}
                </optgroup>
              ) : null}
            </select>
            {actNeedsPick ? (
              <Button
                size="sm"
                variant="secondary"
                onClick={() => void handleActPick()}
                disabled={actPicking || !sessionId}
              >
                <MousePointer2 size={12} />{" "}
                {actPicking ? "Picking…" : actPick ? actPick.tag : "Pick"}
              </Button>
            ) : null}
          </div>
          {actNeedsPick && actPick ? (
            <>
              <p className="truncate font-mono text-[11px] text-faint">
                {actPick.tag} — "{actPick.text.slice(0, 40)}"
              </p>
              {actPick.frameSelector ? (
                <p
                  className="truncate font-mono text-[11px] text-brand-600 dark:text-brand-300"
                  title={`Inside iframe: ${actPick.frameSelector}`}
                >
                  in iframe: {actPick.frameSelector}
                </p>
              ) : null}
            </>
          ) : null}
          {actKind === "navigate" || actKind === "tabOpen" ? (
            <>
              <Input
                placeholder={
                  actKind === "tabOpen"
                    ? "https://example.com  (new tab URL)"
                    : "https://example.com"
                }
                value={actUrl}
                onChange={(e) => setActUrl(e.target.value)}
              />
              <ValueAssist
                variables={variables}
                onInsertVar={(token) =>
                  setActUrl((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
                }
              />
            </>
          ) : null}
          {actKind === "tabOpen" ? (
            <Input
              placeholder="Tab name — e.g. inbox (auto tab1/tab2)"
              value={actTag}
              onChange={(e) => setActTag(e.target.value)}
            />
          ) : null}
          {actKind === "tabSwitch" || actKind === "tabClose" ? (
            <select
              value={actTabTarget}
              onChange={(e) => setActTabTarget(e.target.value)}
              className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
            >
              <option value="">{actKind === "tabSwitch" ? "Switch to tab…" : "Close tab…"}</option>
              {tabOptions.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </select>
          ) : null}
          {actKind === "wait" ? (
            <div className="flex items-center gap-2">
              <Input
                placeholder="Seconds"
                value={actSec}
                onChange={(e) => setActSec(e.target.value.replace(/[^\d.]/g, ""))}
                className="w-28"
              />
              <span className="text-xs text-muted">seconds</span>
            </div>
          ) : null}
          {actKind === "press" ? (
            <>
              <Input
                placeholder="Key — e.g. Enter"
                value={actKey}
                onChange={(e) => setActKey(e.target.value)}
              />
              <ValueAssist
                variables={variables}
                onInsertVar={(token) =>
                  setActKey((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
                }
              />
            </>
          ) : null}
          {actKind === "setVariable" ? (
            <VariableSelect
              value={actVar}
              onChange={setActVar}
              variables={variables}
              placeholder="Variable to set"
            />
          ) : null}
          {actKind === "extract" ? (
            <VariableSelect
              value={actVar}
              onChange={setActVar}
              variables={variables}
              placeholder="Variable to save the whole page into"
            />
          ) : null}
          {actKind === "script" ? (
            <ScriptStepEditor
              ref={actScriptEditorRef}
              initialSource={actScriptFrag?.source}
              initialVariable={actScriptFrag?.variable}
              initialHash={actScriptFrag?.hash}
              initialBatch={actScriptFrag?.batch ?? null}
              variables={variables}
              varValues={draft.varValues}
              sessionId={sessionId}
              pageId={pageId}
              profileId={profileId}
              onChange={(frag) => setActScriptFrag(frag)}
            />
          ) : null}
          {actKind === "runRecording" ? (
            <RunRecordingFields initial={null} onSelect={setActSubFlow} />
          ) : null}
          {actNeedsValueVar || actKind === "setVariable" || actKind === "upload" ? (
            <>
              <Input
                placeholder={
                  actKind === "setVariable"
                    ? "Value (may use a saved value)"
                    : actKind === "upload"
                      ? "File path to upload"
                      : "Value (or pick variable)"
                }
                value={actValue}
                onChange={(e) => {
                  setActValue(e.target.value);
                  if (e.target.value) setActVar("");
                }}
              />
              <ValueAssist
                variables={variables}
                onInsertVar={(token) => {
                  setActValue((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`));
                  setActVar("");
                }}
              />
            </>
          ) : null}
          {actNeedsValueVar && actVar ? (
            <p className="text-[11px] text-faint">Using the saved value “{actVar}”.</p>
          ) : null}
          <Button
            size="sm"
            variant="secondary"
            onClick={addThenAction}
            disabled={!canAddThen}
            className="w-full"
          >
            + Add action
          </Button>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => setShowAgent(true)}
            className="w-full"
            data-testid="conditions-agent-step"
          >
            <Sparkles size={12} /> Add logic / AI
          </Button>
          <p className="text-[11px] text-faint">
            Add a Smart step (Rhai, free replay) or an AI step (thinks every run) to this check.
          </p>
        </div>

        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" onClick={apply} disabled={!canApply}>
            {isEdit ? "Save changes" : "Add conditions"}
            {(() => {
              const n = branches.reduce((c, b) => c + b.actions.length, 0) + elseActions.length;
              return n ? ` (${n} action${n > 1 ? "s" : ""})` : "";
            })()}
          </Button>
        </div>
      </div>
      {showAgent ? (
        <AgentStepSheet
          onAdd={appendToTarget}
          onClose={() => setShowAgent(false)}
          variables={variables}
          varValues={draft.varValues}
          sessionId={sessionId}
          pageId={pageId}
          profileId={profileId}
          onAi={() => {
            setShowAgent(false);
            setShowAgentAi(true);
          }}
        />
      ) : null}
      {showAgentAi ? (
        <AiSheet
          onAdd={appendToTarget}
          onClose={() => setShowAgentAi(false)}
          variables={variables}
          varValues={draft.varValues}
        />
      ) : null}
    </Modal>
  );
}

async function tryOpenFilePicker(
  filterName?: string,
  extensions?: string[],
): Promise<string | null> {
  // Throws if the native dialog is unavailable (e.g. plugin not granted) so callers can fall back.
  const mod: unknown = await import("@tauri-apps/plugin-dialog");
  const dlg = mod as { open: (opts: unknown) => Promise<string | string[] | null> };
  const picked = await dlg.open({
    multiple: false,
    filters: filterName && extensions ? [{ name: filterName, extensions }] : undefined,
  });
  if (Array.isArray(picked)) return picked[0] ?? null;
  return (picked as string | null) ?? null;
}
async function trySavePicker(defaultName?: string): Promise<string | null> {
  const mod: unknown = await import("@tauri-apps/plugin-dialog");
  const dlg = mod as { save: (opts: unknown) => Promise<string | null> };
  const picked = await dlg.save({ defaultPath: defaultName });
  return picked;
}

function ReadFileSheet({
  onAdd,
  onClose,
  variables,
  draft,
  initial,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  variables: string[];
  draft: ReturnType<typeof useHumanRecorderDraft.getState>;
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
}) {
  const isEdit = !!initial;
  const initialMeta = initial?.meta ?? {};
  const initialMap = (key: string): Record<string, string> => {
    try {
      const raw = initialMeta[key] ?? "{}";
      const parsed = JSON.parse(raw) as unknown;
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        const out: Record<string, string> = {};
        for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
          if (typeof v === "string") out[k] = v;
        }
        return out;
      }
    } catch {
      /* fall through */
    }
    return {};
  };
  const initialCsvMap = initialMap("columnMap");
  const initialJsonMap = initialMap("jsonMap");
  const [filePath, setFilePath] = useState<string>(initialMeta["filePath"] ?? "");
  const [fileName, setFileName] = useState<string>(initialMeta["fileName"] ?? "");
  const [format, setFormat] = useState<"txt" | "csv" | "json" | "xlsx">(
    (initialMeta["format"] as "txt" | "csv" | "json" | "xlsx" | undefined) ?? "txt",
  );
  const [mode, setMode] = useState<"whole" | "first" | "last" | "nth" | "incremental">(
    (initialMeta["mode"] as "whole" | "first" | "last" | "nth" | "incremental" | undefined) ??
      "whole",
  );
  const [lineNumber, setLineNumber] = useState(initialMeta["line"] ?? "1");
  const [csvHeaders, setCsvHeaders] = useState<string[]>(Object.keys(initialCsvMap));
  const [csvMap, setCsvMap] = useState<Record<string, string>>(initialCsvMap);
  const [jsonKeys, setJsonKeys] = useState<string[]>(Object.keys(initialJsonMap));
  const [jsonMap, setJsonMap] = useState<Record<string, string>>(initialJsonMap);
  const [preview, setPreview] = useState<string>(initialMeta["preview"] ?? "");
  const [variable, setVariable] = useState(initial?.variable ?? initialMeta["variable"] ?? "");
  const [picking, setPicking] = useState(false);
  const [showWorkspace, setShowWorkspace] = useState(false);
  // Live mapped preview: exactly what the mapped variables will hold at
  // replay (same parsers), recomputed as the mapping changes.
  const [mapped, setMapped] = useState<MappedPreview | null>(null);
  const [mappedBusy, setMappedBusy] = useState(false);
  const [mappedError, setMappedError] = useState<string | null>(null);
  useEffect(() => {
    if (!filePath.trim()) {
      setMapped(null);
      setMappedError(null);
      return;
    }
    const mapping: Record<string, string> =
      format === "csv" || format === "xlsx" ? csvMap : format === "json" ? jsonMap : {};
    const timer = setTimeout(() => {
      setMappedBusy(true);
      mappedFilePreview({
        path: filePath.trim(),
        format,
        mode,
        line: Number(lineNumber) || 1,
        mapping,
        rowVar: variable || undefined,
      })
        .then((res) => {
          setMapped(res);
          setMappedError(null);
        })
        .catch((e: unknown) => {
          setMapped(null);
          setMappedError(String((e as Error)?.message ?? e).slice(0, 160));
        })
        .finally(() => setMappedBusy(false));
    }, 350);
    return () => clearTimeout(timer);
  }, [filePath, format, mode, lineNumber, variable, csvMap, jsonMap]);
  const fileInputRef = useRef<HTMLInputElement>(null);
  // For csv/xlsx/json masking, variable per column/key
  const handlePickFile = async () => {
    setPicking(true);
    let picked: string | null = null;
    try {
      picked = await tryOpenFilePicker("Data", ["txt", "csv", "json", "xlsx", "xls"]);
    } catch {
      picked = null;
    }
    if (!picked) {
      // Native dialog unavailable or cancelled — the HTML file input still opens the OS picker.
      setPicking(false);
      fileInputRef.current?.click();
      return;
    }
    if (picked) await inspectPickedFile(picked);
    setPicking(false);
  };
  // Inspect one picked path (OS dialog or workspace browser): real preview
  // plus headers/keys so mapping matches the file. Shared by both pickers.
  const inspectPickedFile = async (picked: string) => {
    setFilePath(picked);
    const base = picked.split(/[/\\]/).pop() ?? picked;
    setFileName(base);
    // Read the file content via Rust so headers/keys/preview are real
    try {
      const pv = await filePreview(picked);
      setFormat(pv.format as "txt" | "csv" | "json" | "xlsx");
      setPreview(pv.content.slice(0, 2000));
      if (pv.format === "csv" || pv.format === "xlsx") {
        const firstLine = pv.content.split(/\r?\n/)[0] ?? "";
        // Quote-aware so `a,"b,c",d` detects three headers like replay does.
        const headers = splitCsvLine(firstLine).filter(Boolean);
        setCsvHeaders(headers);
        const init: Record<string, string> = {};
        headers.forEach((h) => (init[h] = ""));
        setCsvMap(init);
      } else if (pv.format === "json") {
        try {
          const parsed = JSON.parse(pv.content);
          let keys: string[] = [];
          if (Array.isArray(parsed) && parsed[0] && typeof parsed[0] === "object")
            keys = Object.keys(parsed[0] as Record<string, unknown>);
          else if (parsed && typeof parsed === "object") {
            for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
              keys.push(k);
              if (v && typeof v === "object" && !Array.isArray(v)) {
                for (const sub of Object.keys(v as Record<string, unknown>))
                  keys.push(`${k}.${sub}`);
              }
            }
          }
          setJsonKeys(keys);
          const init: Record<string, string> = {};
          keys.forEach((k) => (init[k] = ""));
          setJsonMap(init);
        } catch {
          /* ignore */
        }
      }
    } catch {
      setPreview(`Picked: ${picked}\n(Preview unavailable for this file type.)`);
    }
  };
  // HTML file input fallback to actually parse headers/keys
  const onFileInput = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setFileName(file.name);
    const ext = file.name.split(".").pop()?.toLowerCase() ?? "txt";
    if (ext === "csv") setFormat("csv");
    else if (ext === "json") setFormat("json");
    else if (ext === "xlsx" || ext === "xls") setFormat("xlsx");
    else setFormat("txt");
    // for dialog-less env we synthesize a path as file.name (not full OS path) — playback will try to resolve relative to data dir
    if (!filePath) setFilePath(file.name);
    const text = await file.text().catch(() => "");
    setPreview(text.slice(0, 2000));
    if (ext === "csv" && text) {
      const firstLine = text.split(/\r?\n/)[0] ?? "";
      const headers = splitCsvLine(firstLine).filter(Boolean);
      setCsvHeaders(headers);
      if (headers.length) {
        const init: Record<string, string> = {};
        headers.forEach((h) => (init[h] = ""));
        setCsvMap(init);
      }
    } else if (ext === "json" && text) {
      try {
        const parsed = JSON.parse(text);
        let keys: string[] = [];
        if (Array.isArray(parsed) && parsed[0] && typeof parsed[0] === "object")
          keys = Object.keys(parsed[0] as Record<string, unknown>);
        else if (parsed && typeof parsed === "object") {
          // flatten one level for nested
          for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
            keys.push(k);
            if (v && typeof v === "object" && !Array.isArray(v)) {
              for (const sub of Object.keys(v as Record<string, unknown>)) keys.push(`${k}.${sub}`);
            }
          }
        }
        setJsonKeys(keys);
        const init: Record<string, string> = {};
        keys.forEach((k) => (init[k] = ""));
        setJsonMap(init);
      } catch {
        /* ignore */
      }
    }
  };
  const canAdd = filePath.trim() || preview.trim();
  return (
    <Modal
      open
      onClose={onClose}
      title={isEdit ? `Edit read — ${initial?.variable ?? "file"}` : "Read — file to variables"}
    >
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <p className="text-xs text-muted">
          Pick a file via the explorer. We detect columns (csv/xlsx) or keys (json) and let you map
          each to a variable. Works even after app restart — cursor for incremental is persisted.
        </p>
        <div className="flex gap-2">
          <Button
            variant="primary"
            size="sm"
            onClick={() => void handlePickFile()}
            disabled={picking}
          >
            {picking ? "Picking…" : "Choose file…"}
          </Button>
          <Button variant="secondary" size="sm" onClick={() => setShowWorkspace(true)}>
            Browse saved
          </Button>
          <input
            ref={fileInputRef}
            type="file"
            accept=".txt,.csv,.json,.xlsx,.xls"
            onChange={onFileInput}
            className="flex-1 rounded-xl border border-line bg-surface px-2 py-1.5 text-xs"
          />
        </div>
        {showWorkspace ? (
          <WorkspaceFilePicker
            onPick={(abs) => {
              setShowWorkspace(false);
              void inspectPickedFile(abs);
            }}
            onClose={() => setShowWorkspace(false)}
            title="Choose a saved file to read"
          />
        ) : null}
        <Input
          placeholder="File path (from picker) — you can also paste a path"
          value={filePath}
          onChange={(e) => setFilePath(e.target.value)}
        />
        <ValueAssist
          variables={variables}
          onInsertVar={(token) =>
            setFilePath((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
          }
        />
        <div className="flex gap-2">
          <select
            value={format}
            onChange={(e) => setFormat(e.target.value as typeof format)}
            className="rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            <option value="txt">Text (.txt)</option>
            <option value="csv">CSV (.csv)</option>
            <option value="xlsx">Excel (.xlsx)</option>
            <option value="json">JSON (.json)</option>
          </select>
          <select
            value={mode}
            onChange={(e) => setMode(e.target.value as typeof mode)}
            className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            <option value="whole">Whole file</option>
            <option value="first">First line / first row</option>
            <option value="last">Last line / last row</option>
            <option value="nth">Nth line</option>
            <option value="incremental">Incremental (next each replay, persisted)</option>
          </select>
        </div>
        {mode === "nth" ? (
          <Input
            placeholder="Line number (1-based)"
            value={lineNumber}
            onChange={(e) => setLineNumber(e.target.value.replace(/\D/g, ""))}
          />
        ) : null}
        {mode === "incremental" ? (
          <p className="rounded-lg border border-line bg-surface2 px-3 py-2 text-[11px] text-faint">
            Cursor key{" "}
            <code className="rounded bg-surface px-1">
              {fileName || "file"}::{mode}
            </code>{" "}
            — current index {draft.getCursor(`${fileName}::${mode}`)} (persists after restart via
            draft store; Rust side persists under human_recordings/.cursors).
          </p>
        ) : null}
        {format === "txt" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Map file content to variable</p>
            <VariableSelect
              value={variable}
              onChange={setVariable}
              variables={variables}
              placeholder="Variable to store file text/line"
            />
            {mode !== "whole" ? (
              <p className="text-[11px] text-faint">
                Will read <strong>{mode}</strong> line and store in {"{{"} {variable || "var"}{" "}
                {"}}"}
              </p>
            ) : null}
          </div>
        ) : null}
        {format === "csv" || format === "xlsx" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Columns to variables</p>
            {!csvHeaders.length ? (
              <p className="text-[11px] text-faint">
                Pick a CSV/Excel file via the HTML input to auto-detect headers, then map each
                column to a variable.
              </p>
            ) : null}
            {csvHeaders.map((h) => (
              <div key={h} className="flex items-center gap-2">
                <span className="w-28 truncate rounded bg-surface2 px-2 py-1 text-xs font-mono text-text">
                  {h}
                </span>
                <span className="text-faint">to</span>
                <div className="flex-1">
                  <VariableSelect
                    value={csvMap[h] ?? ""}
                    onChange={(v) => setCsvMap((m) => ({ ...m, [h]: v }))}
                    variables={variables}
                    placeholder={`Variable for ${h}`}
                  />
                </div>
              </div>
            ))}
            {csvHeaders.length === 0 ? (
              <Input
                placeholder="Or type headers comma-separated, e.g. email, name, price"
                value={csvHeaders.join(",")}
                onChange={(e) => {
                  const hs = e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean);
                  setCsvHeaders(hs);
                  const m: Record<string, string> = {};
                  hs.forEach((h) => (m[h] = csvMap[h] ?? ""));
                  setCsvMap(m);
                }}
              />
            ) : null}
            {csvHeaders.length ? (
              <p className="text-[11px] text-faint">
                Mode <strong>{mode}</strong> —{" "}
                {mode === "whole"
                  ? "every mapped column saves its whole column (all rows, one per line)"
                  : "one row is picked and each mapped column saves that row's cell"}
                .
              </p>
            ) : null}
          </div>
        ) : null}
        {format === "json" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">JSON keys to variables</p>
            {!jsonKeys.length ? (
              <p className="text-[11px] text-faint">
                Load a JSON file via the HTML picker to detect keys (supports nested e.g. user.name
                will appear as "user.name").
              </p>
            ) : null}
            {jsonKeys.map((k) => (
              <div key={k} className="flex items-center gap-2">
                <span className="w-36 truncate rounded bg-surface2 px-2 py-1 text-xs font-mono text-text">
                  {k}
                </span>
                <span className="text-faint">to</span>
                <div className="flex-1">
                  <VariableSelect
                    value={jsonMap[k] ?? ""}
                    onChange={(v) => setJsonMap((m) => ({ ...m, [k]: v }))}
                    variables={variables}
                    placeholder={`Variable for ${k}`}
                  />
                </div>
              </div>
            ))}
            {jsonKeys.length === 0 ? (
              <Input
                placeholder="Or type keys comma-separated, e.g. email, user.name, items.0.price"
                value={jsonKeys.join(",")}
                onChange={(e) => {
                  const ks = e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean);
                  setJsonKeys(ks);
                  const m: Record<string, string> = {};
                  ks.forEach((k) => (m[k] = jsonMap[k] ?? ""));
                  setJsonMap(m);
                }}
              />
            ) : null}
            <p className="text-[11px] text-faint">
              Use dot notation for nested (user.profile.email).
            </p>
          </div>
        ) : null}
        <div className="rounded-xl border border-line bg-surface2 p-3">
          <div className="mb-1 flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs font-medium text-text">
              Preview — only what you mapped will be saved
            </p>
            {mapped ? (
              <span className="text-[11px] text-faint">
                {mapped.totalRows} row{mapped.totalRows === 1 ? "" : "s"} in file
                {mapped.truncated ? " · showing first 2k" : ""}
              </span>
            ) : null}
          </div>
          {mappedBusy && !mapped ? (
            <p className="text-[11px] text-faint">Reading mapped data…</p>
          ) : mappedError ? (
            <p className="text-[11px] text-danger">{mappedError}</p>
          ) : mapped ? (
            <>
              <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words text-[11px] text-muted">
                {mapped.excerpt}
              </pre>
              {mapped.boundVars.length ? (
                <p className="mt-1 text-[11px] text-faint">
                  Saved as: {mapped.boundVars.join(", ")}
                </p>
              ) : null}
            </>
          ) : (
            <p className="text-[11px] text-faint">
              Choose a file and map a column or key to see exactly what will be saved.
            </p>
          )}
        </div>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={!canAdd}
            onClick={() => {
              const meta: Record<string, string> = {
                source: "file",
                filePath,
                fileName,
                format,
                mode,
                line: lineNumber,
                preview: preview.slice(0, 500),
              };
              if (format === "csv" || format === "xlsx") meta["columnMap"] = JSON.stringify(csvMap);
              if (format === "json") meta["jsonMap"] = JSON.stringify(jsonMap);
              if (format === "txt" && variable) meta["variable"] = variable;
              // Every mapped variable is stored on the step (comma-joined) so
              // later steps list ALL of them — never just the first.
              const mappedVars =
                format === "csv" || format === "xlsx"
                  ? Object.values(csvMap).filter(Boolean)
                  : format === "json"
                    ? Object.values(jsonMap).filter(Boolean)
                    : variable
                      ? [variable]
                      : [];
              const allVars = mappedVars.length ? mappedVars.join(",") : "content";
              onAdd(
                newStep("read", {
                  variable: allVars,
                  resilience: initial?.resilience ?? null,
                  label: `Read ${fileName || "file"} -> ${mappedVars.join(", ") || "var"}`,
                  meta,
                }),
              );
              // Seed preview values from the mapped preview's first values —
              // real column data, never raw file snippets.
              if (mapped && Object.keys(mapped.sample).length) {
                draft.setVarValues({ ...mapped.sample });
              } else if (format === "txt" && variable && preview) {
                draft.setVarValue(variable, preview.slice(0, 1000));
              }
              toast(
                "success",
                isEdit
                  ? `Read file step updated for ${fileName || filePath}`
                  : `Read file step added for ${fileName || filePath}`,
              );
              onClose();
            }}
          >
            {isEdit ? "Save changes" : "Add Read step"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function WriteFileSheet({
  onAdd,
  onClose,
  variables,
  initial,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  variables: string[];
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
}) {
  const isEdit = !!initial;
  const initialMeta = initial?.meta ?? {};
  const initialMap = (key: string, fallback: Record<string, string>): Record<string, string> => {
    try {
      const parsed = JSON.parse(initialMeta[key] ?? "") as unknown;
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        const out: Record<string, string> = {};
        for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
          if (typeof v === "string") out[k] = v;
        }
        return out;
      }
    } catch {
      /* fall through */
    }
    return fallback;
  };
  // Single full destination path — like a normal "Save As" dialog, no separate dir/file fields.
  const [savePath, setSavePath] = useState(initialMeta["path"] ?? initial?.value ?? "");
  const [format, setFormat] = useState<"txt" | "csv" | "xlsx" | "json">(
    (initialMeta["format"] as "txt" | "csv" | "xlsx" | "json" | undefined) ?? "txt",
  );
  const [writeMode, setWriteMode] = useState<"write" | "append">(
    (initialMeta["writeMode"] as "write" | "append" | undefined) ?? "write",
  );
  const [sourceVar, setSourceVar] = useState(initialMeta["variable"] ?? initial?.variable ?? "");
  // Column/key rows carry a stable id so renaming never remounts the input
  // (keying rows by name stole focus on every keystroke). Saved format is
  // unchanged — plain {name: variable} maps in meta.
  const rowSeq = useRef(0);
  const mapToRows = (map: Record<string, string>): MapRow[] =>
    Object.entries(map).map(([name, variable]) => ({
      id: `row-${++rowSeq.current}`,
      name,
      variable,
    }));
  const [csvRows, setCsvRows] = useState<MapRow[]>(() =>
    mapToRows(initialMap("columnMap", { column1: "" })),
  );
  const [jsonTemplate, setJsonTemplate] = useState(
    initialMeta["template"] ?? '{\n  "name": "{{Name}}",\n  "email": "{{Email}}"\n}',
  );
  const [jsonRows, setJsonRows] = useState<MapRow[]>(() =>
    mapToRows(initialMap("jsonMap", { key1: "" })),
  );
  const [preview, setPreview] = useState(initialMeta["preview"] ?? "");
  const [showWorkspace, setShowWorkspace] = useState(false);
  const rowsToMap = (rows: MapRow[]): Record<string, string> => {
    const out: Record<string, string> = {};
    for (const r of rows) {
      const name = r.name.trim();
      if (name) out[name] = r.variable;
    }
    return out;
  };
  const freshRowName = (base: string, rows: MapRow[]): string => {
    const taken = new Set(rows.map((r) => r.name));
    let i = rows.length + 1;
    while (taken.has(`${base}${i}`)) i++;
    return `${base}${i}`;
  };
  const dirPath = useMemo(() => {
    const i = Math.max(savePath.lastIndexOf("/"), savePath.lastIndexOf("\\"));
    return i >= 0 ? savePath.slice(0, i) : "";
  }, [savePath]);
  const fileName = useMemo(() => {
    const base = savePath.split(/[/\\]/).pop() ?? "";
    return base.replace(/\.\w+$/, "");
  }, [savePath]);
  // simple preview: substitute {{var}} with dummy values
  const previewText = useMemo(() => {
    if (format === "json" && jsonTemplate) {
      let out = jsonTemplate;
      variables.forEach((v) => {
        out = out.split(`{{${v}}}`).join(`__${v}__`);
      });
      // also catch map vars
      jsonRows.forEach((r) => {
        if (r.variable) out = out.split(`{{${r.variable}}}`).join(`__${r.variable}__`);
      });
      return out;
    }
    if (format === "txt") {
      return sourceVar
        ? `{{${sourceVar}}} -> will be written as text to ${fileName || "file"}.${format}`
        : "Pick a variable to write";
    }
    if (format === "csv" || format === "xlsx") {
      const cols = csvRows.map((r) => r.name || "…");
      const vars = csvRows.map((r) => r.variable);
      return `CSV columns: ${cols.join(", ")} -> variables: ${vars.map((v) => (v ? `{{${v}}}` : "_")).join(", ")}`;
    }
    return "";
  }, [format, jsonTemplate, variables, jsonRows, csvRows, fileName, sourceVar]);
  const handleDirPick = async () => {
    // Normal Save As dialog — the user picks the full folder + file name in one step.
    let picked: string | null = null;
    try {
      picked = await trySavePicker(savePath || `output.${format}`);
    } catch {
      picked = null;
    }
    if (!picked) {
      toast("error", "File dialog unavailable — type the full destination path below instead.");
      return;
    }
    setSavePath(picked);
    const ext = picked.split(".").pop()?.toLowerCase();
    if (ext && ["txt", "csv", "xlsx", "json"].includes(ext))
      setFormat(ext as "txt" | "csv" | "xlsx" | "json");
    toast("success", `Save to: ${picked}`);
  };
  const changeFormat = (f: "txt" | "csv" | "xlsx" | "json") => {
    setFormat(f);
    // Keep the path's extension in sync, like choosing a type in a Save dialog.
    if (savePath) setSavePath((p) => p.replace(/\.\w+$/, "") + `.${f}`);
  };
  return (
    <Modal
      open
      onClose={onClose}
      title={isEdit ? "Edit write step" : "Write — save variables to file"}
    >
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <p className="text-xs text-muted">
          Pick the folder, name the file, then map variables to columns/keys. Preview shows the
          expanded content.
        </p>
        <div className="flex gap-2">
          <Input
            placeholder="File name — e.g. report.xlsx"
            value={savePath.split(/[/\\]/).pop() ?? savePath}
            onChange={(e) => {
              const name = e.target.value;
              const i = Math.max(savePath.lastIndexOf("/"), savePath.lastIndexOf("\\"));
              setSavePath(i >= 0 ? savePath.slice(0, i + 1) + name : name);
            }}
            className="flex-1"
          />
          <Button variant="secondary" size="sm" onClick={() => setShowWorkspace(true)}>
            Browse folders…
          </Button>
          <Button variant="secondary" size="sm" onClick={() => void handleDirPick()}>
            Choose location…
          </Button>
        </div>
        {savePath.includes("/") || savePath.includes("\\") ? (
          <p className="truncate text-[11px] text-faint" title={savePath}>
            Saves to: {savePath}
          </p>
        ) : null}
        {showWorkspace ? (
          <WorkspaceFilePicker
            foldersOnly
            onPick={(absDir) => {
              setShowWorkspace(false);
              const current = savePath.split(/[/\\]/).pop() || `output.${format}`;
              const next = `${absDir.replace(/[/\\]$/, "")}/${current}`;
              setSavePath(next);
              toast("success", `Save to: ${next}`);
            }}
            onClose={() => setShowWorkspace(false)}
            title="Choose the folder to save in"
          />
        ) : null}
        <ValueAssist
          variables={variables}
          onInsertVar={(token) =>
            setSavePath((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
          }
        />
        <div className="flex gap-2">
          <select
            value={writeMode}
            onChange={(e) => setWriteMode(e.target.value as typeof writeMode)}
            className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            <option value="write">Write (override)</option>
            <option value="append">Append to existing</option>
          </select>
          <select
            value={format}
            onChange={(e) => changeFormat(e.target.value as typeof format)}
            className="rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            <option value="txt">Text (.txt)</option>
            <option value="csv">CSV (.csv)</option>
            <option value="xlsx">Excel (.xlsx)</option>
            <option value="json">JSON (.json)</option>
          </select>
          {format === "txt" ? (
            <div className="flex-1">
              <VariableSelect
                value={sourceVar}
                onChange={setSourceVar}
                variables={variables}
                placeholder="Variable to write"
              />
            </div>
          ) : null}
        </div>
        {format === "txt" && sourceVar ? (
          <p className="text-[11px] text-faint">
            Will {writeMode} the saved value “{sourceVar}” to {savePath || "chosen location"}
          </p>
        ) : null}
        {!savePath.trim() ? (
          <p className="text-xs text-amber-600">
            Pick a location first — click "Choose location…" to open the normal save dialog.
          </p>
        ) : null}
        {format === "csv" || format === "xlsx" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Columns to variables</p>
            {csvRows.map((row) => (
              <div key={row.id} className="flex gap-2">
                <Input
                  placeholder="Column name"
                  value={row.name}
                  onChange={(e) => {
                    const name = e.target.value;
                    setCsvRows((rows) => rows.map((r) => (r.id === row.id ? { ...r, name } : r)));
                  }}
                  className="w-32"
                />
                <div className="flex-1">
                  <VariableSelect
                    value={row.variable}
                    onChange={(variable) =>
                      setCsvRows((rows) =>
                        rows.map((r) => (r.id === row.id ? { ...r, variable } : r)),
                      )
                    }
                    variables={variables}
                    placeholder={`Variable for ${row.name || "column"}`}
                  />
                </div>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => setCsvRows((rows) => rows.filter((r) => r.id !== row.id))}
                >
                  ×
                </Button>
              </div>
            ))}
            <Button
              variant="secondary"
              size="sm"
              onClick={() =>
                setCsvRows((rows) => [
                  ...rows,
                  {
                    id: `row-${++rowSeq.current}`,
                    name: freshRowName("column", rows),
                    variable: "",
                  },
                ])
              }
            >
              + Column
            </Button>
            <p className="text-[11px] text-faint">
              Each column header is written as the first row; {writeMode} controls if we add rows or
              replace file.
            </p>
          </div>
        ) : null}
        {format === "json" ? (
          <div className="space-y-2">
            <div className="flex gap-2">
              <p className="flex-1 text-xs font-medium text-text">Keys to variables (quick mask)</p>
              <p className="text-[11px] text-faint">or use custom template below</p>
            </div>
            {jsonRows.map((row) => (
              <div key={row.id} className="flex gap-2">
                <Input
                  placeholder="Key name"
                  value={row.name}
                  onChange={(e) => {
                    const name = e.target.value;
                    setJsonRows((rows) => rows.map((r) => (r.id === row.id ? { ...r, name } : r)));
                  }}
                  className="w-36"
                />
                <div className="flex-1">
                  <VariableSelect
                    value={row.variable}
                    onChange={(variable) =>
                      setJsonRows((rows) =>
                        rows.map((r) => (r.id === row.id ? { ...r, variable } : r)),
                      )
                    }
                    variables={variables}
                    placeholder={`Variable for ${row.name || "key"}`}
                  />
                </div>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => setJsonRows((rows) => rows.filter((r) => r.id !== row.id))}
                >
                  ×
                </Button>
              </div>
            ))}
            <Button
              variant="secondary"
              size="sm"
              onClick={() =>
                setJsonRows((rows) => [
                  ...rows,
                  { id: `row-${++rowSeq.current}`, name: freshRowName("key", rows), variable: "" },
                ])
              }
            >
              + Key
            </Button>
            <p className="text-xs font-medium text-text">
              Custom JSON template (with {"{{var}}"} — preview on the right)
            </p>
            <ValueAssist
              variables={variables}
              onInsertVar={(token) =>
                setJsonTemplate((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
              }
            />
            <textarea
              value={jsonTemplate}
              onChange={(e) => setJsonTemplate(e.target.value)}
              rows={5}
              className="w-full rounded-xl border border-line bg-surface px-3 py-2 font-mono text-xs"
              placeholder='{"users":[{"name":"{{Name}}"}]}'
            />
            <div className="rounded-xl border border-line bg-surface2 p-3">
              <p className="mb-1 text-xs font-medium text-text">Preview</p>
              <pre className="whitespace-pre-wrap break-words text-[11px] text-muted">
                {previewText}
              </pre>
            </div>
          </div>
        ) : null}
        {preview ? (
          <div className="rounded-xl border border-line bg-surface2 p-3">
            <p className="mb-1 text-xs font-medium text-text">Last preview</p>
            <pre className="whitespace-pre-wrap break-words text-[11px] text-muted">{preview}</pre>
          </div>
        ) : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={!savePath.trim()}
            onClick={() => {
              const fullPath = savePath;
              const meta: Record<string, string> = {
                path: fullPath,
                dir: dirPath,
                fileName,
                format,
                writeMode,
              };
              // Every mapped variable is stored on the step (comma-joined) so
              // later steps list ALL of them — never just the first.
              const mappedVars =
                format === "csv" || format === "xlsx"
                  ? csvRows.map((r) => r.variable).filter(Boolean)
                  : format === "json"
                    ? jsonRows.map((r) => r.variable).filter(Boolean)
                    : [];
              if (format === "txt") meta["variable"] = sourceVar;
              if (format === "csv" || format === "xlsx")
                meta["columnMap"] = JSON.stringify(rowsToMap(csvRows));
              if (format === "json") {
                meta["jsonMap"] = JSON.stringify(rowsToMap(jsonRows));
                meta["template"] = jsonTemplate;
                setPreview(previewText);
              }
              const value = format === "txt" && sourceVar ? `{{${sourceVar}}}` : "";
              onAdd(
                newStep("write", {
                  value: value || null,
                  variable: sourceVar || (mappedVars.length ? mappedVars.join(",") : "") || null,
                  resilience: initial?.resilience ?? null,
                  label: `Write ${fileName || "file"}.${format}`,
                  meta,
                }),
              );
              toast(
                "success",
                isEdit
                  ? `Write step updated -> ${fullPath}`
                  : `Write step -> ${fullPath} (${writeMode})`,
              );
              onClose();
            }}
          >
            {isEdit ? "Save changes" : "Add Write step"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function DeleteFileSheet({
  onAdd,
  onClose,
  variables,
  initial,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  variables: string[];
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
}) {
  const isEdit = !!initial;
  const initialMeta = initial?.meta ?? {};
  const [filePath, setFilePath] = useState(initialMeta["filePath"] ?? initial?.value ?? "");
  const [mode, setMode] = useState<"whole" | "first" | "last" | "nth">(
    (initialMeta["mode"] as "whole" | "first" | "last" | "nth" | undefined) ?? "whole",
  );
  const [lineNumber, setLineNumber] = useState(initialMeta["line"] ?? "1");
  const [showWorkspace, setShowWorkspace] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const fileName = (filePath.split(/[/\\]/).pop() ?? filePath).trim();
  return (
    <Modal open onClose={onClose} title={isEdit ? "Edit delete" : "Delete — file to remove"}>
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <p className="text-xs text-muted">
          Deletes only inside the AI workspace — pick a saved file below. Anything outside is
          refused at replay, so there is no OS file picker here on purpose.
        </p>
        <div className="flex gap-2">
          <Button variant="primary" size="sm" onClick={() => setShowWorkspace(true)}>
            Browse saved
          </Button>
        </div>
        {showWorkspace ? (
          <WorkspaceFilePicker
            onPick={(abs) => {
              setShowWorkspace(false);
              setFilePath(abs);
            }}
            onClose={() => setShowWorkspace(false)}
            title="Choose a saved file to delete"
          />
        ) : null}
        <Input
          placeholder="File path — usually a workspace file name"
          value={filePath}
          onChange={(e) => setFilePath(e.target.value)}
        />
        <ValueAssist
          variables={variables}
          onInsertVar={(token) =>
            setFilePath((prev) => (prev ? `${prev}{{${token}}}` : `{{${token}}}`))
          }
        />
        <label className="block text-xs font-medium text-text">
          What to delete
          <select
            value={mode}
            onChange={(e) => setMode(e.target.value as typeof mode)}
            className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            <option value="whole">Whole file — remove it completely</option>
            <option value="first">First line / first row</option>
            <option value="last">Last line / last row</option>
            <option value="nth">Nth line / row</option>
          </select>
        </label>
        {mode === "nth" ? (
          <Input
            placeholder="Line number (1-based)"
            value={lineNumber}
            onChange={(e) => setLineNumber(e.target.value.replace(/\D/g, ""))}
          />
        ) : null}
        {fileName ? (
          <p className="rounded-lg border border-line bg-surface2 px-3 py-2 text-xs text-text">
            {mode === "whole" ? (
              <>
                Will delete <strong>{fileName}</strong> at replay.
              </>
            ) : (
              <>
                Will delete{" "}
                <strong>
                  {mode === "first"
                    ? "the first line"
                    : mode === "last"
                      ? "the last line"
                      : `line ${lineNumber || "?"}`}
                </strong>{" "}
                of <strong>{fileName}</strong> at replay (rest of the file stays).
              </>
            )}
          </p>
        ) : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!filePath.trim()} onClick={() => setConfirming(true)}>
            {isEdit ? "Save changes" : "Add delete step"}
          </Button>
        </div>
      </div>
      <ConfirmDialog
        open={confirming}
        onClose={() => setConfirming(false)}
        onConfirm={() => {
          const ext = filePath.split(".").pop()?.toLowerCase() ?? "";
          const format = ["txt", "csv", "xlsx", "xls", "json"].includes(ext)
            ? ext === "xls"
              ? "xlsx"
              : ext
            : "txt";
          const modeLabel =
            mode === "whole"
              ? ""
              : mode === "first"
                ? " first line"
                : mode === "last"
                  ? " last line"
                  : ` line ${lineNumber || "?"}`;
          onAdd(
            newStep("delete", {
              value: filePath.trim(),
              resilience: initial?.resilience ?? null,
              label: `Delete ${fileName || "file"}${modeLabel}`,
              meta: {
                filePath: filePath.trim(),
                fileName,
                mode,
                line: lineNumber || "1",
                format,
              },
            }),
          );
          toast(
            "success",
            isEdit ? "Delete step updated" : `Delete step added for ${fileName || "file"}`,
          );
          setConfirming(false);
          onClose();
        }}
        title={`Delete ${fileName || "file"}?`}
        confirmLabel={isEdit ? "Save changes" : "Add delete step"}
        message={
          <>
            At replay this removes{" "}
            <strong>
              {mode === "whole"
                ? fileName || filePath
                : mode === "first"
                  ? `the first line of ${fileName || filePath}`
                  : mode === "last"
                    ? `the last line of ${fileName || filePath}`
                    : `line ${lineNumber || "?"} of ${fileName || filePath}`}
            </strong>{" "}
            from the AI workspace. This cannot be undone.
          </>
        }
      />
    </Modal>
  );
}

/**
 * Warns about `{{tokens}}` with no saved value (they stop the run at
 * replay) and offers the near-miss saved value in one click. Warning only —
 * never blocking: the value may legitimately arrive from a later-added step.
 */
function UnknownVarsHint({
  text,
  variables,
  onFix,
}: {
  text: string;
  variables: string[];
  onFix: (token: string, suggestion: string) => void;
}) {
  const unknown = useMemo(() => {
    const tokens = new Set<string>();
    const re = /\{\{\s*([A-Za-z0-9_]+)\s*\}\}/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(text)) !== null) tokens.add(m[1]);
    return Array.from(tokens).filter(
      (t) => t.toLowerCase() !== "clipboard" && !variables.includes(t),
    );
  }, [text, variables]);
  if (!unknown.length) return null;
  return (
    <div className="space-y-1 rounded-xl border border-line bg-surface px-3 py-2 text-[11px]">
      {unknown.map((t) => {
        const s = suggestVarName(t, variables);
        return (
          <p key={t} className="text-text">
            {`{{${t}}}`} has no saved value yet — the step would stop at replay.{" "}
            {s ? (
              <button
                type="button"
                className="text-brand-500 hover:underline"
                onClick={() => onFix(t, s)}
              >
                Use {`{{${s}}}`} instead
              </button>
            ) : null}
          </p>
        );
      })}
    </div>
  );
}

/** One user-facing "Add logic / AI" surface. A Smart step is authored by
 * AI once and replays as verified Rhai with zero model calls; an AI step
 * thinks on every replay and can use browser, file, and connected-app tools.
 * Simple conditions stay native (no AI) and route to the Conditions sheet. */
export function AgentStepSheet({
  onAdd,
  onClose,
  variables,
  varValues,
  initial,
  initialMode = "choose",
  onAi,
  onCondition,
  sessionId,
  pageId,
  profileId,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  variables: string[];
  varValues: Record<string, string>;
  initial?: DraftStep | null;
  initialMode?: "choose" | "script";
  onAi?: () => void;
  onCondition?: () => void;
  sessionId?: string | null;
  pageId?: string | null;
  profileId?: string | null;
}) {
  const [mode, setMode] = useState<"choose" | "script" | "ai">(
    initialMode === "script" ? "script" : "choose",
  );
  const [providers, setProviders] = useState<AdapterStatus[] | null>(null);
  useEffect(() => {
    let cancelled = false;
    fetchProviderStatus()
      .then((list) => {
        if (!cancelled) setProviders(list.filter((p) => p.configured));
      })
      .catch(() => {
        if (!cancelled) setProviders([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  const providerLine =
    providers === null
      ? "Checking AI providers..."
      : providers.length
        ? `Connected: ${providers.map((p) => p.displayName).join(", ")}`
        : "No AI provider connected. Simple conditions still work; Smart step generation and AI steps need one.";
  if (mode === "script") {
    return (
      <Modal open onClose={onClose} title={initial ? "Edit smart step" : "Smart step (Rhai)"}>
        <ScriptStepForm
          onAdd={onAdd}
          onClose={onClose}
          variables={variables}
          varValues={varValues}
          initial={initial}
          sessionId={sessionId}
          pageId={pageId}
          profileId={profileId}
        />
      </Modal>
    );
  }
  return (
    <Modal open onClose={onClose} title="Add logic or AI">
      <div className="space-y-3">
        <p className="text-xs text-muted">
          Mix browser actions, Smart logic, and AI freely. You can add more at any point — this
          never locks the recording into a mode.
        </p>
        <p className="text-[11px] text-faint" data-testid="agent-provider-line">
          {providerLine}
        </p>
        {onCondition ? (
          <button
            type="button"
            data-testid="agent-choose-condition"
            onClick={() => onCondition?.()}
            className="w-full rounded-xl border border-line bg-surface px-3 py-3 text-left transition-colors hover:border-brand-500/60 hover:bg-brand-500/5"
          >
            <span className="flex items-center gap-2 text-sm font-medium text-text">
              <Layers size={14} /> Simple condition — no AI
            </span>
            <span className="mt-1 block text-xs text-muted">
              If an element exists, contains text, or a number is above or below a value. Choose and
              fill it in.
            </span>
          </button>
        ) : null}
        <button
          type="button"
          data-testid="agent-choose-script"
          onClick={() => setMode("script")}
          className="w-full rounded-xl border border-line bg-surface px-3 py-3 text-left transition-colors hover:border-brand-500/60 hover:bg-brand-500/5"
        >
          <span className="flex items-center gap-2 text-sm font-medium text-text">
            <Bot size={14} /> Smart step — AI writes Rhai once
          </span>
          <span className="mt-1 block text-xs text-muted">
            Describe a browser action, wait, condition, or transform. Keres has the full page tool
            set, proves it live, then replays it free.
          </span>
          <span className="mt-1 block text-[11px] text-faint">
            Generate uses AI. Verification and replay run on this machine.
          </span>
        </button>
        <button
          type="button"
          data-testid="agent-choose-ai"
          onClick={() => {
            if (onAi) {
              setMode("ai");
              onAi();
            }
          }}
          className="w-full rounded-xl border border-line bg-surface px-3 py-3 text-left transition-colors hover:border-brand-500/60 hover:bg-brand-500/5"
        >
          <span className="flex items-center gap-2 text-sm font-medium text-text">
            <Sparkles size={14} /> AI step — thinks every run
          </span>
          <span className="mt-1 block text-xs text-muted">
            Ask AI to summarize, extract, decide, draft, or use connected apps on every replay.
          </span>
          <span className="mt-1 block text-[11px] text-faint">
            Needs a connected AI provider each run. Cost is tracked per step.
          </span>
        </button>
        <div className="flex justify-end">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
        </div>
      </div>
    </Modal>
  );
}

/** Script authoring form shared by the Agent sheet and Script-step editing. */
function ScriptStepForm({
  onAdd,
  onClose,
  variables,
  varValues,
  initial,
  sessionId,
  pageId,
  profileId,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  variables: string[];
  varValues: Record<string, string>;
  initial?: DraftStep | null;
  sessionId?: string | null;
  pageId?: string | null;
  profileId?: string | null;
}) {
  const [frag, setFrag] = useState<ScriptFragment | null>(
    initial?.script
      ? {
          source: initial.script.source,
          variable: initial.variable ?? "",
          hash: initial.script.verifiedOutputHash ?? null,
          verifiedFor: initial.script.verifiedOutputHash ? initial.script.source : null,
          batch: initial.script.batch ?? null,
        }
      : null,
  );
  const [busy, setBusy] = useState(false);
  const editorRef = useRef<ScriptStepEditorHandle>(null);
  const add = async () => {
    if (!frag?.source.trim()) {
      toast("error", "Describe or write a script first.");
      return;
    }
    if (!frag.variable.trim()) {
      toast("error", "Choose the variable that should receive the result.");
      return;
    }
    setBusy(true);
    try {
      let hash = frag.hash;
      if (frag.verifiedFor !== frag.source) {
        const proof = await editorRef.current?.verify();
        if (!proof?.ok) {
          toast(
            "error",
            proof?.error
              ? `The script did not verify — ${proof.error}`
              : "The script did not verify — fix the reported problem and add it again.",
          );
          return;
        }
        hash = proof.hash ?? hash;
      }
      onAdd(
        newStep("script", {
          script: {
            source: frag.source,
            version: 1,
            verifiedOutputHash: hash,
            batch: frag.batch ?? null,
          },
          variable: frag.variable.trim(),
          resilience: initial?.resilience ?? null,
          label: frag.summary?.trim().slice(0, 120) || initial?.label,
        }),
      );
      toast("success", initial ? "Script updated." : "Script step added.");
      onClose();
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="space-y-2">
      <ScriptStepEditor
        ref={editorRef}
        initialSource={frag?.source}
        initialVariable={frag?.variable}
        initialHash={frag?.hash}
        variables={variables}
        varValues={varValues}
        sessionId={sessionId}
        pageId={pageId}
        profileId={profileId}
        onChange={(next) => setFrag(next)}
      />
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onClose}>
          Cancel
        </Button>
        <Button
          variant="primary"
          onClick={() => void add()}
          disabled={busy || !frag?.source.trim() || !frag.variable.trim()}
        >
          {busy ? "Proving…" : initial ? "Save changes" : "Add script step"}
        </Button>
      </div>
    </div>
  );
}

const AI_PRESETS: Array<{ label: string; prompt: string }> = [
  {
    label: "Summarize",
    prompt: "Summarize the most important points on this page in five bullets.",
  },
  {
    label: "Extract fields",
    prompt: "Extract the key fields from this page and name each one clearly.",
  },
  {
    label: "Decide",
    prompt: "Decide whether this page shows the condition I need, and explain briefly.",
  },
  {
    label: "Draft text",
    prompt: "Write a short, professional message based on the content on this page.",
  },
  {
    label: "Use an app",
    prompt: "Send the summary to [destination] using the connected app I choose.",
  },
];

function AiSheet({
  onAdd,
  onClose,
  variables,
  varValues,
  initial,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  variables: string[];
  varValues: Record<string, string>;
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
}) {
  const isEdit = !!initial;
  const [prompt, setPrompt] = useState(initial?.value ?? "");
  // No answer declarations: the AI names its own answers and every key
  // becomes a saved value (backend splits undeclared JSON answers). Old
  // steps that declared names keep working — their names still route.
  const [provider, setProvider] = useState<string>(initial?.meta?.["provider"] ?? "");
  const [model, setModel] = useState<string>(initial?.meta?.["model"] ?? "");
  const [allowDeletes, setAllowDeletes] = useState(
    (initial?.meta?.["allowDestructive"] ?? "").toLowerCase() === "true",
  );
  const [providers, setProviders] = useState<AdapterStatus[]>([]);
  const [loadingProviders, setLoadingProviders] = useState(false);
  const [showSavedPicker, setShowSavedPicker] = useState(false);
  // Files attached to this step (workspace names). Persisted in meta.files
  // so edit mode restores them and replay hands the same files to the AI.
  const [staged, setStaged] = useState<string[]>(() => {
    try {
      const parsed = JSON.parse(initial?.meta?.["files"] ?? "[]") as unknown;
      return Array.isArray(parsed) ? parsed.filter((f): f is string => typeof f === "string") : [];
    } catch {
      return [];
    }
  });
  // Saved files only — the Files page manages uploads, so the AI step just
  // picks from the workspace. The picker stays open: pick several files in
  // a row, Done when finished.
  const attachSaved = (abs: string) => {
    const name = abs.split(/[/\\]/).pop() ?? abs;
    setStaged((prev) => (prev.includes(name) ? prev : [...prev, name]));
  };
  const promptRef = useRef<HTMLTextAreaElement | null>(null);
  const insertIntoPrompt = useCallback(
    (token: string) => {
      const el = promptRef.current;
      const insertion = token.includes("{{") ? token : `{{${token}}}`;
      if (el && typeof el.selectionStart === "number") {
        const start = el.selectionStart;
        const end = el.selectionEnd ?? start;
        const next = prompt.slice(0, start) + insertion + prompt.slice(end);
        setPrompt(next);
        requestAnimationFrame(() => {
          el.focus();
          const pos = start + insertion.length;
          el.setSelectionRange(pos, pos);
        });
      } else {
        setPrompt((prev) =>
          prev ? (prev.endsWith(" ") ? `${prev}${insertion}` : `${prev} ${insertion}`) : insertion,
        );
      }
    },
    [prompt],
  );
  // token suggestions parsed from prompt (inputs only — answers are the
  // AI's business now and are never declared here)
  const promptTokens = useMemo(() => {
    const tokens = new Set<string>();
    const re = /\{\{\s*([A-Za-z0-9_]+)\s*\}\}/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(prompt)) !== null) tokens.add(m[1]);
    return Array.from(tokens);
  }, [prompt]);
  const suggestedInputs = useMemo(
    () => promptTokens.filter((t) => variables.includes(t)),
    [promptTokens, variables],
  );
  useEffect(() => {
    let cancelled = false;
    setLoadingProviders(true);
    fetchProviderStatus()
      .then((list) => {
        if (!cancelled) setProviders(list);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setLoadingProviders(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  const configured = useMemo(() => providers.filter((p) => p.configured), [providers]);
  const modelsForProvider = useMemo(() => {
    if (!provider) return [];
    const found = providers.find((p) => String(p.providerId) === provider);
    return found?.models ?? [];
  }, [provider, providers]);
  useEffect(() => {
    if (!provider && configured.length === 1) setProvider(String(configured[0].providerId));
  }, [configured, provider]);
  return (
    <Modal
      open
      onClose={onClose}
      title={
        isEdit
          ? `Edit AI step — decides ${initial?.variable?.trim() ? initial.variable : "its own answers"}`
          : "AI step — let AI fill in values"
      }
    >
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <div className="space-y-1 rounded-xl border border-line bg-surface2/50 p-3 text-xs text-muted">
          <p className="font-medium text-text">Just describe what you want — no setup needed.</p>
          <ul className="list-inside list-disc space-y-0.5">
            <li>
              The AI already sees every saved value, your connected services, and saved files. With
              the recorder browser open it can also see and drive the page.
            </li>
            <li>
              Try: “Summarize the inbox and send it to #sales” · “How many orders are saved?” ·
              “Read the total — if it is over 100, go to step 5”.
            </li>
            <li>To jump somewhere on a condition, ask plainly — no If step needed.</li>
          </ul>
        </div>

        <div className="space-y-2">
          <div className="flex items-center justify-between">
            <p className="text-xs font-medium text-text">Tell the AI what to do</p>
            <span className="text-[11px] text-faint">
              {variables.length
                ? `Sees ${variables.length} saved value${variables.length === 1 ? "" : "s"} automatically`
                : "No saved values yet — answers from page and services"}
            </span>
          </div>
          <textarea
            ref={promptRef}
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            rows={4}
            placeholder="Summarize the inbox and send it to #sales"
            className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          />
          <div className="flex flex-wrap gap-1.5" data-testid="ai-presets">
            {AI_PRESETS.map((preset) => (
              <button
                key={preset.label}
                type="button"
                onClick={() => {
                  setPrompt(preset.prompt);
                  promptRef.current?.focus();
                }}
                className="rounded-full border border-line bg-surface2 px-2.5 py-1 text-[11px] text-muted transition-colors hover:border-brand-500/40 hover:text-text"
              >
                {preset.label}
              </button>
            ))}
          </div>
          <div className="grid grid-cols-2 gap-2">
            <label className="block text-xs font-medium text-text">
              Pin a saved value (optional)
              <span className="block text-[11px] font-normal text-faint">
                Only if you want to force one into the prompt.
              </span>
              <select
                value=""
                onChange={(e) => {
                  const v = e.target.value;
                  if (v) {
                    insertIntoPrompt(`{{${v}}}`);
                    e.target.value = "";
                  }
                }}
                className="mt-1 w-full rounded-xl border border-line bg-surface px-2 py-1.5 text-sm"
              >
                <option value="">Choose a saved value…</option>
                {variables.map((v) => (
                  <option key={v} value={v}>
                    {v} — {varValues[v]?.slice(0, 18) || "—"}
                  </option>
                ))}
                <option value="clipboard">{"{{clipboard}} (live at replay)"}</option>
              </select>
            </label>
          </div>
          {suggestedInputs.length ? (
            <p className="text-[11px] text-faint">
              Uses saved values: {suggestedInputs.join(", ")}
            </p>
          ) : null}
          <UnknownVarsHint
            text={prompt}
            variables={variables}
            onFix={(token, suggestion) => {
              const re = new RegExp(`\\{\\{\\s*${token}\\s*\\}\\}`, "g");
              setPrompt((prev) => prev.replace(re, `{{${suggestion}}}`));
            }}
          />
          <p className="text-[11px] text-faint">
            Tip: each answer becomes a saved value you can use in later steps.
          </p>
          <div className="space-y-2">
            <div className="flex flex-wrap items-center gap-1.5">
              <Button size="sm" variant="secondary" onClick={() => setShowSavedPicker(true)}>
                Attach saved files…
              </Button>
              {staged.length ? (
                <span className="text-[11px] text-faint">
                  {staged.length} file{staged.length === 1 ? "" : "s"} — the AI reads{" "}
                  {staged.length === 1 ? "it" : "them"} with your instruction.
                </span>
              ) : (
                <span className="text-[11px] text-faint">
                  Give the AI files to work with — add uploads on the Files page first.
                </span>
              )}
            </div>
            {staged.length ? (
              <ul className="flex flex-wrap gap-1.5">
                {staged.map((name) => (
                  <li
                    key={name}
                    className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface2 px-2.5 py-1 text-[11px] text-text"
                  >
                    <FileKindIcon name={name} isDir={false} size={12} />
                    <span className="max-w-40 truncate" title={name}>
                      {name}
                    </span>
                    <button
                      type="button"
                      onClick={() => setStaged((prev) => prev.filter((f) => f !== name))}
                      className="text-faint hover:text-danger"
                      aria-label={`Remove ${name}`}
                    >
                      ×
                    </button>
                  </li>
                ))}
              </ul>
            ) : null}
          </div>
        </div>
        {showSavedPicker ? (
          <WorkspaceFilePicker
            onPick={(abs) => attachSaved(abs)}
            onClose={() => setShowSavedPicker(false)}
            title="Attach saved files — tap each file, then Done"
            selectionTray={staged}
          />
        ) : null}

        <div className="rounded-xl border border-line bg-surface2/50 p-3">
          <p className="text-xs font-medium text-text">Answers — the AI decides</p>
          <p className="mt-0.5 text-[11px] text-faint">
            No need to name anything: the AI returns named answers (for example username and
            password) and each one automatically becomes a saved value for later steps. Preview
            below to see what it saved.
          </p>
        </div>

        <details className="rounded-xl border border-line bg-surface2/50 px-3 py-2">
          <summary className="cursor-pointer text-xs font-medium text-text">
            Advanced: specific provider or model
          </summary>
          <div className="grid grid-cols-2 gap-2 pt-2">
            <label className="block text-xs font-medium text-text">
              Provider
              <select
                value={provider}
                onChange={(e) => {
                  setProvider(e.target.value);
                  setModel("");
                }}
                className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
              >
                <option value="">{loadingProviders ? "Loading…" : "Auto (first connected)"}</option>
                {providers.map((p) => (
                  <option key={String(p.providerId)} value={String(p.providerId)}>
                    {String(p.providerId)}
                    {p.configured ? " ✓" : ""}
                  </option>
                ))}
              </select>
            </label>
            <div>
              <ModelPicker
                key={provider || "auto"}
                idPrefix="human-model"
                allowAuto
                emptyHint="Auto — first connected model."
                models={modelsForProvider}
                value={model}
                onChange={setModel}
              />
            </div>
          </div>
        </details>
        {configured.length === 0 ? (
          <p className="text-xs text-amber-600">
            No AI provider connected. Connect one under Workflows, AI providers. Replays pause on AI
            steps until then.
          </p>
        ) : null}

        <label className="flex cursor-pointer items-start gap-2 text-xs text-muted">
          <input
            type="checkbox"
            checked={allowDeletes}
            onChange={(e) => setAllowDeletes(e.target.checked)}
            className="mt-0.5 accent-brand-500"
          />
          <span>
            Allow this step to delete things
            <span className="block text-[11px] text-faint">
              Reads and ordinary actions always run. This only unlocks delete-type actions (trash,
              remove) in connected services and saved files.
            </span>
          </span>
        </label>

        <p className="text-[11px] text-faint">
          Replay runs this step live and the run log shows what the AI did — answers become saved
          values for later steps automatically.
        </p>

        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={!prompt.trim()}
            onClick={() => {
              // The prompt goes in untouched: no {{answer}} tokens are ever
              // appended (the model names its own answers), so instructions
              // can never poison themselves.
              const meta: Record<string, string> = {};
              if (provider) meta["provider"] = provider;
              if (model) meta["model"] = model;
              if (allowDeletes) meta["allowDestructive"] = "true";
              if (staged.length) meta["files"] = JSON.stringify(staged);
              onAdd(
                newStep("ai", {
                  value: prompt,
                  variable: "",
                  resilience: initial?.resilience ?? null,
                  label: prompt.trim().slice(0, 120) || "AI step",
                  meta,
                }),
              );
              toast(
                "success",
                isEdit ? "AI step updated" : "AI step added — it names its own answers",
              );
              onClose();
            }}
          >
            {isEdit ? "Save changes" : "Add AI step"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function ExportSheet({
  onClose,
  sessionId,
  pageId,
  steps,
}: {
  onClose: () => void;
  sessionId: string | null;
  pageId: string | null;
  steps: DraftStep[];
}) {
  const [mode, setMode] = useState<"manual" | "ai">("manual");
  const [selector, setSelector] = useState("");
  const [attribute, setAttribute] = useState("text");
  const [format, setFormat] = useState("json");
  const [filename, setFilename] = useState("");
  const [prompt, setPrompt] = useState("");
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<string | null>(null);
  const hasLive = Boolean(sessionId && pageId);
  const manualExtract = async () => {
    if (!hasLive || !selector.trim()) {
      toast("error", "Pick a selector and make sure the browser is running.");
      return;
    }
    setBusy(true);
    try {
      const script = `(() => { ${SHADOW_RESOLVE_JS} const el=__keresResolveEl(${JSON.stringify(selector)}); if(!el) return JSON.stringify({ok:false}); let v=""; const a=${JSON.stringify(attribute)}; if(a==="text") v=(el.innerText||el.textContent||"").trim(); else if(a==="value") v=el.value||""; else if(a==="href") v=el.href||el.getAttribute("href")||""; else v=el.getAttribute(a)||""; return JSON.stringify({ok:true,value:v}); })()`;
      const res = await runAutomation(sessionId!, { type: "evaluate", pageId: pageId!, script });
      const raw = typeof res.data === "string" ? res.data : JSON.stringify(res.data);
      let parsed: { ok: boolean; value?: string } = { ok: false };
      try {
        parsed = JSON.parse(raw);
      } catch {
        /* fallback */
      }
      if (!parsed.ok) {
        toast("error", "Element not found on the page — check the selector.");
        return;
      }
      let content = parsed.value ?? "";
      if (format === "json") content = JSON.stringify([{ value: parsed.value }], null, 2);
      else if (format === "csv") content = `value\n"${(parsed.value ?? "").replace(/"/g, '""')}"\n`;
      const saved = await saveExtractFile({
        content,
        format,
        filename: filename || "keres-manual",
      });
      setPreview(content.slice(0, 4000));
      toast("success", `Saved to ${saved.path} (${saved.bytes} bytes)`);
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 300));
    } finally {
      setBusy(false);
    }
  };
  const aiExtract = async () => {
    if (!prompt.trim()) {
      toast("error", "Describe what to extract.");
      return;
    }
    if (!hasLive) {
      toast("error", "Start the browser — AI reads the live page.");
      return;
    }
    setBusy(true);
    try {
      const script = `(() => { const t=(document.body.innerText||document.documentElement.innerText||"").slice(0, 12000); return JSON.stringify({text:t, url: location.href, title: document.title}); })()`;
      const res = await runAutomation(sessionId!, { type: "evaluate", pageId: pageId!, script });
      const raw = typeof res.data === "string" ? res.data : JSON.stringify(res.data);
      const snap: { text: string } = { text: "" };
      try {
        const p = JSON.parse(raw);
        snap.text =
          typeof p === "string"
            ? ((JSON.parse(p).text as string) ?? p)
            : ((p.text as string) ?? raw);
      } catch {
        snap.text = raw;
      }
      const cleaned = await aiClean({ rawText: snap.text, prompt: prompt.trim(), format });
      setPreview(cleaned.slice(0, 4000));
      const saved = await saveExtractFile({
        content: cleaned,
        format,
        filename: filename || "keres-ai",
      });
      toast("success", `AI extract saved to ${saved.path}`);
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 350));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal open onClose={onClose} title="Export data">
      <div className="space-y-3">
        <div className="flex gap-2">
          <Button
            variant={mode === "manual" ? "primary" : "secondary"}
            size="sm"
            onClick={() => setMode("manual")}
          >
            <Copy size={12} /> Manual
          </Button>
          <Button
            variant={mode === "ai" ? "primary" : "secondary"}
            size="sm"
            onClick={() => setMode("ai")}
          >
            <Sparkles size={12} /> Ask AI
          </Button>
          <span className="ml-auto text-[11px] text-faint">
            {hasLive ? "Live page ✓" : "Start browser for live extract"}
          </span>
        </div>
        {mode === "manual" ? (
          <>
            <p className="text-xs text-muted">
              Pick an element on the last page and save its content. Choose a file format — saved
              under <code className="rounded bg-surface2 px-1">data/extracts</code>.
            </p>
            <Input
              placeholder="Selector — e.g. table, .results, #content"
              value={selector}
              onChange={(e) => setSelector(e.target.value)}
            />
            <div className="flex gap-2">
              <select
                value={attribute}
                onChange={(e) => setAttribute(e.target.value)}
                className="rounded-xl border border-line bg-surface px-3 py-2 text-sm"
              >
                <option value="text">Text</option>
                <option value="value">Value</option>
                <option value="href">Link</option>
                <option value="html">HTML</option>
              </select>
              <select
                value={format}
                onChange={(e) => setFormat(e.target.value)}
                className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
              >
                <option value="json">JSON (.json)</option>
                <option value="csv">CSV (.csv)</option>
                <option value="xlsx">Excel (.xlsx)</option>
                <option value="txt">Text (.txt)</option>
              </select>
            </div>
            <Input
              placeholder="Filename without extension — e.g. products"
              value={filename}
              onChange={(e) => setFilename(e.target.value)}
            />
            <Button
              variant="primary"
              onClick={() => void manualExtract()}
              disabled={busy || !selector.trim()}
              className="w-full"
            >
              <Download size={12} /> {busy ? "Saving…" : "Extract & save"}
            </Button>
          </>
        ) : (
          <>
            <p className="text-xs text-muted">
              Tell the AI what to get from the last page. It reads the live page, cleans it to your
              format, and saves it.
            </p>
            <textarea
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
              rows={3}
              placeholder='E.g. "Get all product names, prices and ratings as a table with columns name, price, rating"'
              className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
            />
            <div className="flex gap-2">
              <select
                value={format}
                onChange={(e) => setFormat(e.target.value)}
                className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
              >
                <option value="json">JSON (.json)</option>
                <option value="csv">CSV (.csv)</option>
                <option value="xlsx">Excel (.xlsx)</option>
                <option value="txt">Text (.txt)</option>
              </select>
              <Input
                placeholder="Filename — e.g. report"
                value={filename}
                onChange={(e) => setFilename(e.target.value)}
                className="flex-1"
              />
            </div>
            {steps.length > 0 ? (
              <p className="text-[11px] text-faint">
                {steps.length} steps recorded — AI will read the page after the last step.
              </p>
            ) : null}
            <Button
              variant="primary"
              onClick={() => void aiExtract()}
              disabled={busy || !prompt.trim()}
              className="w-full"
            >
              <Sparkles size={12} /> {busy ? "Asking AI…" : "Ask AI & save"}
            </Button>
            {!hasLive ? (
              <p className="text-xs text-amber-600">
                Tip: hit Record and navigate to the page first so there is live content to extract.
              </p>
            ) : null}
          </>
        )}
        {preview ? (
          <div className="rounded-xl border border-line bg-surface2 p-3">
            <p className="mb-1 text-xs font-medium text-text">Preview</p>
            <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words text-[11px] text-muted">
              {preview}
            </pre>
          </div>
        ) : null}
        <div className="flex justify-end">
          <Button variant="ghost" onClick={onClose}>
            Close
          </Button>
        </div>
      </div>
    </Modal>
  );
}
