import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Clock,
  Copy,
  Download,
  Eye,
  FolderOpen,
  GripVertical,
  Loader2,
  MousePointer2,
  Pause,
  Pencil,
  Play,
  Plus,
  Repeat,
  RotateCcw,
  Save,
  Sparkles,
  Square,
  Trash2,
  Wrench,
  type LucideIcon,
} from "lucide-react";

import { Button, Card, Input, Modal, toast } from "./ui";
import { ModelPicker } from "./ModelPicker";
import { logInfo, logError } from "../services/logger";
import { runAutomation } from "../services/automation";
import { activatePage, closePage, createPage, listPages } from "../services/session";
import {
  aiClean,
  aiRun,
  filePreview,
  getCaptureScript,
  getDrainScript,
  saveExtractFile,
} from "../services/humanRecording";
import type { MaterializedStep } from "../services/humanRecording";
import { providerStatus as fetchProviderStatus } from "../services/agent";
import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";
import {
  KIND_LABEL,
  assistSummary,
  evaluateFailure,
  formatLocator,
  isPrivilegedPage,
  newStep,
  parseEvaluateData,
  processDrainedEvents,
  resilienceBadge,
  resolveVars,
  semanticLocator,
  splitVarToken,
  type AttachIssue,
  type DrainedPageItem,
  type DraftStep,
} from "../lib/humanFlow";
import type {
  ActionResult,
  AdapterStatus,
  AutomationOperation,
  ElementTarget,
  HumanCondition,
  HumanRecording,
  HumanStep,
  HumanStepKind,
  Locator,
  OnStuck,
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
  read: Eye,
  write: Save,
  setVariable: Save,
  restart: RotateCcw,
  loop: Repeat,
  loopEnd: Square,
};

function toDisplayValue(step: DraftStep): string {
  if ((step.kind === "extract" || step.kind === "read") && step.variable) {
    const scope = step.meta["scope"] || step.meta["source"] || "";
    if (step.kind === "read" && step.meta["source"] === "file") {
      return `File ${step.meta["fileName"] ?? step.meta["filePath"] ?? "file"} → saves "${step.variable}" [${step.meta["mode"] ?? "whole"}]`;
    }
    const from = step.locator ? formatLocator(step) : scope === "whole" ? "whole page" : "page";
    return `Saves "${step.variable}" from ${from}`;
  }
  if (step.kind === "ai" && step.variable)
    return `AI decides ${step.variable}: ${(step.value ?? "").slice(0, 60)}`;
  if (step.kind === "write")
    return `${step.meta["path"] ?? step.value ?? "file"} (${step.meta["format"] ?? "txt"}) [${step.meta["writeMode"] ?? "write"}]`;
  if (step.kind === "read" && !step.selector)
    return `Read whole page → saves "${step.variable ?? ""}"`;
  if (step.kind === "fill" || step.kind === "type")
    return `${formatLocator(step)} = ${step.value ?? ""}`;
  if (step.kind === "click") return formatLocator(step);
  if (step.kind === "navigate") return step.url ?? "";
  if (step.kind === "wait") {
    const ms = Number(step.value ?? step.meta["ms"] ?? "1500");
    const sec = (ms / 1000).toFixed(ms % 1000 === 0 ? 0 : 2);
    return `${sec}s (${ms}ms)`;
  }
  if (step.kind === "if" && step.condition)
    return `If ${step.condition.expected} (${step.condition.operator})`;
  if (step.kind === "press") return step.key ?? step.value ?? "";
  if (step.kind === "tabOpen") return `${step.url ?? ""} [${step.meta["tag"] ?? step.value ?? ""}]`;
  if (step.kind === "tabSwitch" || step.kind === "tabClose")
    return step.value ?? step.meta["target"] ?? "";
  if (step.kind === "setVariable" && step.variable)
    return `Set "${step.variable}" = ${step.value ?? ""}`;
  if (step.kind === "restart") return "Restart from step 1 (closes tabs opened by this run)";
  if (step.kind === "loop") {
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
function TargetLine({ step }: { step: { selector?: string | null; locator?: Locator | null } }) {
  return (
    <p className="truncate font-mono text-[11px] text-muted" title={step.selector ?? undefined}>
      {formatLocator(step)}
    </p>
  );
}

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
    </>
  );
}

const PICKER_ENTER = `(() => { if (window.__keresPickActive) return "already picking"; window.__keresPickActive = true; window.__keresPickResult = null; const style = document.createElement('style'); style.id = '__keres_pick_style'; style.textContent = '*{cursor:crosshair !important} [data-keres-pick-hover]{outline:2px solid #7c3aed !important; outline-offset:2px; background:rgba(124,58,237,0.12) !important}'; document.head.appendChild(style); let last = null; function cssPath(el) { if (!el || el === document.documentElement) return "html"; const parts = []; let cur = el; let depth = 0; while (cur && cur !== document.documentElement && depth < 6) { let sel = cur.tagName.toLowerCase(); if (cur.id) { sel += "#" + CSS.escape(cur.id); parts.unshift(sel); break; } if (cur.classList && cur.classList.length > 0) { const cls = Array.from(cur.classList).slice(0,2).map(c => "."+CSS.escape(c)).join(""); sel += cls; } const parent = cur.parentElement; if (parent) { const siblings = Array.from(parent.children).filter(c => c.tagName === cur.tagName); if (siblings.length > 1) { const idx = siblings.indexOf(cur) + 1; sel += ":nth-of-type(" + idx + ")"; } } parts.unshift(sel); cur = cur.parentElement; depth++; } return parts.join(" > "); } function iRole(el){var t=el.tagName.toLowerCase();if(t==="button")return "button";if(t==="a")return "link";if(t==="textarea")return "textbox";if(t==="select")return "combobox";if(t==="img")return "img";if(t==="label")return "label";if(t.charAt(0)==="h"&&t.length===2&&+t.charAt(1)>=1&&+t.charAt(1)<=6)return "heading";if(t==="input"){var ty=(el.getAttribute("type")||"").toLowerCase();if(ty==="checkbox")return "checkbox";if(ty==="radio")return "radio";if(ty==="submit"||ty==="button"||ty==="image"||ty==="reset")return "button";return "textbox";}return null;} function aName(el){var v=el.getAttribute("aria-label");if(v&&v.trim())return v.trim().slice(0,80);try{if(el.id){var lab=document.querySelector('label[for="'+String(el.id).replace(/"/g,"")+'"]');if(lab){var lt=((lab.innerText||lab.textContent)||"").trim();if(lt)return lt.slice(0,80);}}}catch(_){}v=el.getAttribute("name");if(v&&v.trim())return v.trim().slice(0,80);v=el.getAttribute("placeholder");if(v&&v.trim())return v.trim().slice(0,80);v=el.getAttribute("alt");if(v&&v.trim())return v.trim().slice(0,80);var tag=el.tagName.toLowerCase(),ty2=(el.getAttribute("type")||"").toLowerCase();if((tag==="input"&&(ty2==="submit"||ty2==="button"||ty2==="reset"))||(tag==="button"&&!(((el.innerText||el.textContent)||"").trim()))){var vv=(el.value||"").trim();if(vv)return vv.slice(0,80);}v=el.getAttribute("title");if(v&&v.trim())return v.trim().slice(0,80);return null;} function onMove(e) { const el = document.elementFromPoint(e.clientX, e.clientY); if (!el) return; if (last && last !== el) last.removeAttribute('data-keres-pick-hover'); last = el; el.setAttribute('data-keres-pick-hover','1'); } function cleanup() { document.removeEventListener('mousemove', onMove, true); document.removeEventListener('click', onClick, true); document.removeEventListener('keydown', onKey, true); if (last) last.removeAttribute('data-keres-pick-hover'); const s = document.getElementById('__keres_pick_style'); if (s) s.remove(); window.__keresPickActive = false; } function onClick(e) { e.preventDefault(); e.stopPropagation(); e.stopImmediatePropagation(); const el = document.elementFromPoint(e.clientX, e.clientY) || e.target; const selector = cssPath(el); const text = (el.innerText || el.textContent || "").trim().slice(0,300); const tag = el.tagName.toLowerCase(); const href = el.tagName === "A" ? (el.href || el.getAttribute("href") || null) : null; const anchor = el.closest ? el.closest('a[href]') : null; const finalHref = href || (anchor ? (anchor.href || anchor.getAttribute("href") || null) : null); window.__keresPickResult = { selector, tag, text, role: el.getAttribute("role") || iRole(el), name: aName(el), testId: el.getAttribute("data-testid") || el.getAttribute("data-test-id") || null, href: finalHref, pageUrl: location.href, pickedAt: Date.now() }; cleanup(); } function onKey(e) { if (e.key === "Escape") { window.__keresPickResult = { cancelled: true }; cleanup(); } } document.addEventListener('mousemove', onMove, true); document.addEventListener('click', onClick, true); document.addEventListener('keydown', onKey, true); return "picking"; })();`;
const PICKER_POLL = `JSON.stringify(window.__keresPickResult || null)`;
const PICKER_CANCEL = `(() => { window.__keresPickResult = { cancelled: true }; window.__keresPickActive = false; const s = document.getElementById('__keres_pick_style'); if (s) s.remove(); const h = document.querySelector('[data-keres-pick-hover]'); if (h) h.removeAttribute('data-keres-pick-hover'); return "cancelled"; })()`;

type PickResult = {
  selector: string;
  tag: string;
  text: string;
  role?: string | null;
  name?: string | null;
  testId?: string | null;
  href?: string | null;
  pageUrl?: string;
  cancelled?: boolean;
};

async function pickOnPage(sessionId: string, pageId: string): Promise<PickResult | null> {
  try {
    await runAutomation(sessionId, { type: "evaluate", pageId, script: PICKER_ENTER });
  } catch {
    return null;
  }
  const deadline = Date.now() + 15000;
  while (Date.now() < deadline) {
    await new Promise((r) => setTimeout(r, 350));
    try {
      const res = await runAutomation(sessionId, { type: "evaluate", pageId, script: PICKER_POLL });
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
    await runAutomation(sessionId, { type: "evaluate", pageId, script: PICKER_CANCEL });
  } catch {
    /* ignore */
  }
  return null;
}

function VariableSelect({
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

export function HumanRecorder({
  profileId,
  sessionId,
  pageId,
  onSaved,
  onClose,
}: {
  profileId: string;
  sessionId: string | null;
  pageId: string | null;
  onSaved: () => void;
  onClose: () => void;
}) {
  const draft = useHumanRecorderDraft();
  const steps = draft.steps;
  const name = draft.name;
  const setName = draft.setName;
  const addStepRaw = draft.addStep;
  const removeStep = draft.removeStep;
  const [isRecording, setIsRecording] = useState(false);
  const [isPaused, setIsPaused] = useState(false);
  const [showExtract, setShowExtract] = useState(false);
  const [showLogic, setShowLogic] = useState(false);
  const [showAdd, setShowAdd] = useState(false);
  const [showExport, setShowExport] = useState(false);
  const [showRead, setShowRead] = useState(false);
  const [showWrite, setShowWrite] = useState(false);
  const [showAi, setShowAi] = useState(false);
  const pollRef = useRef<number | null>(null);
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

  // tabNames derived from draft + steps history (kept for future UI — currently rendered inline)

  const saveStore = useHumanRecordingStore((s) => s.save);
  const canSave = name.trim().length > 0 && steps.length > 0;
  const canPlay = steps.length > 0;
  const wrapAddStep = useCallback(
    (step: DraftStep) => {
      // capture live variable values so AI preview has real inputs
      if (step.kind === "extract" && step.variable && step.text)
        draft.setVarValue(step.variable!, step.text);
      if (step.kind === "setVariable" && step.variable && step.value)
        draft.setVarValue(step.variable!, step.value);
      addStepRaw(step);
    },
    [addStepRaw, draft],
  );
  const wrapAddSteps = useCallback(
    (list: DraftStep[]) => {
      for (const step of list) {
        if (step.kind === "extract" && step.variable && step.text)
          draft.setVarValue(step.variable!, step.text);
        if (step.kind === "setVariable" && step.variable && step.value)
          draft.setVarValue(step.variable!, step.value);
      }
      draft.addSteps(list);
    },
    [draft],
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
        const pages = await listPages(sessionId);
        await Promise.all(
          pages.map(async (p) => {
            try {
              await runAutomation(sessionId, { type: "evaluate", pageId: p.pageId, script });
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
      const script = await getCaptureScript();
      const pages = await listPages(sessionId);
      const issues: AttachIssue[] = [];
      await Promise.all(
        pages.map(async (p) => {
          if (isPrivilegedPage(p.url)) return;
          try {
            const res = await runAutomation(sessionId, {
              type: "evaluate",
              pageId: p.pageId,
              script,
            });
            const failure = evaluateFailure(res, null);
            if (failure) issues.push({ pageId: p.pageId, reason: `couldn't attach: ${failure}` });
          } catch (e) {
            const failure = evaluateFailure(null, e);
            if (failure) issues.push({ pageId: p.pageId, reason: `couldn't attach: ${failure}` });
          }
        }),
      );
      reportAttachIssues(issues);
    } catch {
      /* ignore */
    }
  }, [sessionId, reportAttachIssues]);

  const drainEvents = useCallback(async () => {
    if (!sessionId || isPaused || showLogic) return;
    try {
      const drainScript = await getDrainScript();
      const capScript = await getCaptureScript();
      let pages: Array<{ pageId: string; url: string; title: string }> = [];
      try {
        pages = (await listPages(sessionId)) as unknown as typeof pages;
      } catch {
        return;
      }
      // Ensure capture is installed on every page (idempotent — re-installs after reloads).
      const attachIssues: AttachIssue[] = [];
      await Promise.all(
        pages.map(async (p) => {
          if (isPrivilegedPage(p.url)) return;
          try {
            const res = await runAutomation(sessionId, {
              type: "evaluate",
              pageId: p.pageId,
              script: capScript,
            });
            const failure = evaluateFailure(res, null);
            if (failure)
              attachIssues.push({ pageId: p.pageId, reason: `couldn't attach: ${failure}` });
          } catch (e) {
            const failure = evaluateFailure(null, e);
            if (failure)
              attachIssues.push({ pageId: p.pageId, reason: `couldn't attach: ${failure}` });
          }
        }),
      );
      // Drain every page; the envelope reports events + which tab is visible.
      const items: DrainedPageItem[] = [];
      await Promise.all(
        pages.map(async (p) => {
          if (isPrivilegedPage(p.url)) return;
          let res: ActionResult | null = null;
          try {
            res = await runAutomation(sessionId, {
              type: "evaluate",
              pageId: p.pageId,
              script: drainScript,
            });
          } catch (e) {
            const failure = evaluateFailure(null, e);
            if (failure && !attachIssues.some((i) => i.pageId === p.pageId))
              attachIssues.push({ pageId: p.pageId, reason: `couldn't read: ${failure}` });
            return;
          }
          const failure = evaluateFailure(res, null);
          if (failure) {
            if (!attachIssues.some((i) => i.pageId === p.pageId))
              attachIssues.push({ pageId: p.pageId, reason: `couldn't read: ${failure}` });
            return;
          }
          const raw = (res?.data as string) ?? "";
          const text = typeof raw === "string" ? raw : JSON.stringify(raw);
          let parsed:
            | { events?: unknown; visible?: unknown; url?: unknown; title?: unknown }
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
              visible?: unknown;
              url?: unknown;
              title?: unknown;
            };
            events = Array.isArray(env.events)
              ? (env.events as Array<Record<string, unknown>>)
              : [];
            visible = Boolean(env.visible);
            if (typeof env.url === "string" && env.url) url = env.url;
            if (typeof env.title === "string" && env.title) title = env.title;
          }
          for (const ev of events) items.push({ pageId: p.pageId, url, title, visible, ev });
        }),
      );
      reportAttachIssues(attachIssues);
      if (!items.length) return;
      // Debug: trace tab-following decisions (helps diagnose second new-tab / switch-tab issues)
      console.log("[HumanRecorder drain]", {
        activePageId,
        items: items.map((i) => ({
          pageId: i.pageId,
          visible: i.visible,
          kind: String(i.ev["kind"] ?? "?"),
        })),
        tabNames: draft.tabNames,
      });
      const { built, followedPageId } = processDrainedEvents(items, activePageId, draft.tabNames);
      if (built.length || followedPageId)
        console.log("[HumanRecorder drain result]", {
          built: built.map((s) => `${s.kind}:${s.value ?? s.selector ?? ""}`),
          followedPageId,
        });
      for (const s of built) addStepRaw(s);
      if (followedPageId && followedPageId !== activePageId) {
        console.log("[HumanRecorder] following visible tab", {
          from: activePageId,
          to: followedPageId,
        });
        setActivePageId(followedPageId);
      }
    } catch {
      /* ignore */
    }
  }, [
    sessionId,
    isPaused,
    showLogic,
    activePageId,
    addStepRaw,
    setActivePageId,
    draft.tabNames,
    reportAttachIssues,
  ]);

  useEffect(() => {
    if (!isRecording || isPaused || showLogic) {
      if (pollRef.current) window.clearInterval(pollRef.current);
      pollRef.current = null;
      return;
    }
    void injectCapture();
    pollRef.current = window.setInterval(() => void drainEvents(), 700);
    return () => {
      if (pollRef.current) window.clearInterval(pollRef.current);
    };
  }, [isRecording, isPaused, showLogic, injectCapture, drainEvents]);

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
      steps: steps.map((s, i) => ({ ...s, seq: i + 1, meta: s.meta ?? {} })) as HumanStep[],
    };
    const saved = await saveStore(recording);
    if (saved) {
      toast("success", `Saved "${saved.name}" — ${saved.steps.length} steps.`);
      draft.clear();
      onSaved();
    } else toast("error", useHumanRecordingStore.getState().error ?? "Could not save recording");
  };

  // Play directly from the editor's current draft (no required save). This
  // replays exactly what is in the step list — edits are included — via an
  // ephemeral draft replay that does not pollute the saved recordings list.
  const [replaying, setReplaying] = useState(false);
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
      const draftSteps = steps.map((s, i) => ({
        ...s,
        seq: i + 1,
        meta: s.meta ?? {},
      })) as HumanStep[];
      const displayName = name.trim() || "draft-play";
      logInfo(
        `[human-play] draft replay for profile ${profileId} (${draftSteps.length} steps) name=${displayName}`,
      );
      toast("info", `Replaying ${draftSteps.length} step(s) from editor…`);
      const result = await useHumanRecordingStore
        .getState()
        .replayDraft(profileId, draftSteps, displayName, draft.aiFixBudget ?? null);
      logInfo(
        `[human-play] draft replay returned ${result ? `failedStep=${result.failedStep} completed=${result.completed}/${result.total} error=${result.error}` : "null"}`,
      );
      if (!result) {
        toast("error", useHumanRecordingStore.getState().error ?? "Replay failed");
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

  // AI steps can produce several vars as one comma-separated token ({{username, password}}).
  // Split so every dropdown offers each variable individually — each holds its own value at replay.
  const variables = useMemo(() => {
    const set = new Set<string>();
    for (const s of steps) {
      if (s.variable) {
        for (const v of s.variable
          .split(",")
          .map((x) => x.trim())
          .filter(Boolean))
          set.add(v);
      }
    }
    return Array.from(set);
  }, [steps]);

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
              onClick={() => {
                reportAttachIssues([]);
                setIsRecording(true);
              }}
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
                onClick={() => setIsPaused((v) => !v)}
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

      <div className="flex items-center gap-2">
        <Input
          placeholder="Recording name — e.g. Check inbox and save email"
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

      {!sessionId || !pageId ? (
        <p className="rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-800 dark:bg-amber-950/30 dark:text-amber-200">
          Start the browser for this profile first — recording captures real clicks and typing in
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
              variant="secondary"
              onClick={() => setShowExtract(true)}
              data-testid="human-add-extract"
            >
              <Copy size={12} /> Extract
            </Button>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => setShowRead(true)}
              data-testid="human-add-read"
            >
              <Eye size={12} /> Read
            </Button>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => setShowWrite(true)}
              data-testid="human-add-write"
            >
              <Save size={12} /> Write
            </Button>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => setShowAi(true)}
              data-testid="human-add-ai"
            >
              <Sparkles size={12} /> AI decides
            </Button>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => setShowLogic(true)}
              data-testid="human-add-logic"
            >
              <Eye size={12} /> If
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setShowAdd(true)}
              data-testid="human-add-step"
            >
              <Plus size={12} /> Add
            </Button>
          </div>
        </div>

        {steps.length === 0 ? (
          <div className="px-4 py-10 text-center">
            <MousePointer2 size={20} className="mx-auto text-faint" />
            <p className="mt-2 text-sm text-muted">No steps yet</p>
            <p className="mx-auto mt-1 max-w-sm text-xs text-faint">
              Hit Record and use the browser normally — clicks and typing are captured. Or use Add
              (New tab is first) and Extract to save text as variables.
            </p>
          </div>
        ) : (
          <ul className="flex-1 overflow-y-auto divide-y divide-line pb-8">
            {steps.map((step, idx) => {
              const Icon = KIND_ICON[step.kind] ?? Eye;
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
                  className={`flex items-start gap-3 px-4 py-2.5 transition-colors ${
                    dropIdx === idx && dragSeq !== null && dragSeq !== step.seq
                      ? "bg-brand-500/10"
                      : ""
                  } ${dragSeq === step.seq ? "opacity-40" : ""}`}
                >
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
        Tip: <strong>Add → New tab</strong> first, then interact. Steps try hard to find their
        target on replay, and AI steps in automatically where allowed — tune per step with the edit
        button.
      </p>

      {showAdd ? (
        <AddStepSheet
          onAdd={wrapAddStep}
          onClose={() => setShowAdd(false)}
          sessionId={sessionId}
          pageId={activePageId}
          onPageIdChange={setActivePageId}
          variables={variables}
          draft={draft}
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
      {showRead ? (
        <ReadFileSheet
          onAdd={wrapAddStep}
          onClose={() => setShowRead(false)}
          variables={variables}
          draft={draft}
        />
      ) : null}
      {showWrite ? (
        <WriteFileSheet
          onAdd={wrapAddStep}
          onClose={() => setShowWrite(false)}
          variables={variables}
        />
      ) : null}
      {showAi ? (
        <AiSheet
          onAdd={wrapAddStep}
          onAddSteps={wrapAddSteps}
          onClose={() => setShowAi(false)}
          variables={variables}
          varValues={draft.varValues}
          setVarValues={draft.setVarValues}
          profileId={profileId}
          sessionId={sessionId ?? null}
          pageId={activePageId ?? null}
        />
      ) : null}
      {showLogic ? (
        <LogicSheet
          onAdd={wrapAddStep}
          onClose={() => setShowLogic(false)}
          sessionId={sessionId}
          pageId={activePageId}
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
        <Modal open onClose={() => setShowConfirmClear(false)} title="Clear recording?">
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
          onPageIdChange={setActivePageId}
          variables={variables}
          varValues={draft.varValues}
          setVarValues={draft.setVarValues}
          draft={draft}
          profileId={profileId}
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
}

/**
 * Edit router: editing reuses the exact same sheets as adding, prefilled from
 * the step. One UI to learn — submitting updates instead of adding.
 */
function EditStepSheet({
  step,
  sessionId,
  pageId,
  onPageIdChange,
  variables,
  varValues,
  setVarValues,
  draft,
  onSubmit,
  onClose,
  profileId,
}: {
  step: DraftStep;
  sessionId: string | null;
  pageId: string | null;
  onPageIdChange: (id: string | null) => void;
  variables: string[];
  varValues: Record<string, string>;
  setVarValues: (m: Record<string, string>) => void;
  draft: ReturnType<typeof useHumanRecorderDraft.getState>;
  onSubmit: (s: DraftStep) => void;
  onClose: () => void;
  profileId: string;
}) {
  const shared = { onAdd: onSubmit, onClose, variables, draft, initial: step };
  switch (step.kind) {
    case "extract":
      return <ExtractSheet {...shared} sessionId={sessionId} pageId={pageId} />;
    case "read":
      return <ReadFileSheet {...shared} />;
    case "write":
      return <WriteFileSheet {...shared} />;
    case "ai":
      return (
        <AiSheet
          {...shared}
          varValues={varValues}
          setVarValues={setVarValues}
          profileId={profileId}
          sessionId={sessionId}
          pageId={pageId}
        />
      );
    case "if":
      return <LogicSheet {...shared} sessionId={sessionId} pageId={pageId} />;
    default:
      return (
        <AddStepSheet
          {...shared}
          sessionId={sessionId}
          pageId={pageId}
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
    <Modal open onClose={onClose} title="Load previous recording">
      <div className="space-y-2 max-h-[55vh] overflow-y-auto pr-1">
        {loading && recordings.length === 0 ? (
          <p className="text-sm text-muted">Loading recordings…</p>
        ) : null}
        {recordings.length === 0 ? (
          <p className="text-sm text-muted">No saved recordings yet.</p>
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

function AddStepSheet({
  onAdd,
  onClose,
  sessionId,
  pageId,
  onPageIdChange,
  variables,
  draft,
  initial,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  sessionId: string | null;
  pageId: string | null;
  onPageIdChange: (id: string | null) => void;
  variables: string[];
  draft: ReturnType<typeof useHumanRecorderDraft.getState>;
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
}) {
  const isEdit = !!initial;
  // Reordered: most-used first: New tab
  const pickerKinds: HumanStepKind[] = [
    "tabOpen",
    "tabSwitch",
    "tabClose",
    "setVariable",
    "navigate",
    "click",
    "doubleClick",
    "fill",
    "type",
    "press",
    "select",
    "scroll",
    "hover",
    "wait",
    "clipboardCopy",
    "clipboardPaste",
    "upload",
    "screenshot",
    "restart",
    "loop",
    "loopEnd",
  ];
  const [kind, setKind] = useState<HumanStepKind>(initial?.kind ?? "tabOpen");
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
  // Repeat-block editing: count mode (times) or while mode (compact
  // condition over a variable / page URL / title / constant).
  const [loopMode, setLoopMode] = useState<"count" | "while">(
    initial?.kind === "loop" && initial?.condition ? "while" : "count",
  );
  const [loopTimes, setLoopTimes] = useState(initial?.meta?.["times"] ?? "3");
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
  const [busy, setBusy] = useState(false);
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
        const script = `(() => { const el = document.querySelector(${JSON.stringify(pick.selector)}); if (!el || el.tagName !== "SELECT") return "[]"; return JSON.stringify(Array.from(el.options).map((o) => ({ value: o.value, label: (o.text || o.value || "").trim() })) ); })()`;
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
  const needsPick = ["click", "doubleClick", "hover", "fill", "type", "select"].includes(kind);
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
        map.set(key, { value: nm, label: `${nm} — ${suffix}`, pageId: pid, url: live?.url ?? "" });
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
    // locator when the pick qualifies, plain CSS otherwise.
    const semLoc = pick ? (semanticLocator(pick) ?? null) : null;
    if (sel && ["click", "doubleClick", "hover", "fill", "type", "select"].includes(kind)) {
      const target: ElementTarget = {
        type: "locator",
        locator: semLoc ?? { type: "css", selector: sel },
      };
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
              setKind(e.target.value as HumanStepKind);
              setPick(null);
              setValue("");
              setSelectedVar("");
            }}
            className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            {pickerKinds.map((k) => (
              <option key={k} value={k}>
                {KIND_LABEL[k]}
              </option>
            ))}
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
              placeholder="https://example.com"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
            />
            {variables.length > 0 ? (
              <VariableSelect
                value=""
                onChange={(v) => {
                  if (v) setUrl((prev) => (prev ? `${prev}${`{{${v}}}`}` : `{{${v}}}`));
                }}
                variables={variables}
                placeholder="Insert a saved value into the URL…"
                allowCreate={false}
              />
            ) : null}
          </>
        ) : null}
        {kind === "tabOpen" ? (
          <>
            <Input
              placeholder="https://example.com  (new tab URL)"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
            />
            {variables.length > 0 ? (
              <VariableSelect
                value=""
                onChange={(v) => {
                  if (v) setUrl((prev) => (prev ? `${prev}${`{{${v}}}`}` : `{{${v}}}`));
                }}
                variables={variables}
                placeholder="Insert a saved value into the URL…"
                allowCreate={false}
              />
            ) : null}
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
              <span className="flex-1 border-t border-line" /> value{" "}
              <span className="flex-1 border-t border-line" />
            </div>
            <Input
              placeholder={
                selectedVar
                  ? `Value for “${selectedVar}” — can use another saved value`
                  : "Value — e.g. hello"
              }
              value={value}
              onChange={(e) => setValue(e.target.value)}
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
              placeholder={
                selectedVar ? `Using “${selectedVar}” — or override by typing` : "Type a value"
              }
              value={value}
              onChange={(e) => {
                setValue(e.target.value);
                if (e.target.value) setSelectedVar("");
              }}
            />
            {selectedVar ? (
              <p className="text-[11px] text-faint">
                Will use the saved value “{selectedVar}” at replay.
              </p>
            ) : null}
          </div>
        ) : null}
        {kind === "press" ? (
          <Input
            placeholder="Key — e.g. Enter, Tab, Ctrl+V"
            value={key}
            onChange={(e) => setKey(e.target.value)}
          />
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
        {kind === "loop" ? (
          <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
            <div className="flex gap-4 text-xs">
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
              </div>
            )}
            <p className="text-[11px] text-faint">
              Steps between this Repeat and its End repeat run in order, then repeat. Add both steps
              and drag the repeated steps between them.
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
              (kind === "setVariable" && !selectedVar) ||
              (needsPick && !pick && !(isEdit && initial?.selector))
            }
            onClick={async () => {
              setBusy(true);
              try {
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
                              void 0;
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
                    kind === "loop" && loopMode === "count"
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
                            : resolvedValue || null,
                  key: key || null,
                  variable: kind === "setVariable" ? selectedVar || null : null,
                  tag: pick?.tag || initial?.tag || null,
                  text: pick?.text || initial?.text || null,
                  name: pick?.name || initial?.name || null,
                  resilience: nonDefaultResilience
                    ? { onStuck, skipIfMissing, settleBeforeMs: settle ? 2000 : 0 }
                    : (initial?.resilience ?? null),
                  meta:
                    kind === "tabOpen"
                      ? { tag: tag.trim() || `tab${draft.nextTabIndex - 1}` }
                      : kind === "setVariable"
                        ? { variable: selectedVar || "" }
                        : kind === "wait"
                          ? { ms: waitMs ?? "1000", seconds: value || "1" }
                          : kind === "loop" && loopTimesClean
                            ? { times: loopTimesClean }
                            : pick?.href
                              ? { href: pick.href }
                              : kind === "tabSwitch" || kind === "tabClose"
                                ? {
                                    target: value,
                                    ...(tabOptions.find((o) => o.value === value)?.url
                                      ? {
                                          targetUrl: tabOptions.find((o) => o.value === value)!.url,
                                        }
                                      : {}),
                                  }
                                : {},
                });
                onAdd(step);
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
  const [mode, setMode] = useState<"element" | "page">(
    initial?.meta?.["scope"] === "page" ? "page" : "element",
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
        </div>
        <p className="text-xs text-muted">
          {mode === "element"
            ? "Click Pick, hover the element and click — no code. Page content saves the whole visible page."
            : "Saves the whole visible page text (up to 15k chars) as a variable for AI or later steps."}
        </p>
        {mode === "element" ? (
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
            Will capture the entire page text when this step runs.
          </p>
        )}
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
        <Input
          placeholder="Variable name — e.g. Email"
          value={variable}
          onChange={(e) => setVariable(e.target.value.replace(/[^A-Za-z0-9_]/g, ""))}
        />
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
              const sel = mode === "page" ? null : (pick?.selector ?? initial?.selector ?? null);
              onAdd(
                newStep("extract", {
                  selector: sel,
                  // Semantic-first, same as action steps.
                  locator: pick
                    ? (semanticLocator(pick) ?? initial?.locator ?? null)
                    : (initial?.locator ?? null),
                  variable: v,
                  attribute,
                  tag: pick?.tag ?? initial?.tag ?? null,
                  text: pick?.text ?? initial?.text ?? null,
                  name: pick?.name ?? initial?.name ?? null,
                  resilience: initial?.resilience ?? null,
                  label: `Extract ${v}`,
                  meta: { scope: mode },
                }),
              );
              if (mode === "element" && pick?.text) draft.setVarValue(v, pick.text);
              toast(
                "success",
                isEdit ? `Extract updated — saves “${v}”.` : `Extract saves “${v}”.`,
              );
              onClose();
            }}
            disabled={(mode === "element" && !pick && !initial?.selector) || !finalVar.trim()}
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
  const initialCondition = initial?.condition ?? null;
  const [source, setSource] = useState<HumanCondition["source"]>(
    initialCondition?.source ?? "element",
  );
  const [selector, setSelector] = useState(initialCondition?.selector ?? "");
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const [checkVar, setCheckVar] = useState(
    initialCondition?.source === "variable" ? (initialCondition?.selector ?? "") : "",
  ); // WHICH variable to check (source === "variable")
  const initialExpectedSplit = useMemo(
    () => splitVarToken(initialCondition?.expected ?? ""),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );
  const [expected, setExpected] = useState(initialExpectedSplit.value);
  const [expectedVar, setExpectedVar] = useState(initialExpectedSplit.selectedVar);
  const [timeoutSec, setTimeoutSec] = useState(
    initialCondition ? String((initialCondition.timeoutMs || 15000) / 1000) : "20",
  );
  const [operator, setOperator] = useState<HumanCondition["operator"]>(
    initialCondition?.operator ?? "contains",
  );
  const [thenDoSteps, setThenDoSteps] = useState<DraftStep[]>(() => {
    const raw = initialCondition?.thenDo;
    if (!raw) return [];
    try {
      const parsed = JSON.parse(raw) as DraftStep[];
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  });
  // mini action builder — includes tab actions
  const actionKinds: HumanStepKind[] = [
    "tabOpen",
    "tabSwitch",
    "tabClose",
    "click",
    "doubleClick",
    "fill",
    "type",
    "press",
    "select",
    "scroll",
    "hover",
    "navigate",
    "wait",
    "setVariable",
    "clipboardCopy",
    "clipboardPaste",
    "screenshot",
    "extract",
    "restart",
  ];
  const [actKind, setActKind] = useState<HumanStepKind>("tabOpen");
  const [actUrl, setActUrl] = useState("");
  const [actTag, setActTag] = useState("");
  const [actTabTarget, setActTabTarget] = useState("");
  const [actValue, setActValue] = useState("");
  const [actVar, setActVar] = useState("");
  const [actKey, setActKey] = useState("");
  const [actSec, setActSec] = useState("2");
  const [actPick, setActPick] = useState<PickResult | null>(null);
  const [actPicking, setActPicking] = useState(false);
  const actNeedsPick = [
    "click",
    "doubleClick",
    "hover",
    "fill",
    "type",
    "select",
    "extract",
  ].includes(actKind);
  const actNeedsValueVar = ["fill", "type", "select"].includes(actKind);
  const tabOptions = useMemo(() => {
    const seen = new Set<string>();
    const opts: Array<{ value: string; label: string }> = [];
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
  }, [draft.tabNames, draft.steps]);
  const handlePick = async () => {
    if (!sessionId || !pageId) {
      toast("error", "Start browser to pick");
      return;
    }
    setPicking(true);
    const r = await pickOnPage(sessionId, pageId);
    setPicking(false);
    if (r) {
      setPick(r);
      setSelector(r.selector);
      toast("success", `Picked ${r.tag}`);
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
  const addThenAction = () => {
    const actValueResolved = actNeedsValueVar && actVar ? `{{${actVar}}}` : actValue;
    const meta: Record<string, string> = {};
    if (actPick?.href) meta["href"] = actPick.href;
    if (actKind === "setVariable") meta["variable"] = actVar;
    if (actKind === "tabOpen") {
      if (actTag.trim()) meta["tag"] = actTag.trim();
    }
    if (actKind === "tabSwitch" || actKind === "tabClose") meta["target"] = actTabTarget;
    if (actKind === "extract") meta["scope"] = "element";
    const s: DraftStep = newStep(actKind, {
      selector: actNeedsPick ? (actPick?.selector ?? null) : null,
      locator: actPick ? (semanticLocator(actPick) ?? null) : null,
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
        actKind === "setVariable" ? actVar || null : actKind === "extract" ? actVar || null : null,
      tag: actPick?.tag ?? (actKind === "tabOpen" ? actTag || null : null),
      text: actPick?.text ?? null,
      name: actPick?.name ?? null,
      meta,
    });
    setThenDoSteps((prev) => [...prev, s]);
    setActPick(null);
    setActUrl("");
    setActTag("");
    setActTabTarget("");
    setActValue("");
    setActVar("");
    setActKey("");
    setActSec("2");
  };
  const apply = () => {
    let condition: HumanCondition;
    const finalExpected = expectedVar ? `{{${expectedVar}}}` : expected;
    const timeoutMs = Math.round((Number(timeoutSec) || 15) * 1000);
    // Semantic-first condition targeting, same as action steps.
    const pickedLocator = pick ? (semanticLocator(pick) ?? null) : null;
    const thenDoJson = thenDoSteps.length
      ? JSON.stringify(thenDoSteps.map((x, i) => ({ ...x, seq: i + 1 })))
      : undefined;
    if (source === "element" && operator === "exists") {
      condition = {
        source,
        selector: selector || null,
        locator: pickedLocator,
        attribute: "text",
        operator: "exists",
        expected: "",
        timeoutMs,
        elseAction: "continue",
        thenDo: thenDoJson,
      };
    } else if (source === "element") {
      condition = {
        source,
        selector: selector || null,
        locator: pickedLocator,
        attribute: "text",
        operator,
        expected: finalExpected,
        timeoutMs,
        elseAction: "continue",
        thenDo: thenDoJson,
      };
    } else if (source === "variable") {
      condition = {
        source,
        selector: checkVar || null,
        locator: null,
        attribute: null,
        operator,
        expected: finalExpected,
        timeoutMs,
        elseAction: "continue",
        thenDo: thenDoJson,
      };
    } else {
      condition = {
        source,
        selector: selector || null,
        locator: null,
        attribute: null,
        operator,
        expected: finalExpected,
        timeoutMs,
        elseAction: "continue",
        thenDo: thenDoJson,
      };
    }
    onAdd(
      newStep("if", {
        condition,
        resilience: initial?.resilience ?? null,
        label: `If ${source === "variable" ? checkVar : finalExpected || "element"} ${operator}${thenDoSteps.length ? ` → ${thenDoSteps.length} action(s)` : ""}`,
      }),
    );
    toast("success", isEdit ? "If step updated." : "If step added.");
    onClose();
  };
  const isElementOp = operator === "exists" || operator === "visible" || operator === "hidden";
  const needsExpected = !(source === "element" && isElementOp) && source !== "constant";
  const canAddThen = !(
    (actNeedsPick && !actPick) ||
    (actKind === "navigate" && !actUrl.trim()) ||
    (actKind === "tabOpen" && !actUrl.trim()) ||
    ((actKind === "tabSwitch" || actKind === "tabClose") && !actTabTarget.trim()) ||
    (actKind === "setVariable" && !actVar) ||
    (actKind === "extract" && !actVar) ||
    (actNeedsValueVar && !actVar && !actValue.trim())
  );
  const canApply = !(
    (source === "element" && operator !== "exists" && !selector.trim()) ||
    (needsExpected && !expected.trim() && !expectedVar) ||
    (source === "variable" && !checkVar)
  );
  return (
    <Modal open onClose={onClose} title={isEdit ? "Edit If step" : "If — smart condition"}>
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <p className="text-xs text-muted">
          If the check is true, the recorder runs your chosen actions. Pick elements — no typing.
        </p>
        <label className="block text-xs font-medium text-text">
          Check
          <select
            value={source}
            onChange={(e) => {
              setSource(e.target.value as HumanCondition["source"]);
              setCheckVar("");
            }}
            className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            <option value="element">Element on page</option>
            <option value="variable">Variable value</option>
            <option value="pageUrl">Page URL</option>
            <option value="pageTitle">Page title</option>
            <option value="clipboard">Clipboard</option>
            <option value="constant">Always true</option>
          </select>
        </label>
        {source === "variable" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Which variable to check</p>
            <VariableSelect
              value={checkVar}
              onChange={setCheckVar}
              variables={variables}
              placeholder="Choose variable to read"
            />
            {checkVar ? (
              <p className="text-[11px] text-faint">
                Reads the saved value “{checkVar}” at replay.
              </p>
            ) : null}
          </div>
        ) : null}
        {source === "element" ? (
          !pick ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void handlePick()}
              disabled={picking || !sessionId}
              className="w-full"
            >
              <MousePointer2 size={12} />{" "}
              {picking ? "On page — hover then click…" : "Pick element to watch"}
            </Button>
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
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setPick(null);
                    setSelector("");
                  }}
                >
                  Clear
                </Button>
              </div>
            </div>
          )
        ) : null}
        <div className="flex gap-2">
          <select
            value={operator}
            onChange={(e) => setOperator(e.target.value as HumanCondition["operator"])}
            className="rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            <option value="contains">contains</option>
            <option value="equals">equals</option>
            <option value="notContains">does not contain</option>
            <option value="notEquals">not equal</option>
            {source === "element" ? <option value="exists">exists</option> : null}
            {source === "element" ? <option value="visible">visible</option> : null}
            {source === "element" ? <option value="hidden">hidden</option> : null}
          </select>
          <div className="flex-1">
            {needsExpected ? (
              <div className="flex gap-2">
                {variables.length ? (
                  <select
                    value={expectedVar}
                    onChange={(e) => setExpectedVar(e.target.value)}
                    className="rounded-xl border border-line bg-surface px-3 py-2 text-sm"
                  >
                    <option value="">Use variable…</option>
                    {variables.map((v) => (
                      <option key={v} value={v}>{`{{${v}}}`}</option>
                    ))}
                  </select>
                ) : null}
                <Input
                  placeholder="Expected value"
                  value={expected}
                  onChange={(e) => {
                    setExpected(e.target.value);
                    if (e.target.value) setExpectedVar("");
                  }}
                />
              </div>
            ) : null}
          </div>
        </div>
        {expectedVar ? (
          <p className="text-[11px] text-faint">
            Compares against the live saved value “{expectedVar}”.
          </p>
        ) : null}
        <div className="flex items-center gap-2">
          <Input
            placeholder="Wait timeout"
            value={timeoutSec}
            onChange={(e) => setTimeoutSec(e.target.value.replace(/[^\d.]/g, ""))}
            className="w-28"
          />
          <span className="text-xs text-muted">seconds</span>
        </div>

        <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
          <p className="text-xs font-medium text-text">Then do — when true, run these actions</p>
          {thenDoSteps.length ? (
            <ul className="space-y-1">
              {thenDoSteps.map((s, i) => (
                <li
                  key={i}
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
                    onClick={() => setThenDoSteps((prev) => prev.filter((_, x) => x !== i))}
                    className="text-faint hover:text-danger"
                  >
                    ×
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="text-[11px] text-faint">None yet — add one below.</p>
          )}
          <div className="flex gap-2">
            <select
              value={actKind}
              onChange={(e) => {
                setActKind(e.target.value as HumanStepKind);
                setActPick(null);
              }}
              className="rounded-xl border border-line bg-surface px-2 py-1.5 text-sm"
            >
              {actionKinds.map((k) => (
                <option key={k} value={k}>
                  {KIND_LABEL[k]}
                </option>
              ))}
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
            <p className="truncate font-mono text-[11px] text-faint">
              {actPick.tag} — "{actPick.text.slice(0, 40)}"
            </p>
          ) : null}
          {actKind === "navigate" || actKind === "tabOpen" ? (
            <Input
              placeholder={
                actKind === "tabOpen" ? "https://example.com  (new tab URL)" : "https://example.com"
              }
              value={actUrl}
              onChange={(e) => setActUrl(e.target.value)}
            />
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
            <Input
              placeholder="Key — e.g. Enter"
              value={actKey}
              onChange={(e) => setActKey(e.target.value)}
            />
          ) : null}
          {actKind === "setVariable" || actKind === "extract" ? (
            <VariableSelect
              value={actVar}
              onChange={setActVar}
              variables={variables}
              placeholder={actKind === "extract" ? "Variable to save into" : "Variable to set"}
            />
          ) : null}
          {actKind === "extract" ? (
            <p className="text-[11px] text-faint">
              Saves the picked element's text as “{actVar || "…"}” when the If is true.
            </p>
          ) : null}
          {actNeedsValueVar || actKind === "setVariable" ? (
            <Input
              placeholder={
                actKind === "setVariable"
                  ? "Value (may use a saved value)"
                  : "Value (or pick variable)"
              }
              value={actValue}
              onChange={(e) => {
                setActValue(e.target.value);
                if (e.target.value) setActVar("");
              }}
            />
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
        </div>

        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" onClick={apply} disabled={!canApply}>
            {isEdit ? "Save changes" : "Add If"}
            {thenDoSteps.length
              ? ` (${thenDoSteps.length} action${thenDoSteps.length > 1 ? "s" : ""})`
              : ""}
          </Button>
        </div>
      </div>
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
    if (picked) {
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
          const headers = firstLine
            .split(",")
            .map((h) => h.trim().replace(/^"|"$/g, ""))
            .filter(Boolean);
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
    }
    setPicking(false);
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
      const headers = firstLine
        .split(",")
        .map((h) => h.trim().replace(/^"|"$/g, ""))
        .filter(Boolean);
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
          <input
            ref={fileInputRef}
            type="file"
            accept=".txt,.csv,.json,.xlsx,.xls"
            onChange={onFileInput}
            className="flex-1 rounded-xl border border-line bg-surface px-2 py-1.5 text-xs"
          />
        </div>
        <Input
          placeholder="File path (from picker) — you can also paste a path"
          value={filePath}
          onChange={(e) => setFilePath(e.target.value)}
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
            <p className="text-xs font-medium text-text">Columns → variables</p>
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
                <span className="text-faint">→</span>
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
                Mode <strong>{mode}</strong> — whole reads all rows, other modes pick row. Variables
                are set as {"{{colVar}}"}.
              </p>
            ) : null}
          </div>
        ) : null}
        {format === "json" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">JSON keys → variables</p>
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
                <span className="text-faint">→</span>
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
        {preview ? (
          <div className="rounded-xl border border-line bg-surface2 p-3">
            <p className="mb-1 text-xs font-medium text-text">Preview (first 2k)</p>
            <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words text-[11px] text-muted">
              {preview}
            </pre>
          </div>
        ) : null}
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
              // For csv/json the variable is derived from map values; we store first mapped var as primary if single
              const primaryVar =
                format === "txt"
                  ? variable
                  : format === "csv"
                    ? (Object.values(csvMap).find(Boolean) ?? "")
                    : format === "json"
                      ? (Object.values(jsonMap).find(Boolean) ?? "")
                      : "";
              onAdd(
                newStep("read", {
                  variable: primaryVar || variable || "content",
                  resilience: initial?.resilience ?? null,
                  label: `Read ${fileName || "file"} → ${primaryVar || variable || "var"}`,
                  meta,
                }),
              );
              // seed test values for AI preview from the loaded preview text
              if (format === "txt" && variable && preview)
                draft.setVarValue(variable, preview.slice(0, 1000));
              else if (format === "csv" || format === "xlsx") {
                const vals: Record<string, string> = {};
                for (const h of csvHeaders) {
                  const mapVar = csvMap[h];
                  if (mapVar) vals[mapVar] = preview.slice(0, 200);
                }
                if (Object.keys(vals).length) draft.setVarValues(vals);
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
  const [csvMap, setCsvMap] = useState<Record<string, string>>(() =>
    initialMap("columnMap", { column1: "" }),
  );
  const [jsonTemplate, setJsonTemplate] = useState(
    initialMeta["template"] ?? '{\n  "name": "{{Name}}",\n  "email": "{{Email}}"\n}',
  );
  const [jsonMap, setJsonMap] = useState<Record<string, string>>(() =>
    initialMap("jsonMap", { key1: "" }),
  );
  const [preview, setPreview] = useState(initialMeta["preview"] ?? "");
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
      Object.values(jsonMap).forEach((v) => {
        if (v) out = out.split(`{{${v}}}`).join(`__${v}__`);
      });
      return out;
    }
    if (format === "txt") {
      return sourceVar
        ? `{{${sourceVar}}} → will be written as text to ${fileName || "file"}.${format}`
        : "Pick a variable to write";
    }
    if (format === "csv" || format === "xlsx") {
      const cols = Object.keys(csvMap);
      const vars = Object.values(csvMap);
      return `CSV columns: ${cols.join(", ")} → variables: ${vars.map((v) => (v ? `{{${v}}}` : "_")).join(", ")}`;
    }
    return "";
  }, [format, jsonTemplate, variables, jsonMap, csvMap, fileName, sourceVar]);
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
          Choose where to save the file (same as Save As), then map variables to columns/keys.
          Preview shows the expanded content.
        </p>
        <div className="flex gap-2">
          <Input
            placeholder="Save to — e.g. C:\Users\you\Documents\report.xlsx"
            value={savePath}
            onChange={(e) => setSavePath(e.target.value)}
            className="flex-1"
          />
          <Button variant="secondary" size="sm" onClick={() => void handleDirPick()}>
            Choose location…
          </Button>
        </div>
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
            <p className="text-xs font-medium text-text">Columns → variables</p>
            {Object.entries(csvMap).map(([col, v]) => (
              <div key={col} className="flex gap-2">
                <Input
                  placeholder="Column name"
                  value={col}
                  onChange={(e) => {
                    const nv = e.target.value;
                    setCsvMap((m) => {
                      const n = { ...m };
                      delete n[col];
                      n[nv] = v;
                      return n;
                    });
                  }}
                  className="w-32"
                />
                <div className="flex-1">
                  <VariableSelect
                    value={v}
                    onChange={(val) => setCsvMap((m) => ({ ...m, [col]: val }))}
                    variables={variables}
                    placeholder={`Variable for ${col}`}
                  />
                </div>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() =>
                    setCsvMap((m) => {
                      const n = { ...m };
                      delete n[col];
                      return n;
                    })
                  }
                >
                  ×
                </Button>
              </div>
            ))}
            <Button
              variant="secondary"
              size="sm"
              onClick={() =>
                setCsvMap((m) => ({ ...m, [`column${Object.keys(m).length + 1}`]: "" }))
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
              <p className="flex-1 text-xs font-medium text-text">Keys → variables (quick mask)</p>
              <p className="text-[11px] text-faint">or use custom template below</p>
            </div>
            {Object.entries(jsonMap).map(([k, v]) => (
              <div key={k} className="flex gap-2">
                <Input
                  placeholder="Key name"
                  value={k}
                  onChange={(e) => {
                    const nk = e.target.value;
                    setJsonMap((m) => {
                      const n = { ...m };
                      delete n[k];
                      n[nk] = v;
                      return n;
                    });
                  }}
                  className="w-36"
                />
                <div className="flex-1">
                  <VariableSelect
                    value={v}
                    onChange={(val) => setJsonMap((m) => ({ ...m, [k]: val }))}
                    variables={variables}
                    placeholder={`Variable for ${k}`}
                  />
                </div>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() =>
                    setJsonMap((m) => {
                      const n = { ...m };
                      delete n[k];
                      return n;
                    })
                  }
                >
                  ×
                </Button>
              </div>
            ))}
            <Button
              variant="secondary"
              size="sm"
              onClick={() => setJsonMap((m) => ({ ...m, [`key${Object.keys(m).length + 1}`]: "" }))}
            >
              + Key
            </Button>
            <p className="text-xs font-medium text-text">
              Custom JSON template (with {"{{var}}"} — preview on the right)
            </p>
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
              if (format === "txt") meta["variable"] = sourceVar;
              if (format === "csv" || format === "xlsx") meta["columnMap"] = JSON.stringify(csvMap);
              if (format === "json") {
                meta["jsonMap"] = JSON.stringify(jsonMap);
                meta["template"] = jsonTemplate;
                setPreview(previewText);
              }
              const value = format === "txt" && sourceVar ? `{{${sourceVar}}}` : "";
              onAdd(
                newStep("write", {
                  value: value || null,
                  variable:
                    sourceVar ||
                    Object.values(csvMap).find(Boolean) ||
                    Object.values(jsonMap).find(Boolean) ||
                    null,
                  resilience: initial?.resilience ?? null,
                  label: `Write ${fileName || "file"}.${format}`,
                  meta,
                }),
              );
              toast(
                "success",
                isEdit
                  ? `Write step updated → ${fullPath}`
                  : `Write step → ${fullPath} (${writeMode})`,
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

function AiSheet({
  onAdd,
  onAddSteps,
  onClose,
  variables,
  varValues,
  setVarValues,
  initial,
  profileId,
  sessionId,
  pageId,
}: {
  onAdd: (s: DraftStep) => void;
  /** Bulk insert for materialized AI steps (one update, unique seqs). */
  onAddSteps?: (list: DraftStep[]) => void;
  onClose: () => void;
  variables: string[];
  varValues: Record<string, string>;
  setVarValues: (m: Record<string, string>) => void;
  /** Edit mode: prefill from this step; submitting updates instead of adding. */
  initial?: DraftStep | null;
  /** Profile in context (local-data questions answer about it). */
  profileId: string;
  /** Live recorder page: unlocks page tools in preview (same as replay). */
  sessionId: string | null;
  pageId: string | null;
}) {
  const isEdit = !!initial;
  const [prompt, setPrompt] = useState(initial?.value ?? "");
  const [outputVars, setOutputVars] = useState<string[]>(() =>
    (initial?.variable ?? "")
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean),
  );
  const [newVar, setNewVar] = useState("");
  const [provider, setProvider] = useState<string>(initial?.meta?.["provider"] ?? "");
  const [model, setModel] = useState<string>(initial?.meta?.["model"] ?? "");
  const [allowDeletes, setAllowDeletes] = useState(
    (initial?.meta?.["allowDestructive"] ?? "").toLowerCase() === "true",
  );
  const [providers, setProviders] = useState<AdapterStatus[]>([]);
  const [loadingProviders, setLoadingProviders] = useState(false);
  const [inputValues, setInputValues] = useState<Record<string, string>>(varValues);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<null | {
    output: string;
    vars: Record<string, string>;
    connectorCalls?: string[];
    pageAttached: boolean;
    pageAttachNote?: string | null;
    materializedSteps?: MaterializedStep[];
  }>(null);
  const [error, setError] = useState<string | null>(null);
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
  const addOutputVarAndInsert = useCallback(
    (v: string) => {
      const clean = v.trim().replace(/[^A-Za-z0-9_]/g, "");
      if (!clean) return;
      if (!outputVars.includes(clean)) setOutputVars((prev) => [...prev, clean]);
      const token = `{{${clean}}}`;
      if (!prompt.includes(token)) insertIntoPrompt(token);
    },
    [outputVars, prompt, insertIntoPrompt],
  );
  // token suggestions parsed from prompt
  const promptTokens = useMemo(() => {
    const tokens = new Set<string>();
    const re = /\{\{\s*([A-Za-z0-9_]+)\s*\}\}/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(prompt)) !== null) tokens.add(m[1]);
    return Array.from(tokens);
  }, [prompt]);
  const suggestedOutputs = useMemo(
    () => promptTokens.filter((t) => !variables.includes(t)),
    [promptTokens, variables],
  );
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
  const addOutputVar = () => {
    const v = newVar.trim().replace(/[^A-Za-z0-9_]/g, "");
    if (!v || outputVars.includes(v)) return;
    setOutputVars((prev) => [...prev, v]);
    const token = `{{${v}}}`;
    if (!prompt.includes(token)) insertIntoPrompt(token);
    setNewVar("");
  };
  const primaryOutput = outputVars.join(", ");
  const runPreview = async () => {
    const effectivePrompt = prompt.trim();
    const effectiveOutputs = primaryOutput || "output";
    // auto-ensure prompt references the outputs so preview is meaningful
    if (!effectivePrompt) {
      toast("error", "Write a prompt first");
      return;
    }
    setRunning(true);
    setResult(null);
    setError(null);
    try {
      // For preview, synthesize input values from recorder live values if user hasn't typed them
      const mergedInputs: Record<string, string> = { ...inputValues };
      for (const v of variables)
        if (!mergedInputs[v] && varValues[v]) mergedInputs[v] = varValues[v];
      const res = await aiRun({
        prompt: effectivePrompt,
        variables: mergedInputs,
        provider,
        model,
        outputVars: effectiveOutputs,
        allowDestructive: allowDeletes,
        profileId,
        sessionId,
        pageId,
      });
      setResult(res);
      if (Object.keys(res.vars).length) setVarValues(res.vars);
    } catch (e) {
      setError(String((e as Error)?.message ?? e).slice(0, 300));
    } finally {
      setRunning(false);
    }
  };
  return (
    <Modal
      open
      onClose={onClose}
      title={
        isEdit
          ? `Edit AI step — decides ${initial?.variable ?? "answer"}`
          : "AI decides — let AI fill in values"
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
                <option value="">
                  {variables.length ? "Choose a saved value…" : "No saved values yet"}
                </option>
                {variables.map((v) => (
                  <option key={v} value={v}>
                    {v} — {varValues[v]?.slice(0, 18) || inputValues[v]?.slice(0, 18) || "—"}
                  </option>
                ))}
              </select>
            </label>
            <label className="block text-xs font-medium text-text">
              Name an answer it should produce
              <div className="mt-1 flex gap-1">
                <select
                  value=""
                  onChange={(e) => {
                    const v = e.target.value;
                    if (v) addOutputVarAndInsert(v);
                    e.target.value = "";
                  }}
                  className="flex-1 rounded-xl border border-line bg-surface px-2 py-1.5 text-sm"
                >
                  <option value="">
                    {variables.length ? "Reuse a name…" : "No saved values yet"}
                  </option>
                  {variables.map((v) => (
                    <option key={v} value={v}>
                      {v}
                    </option>
                  ))}
                </select>
              </div>
            </label>
          </div>
          {suggestedInputs.length ? (
            <p className="text-[11px] text-faint">
              Uses saved values: {suggestedInputs.join(", ")}
            </p>
          ) : null}
          {suggestedOutputs.length ? (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-[11px] text-faint">Answers mentioned:</span>
              {suggestedOutputs.map((t) => (
                <button
                  key={t}
                  type="button"
                  onClick={() => addOutputVarAndInsert(t)}
                  className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${outputVars.includes(t) ? "bg-brand-500/20 text-brand-600 dark:text-brand-300" : "bg-surface2 text-muted hover:bg-surface"}`}
                >
                  {t} {outputVars.includes(t) ? "✓" : "+"}
                </button>
              ))}
            </div>
          ) : null}
          <p className="text-[11px] text-faint">
            Tip: each answer becomes a saved value you can use in later steps.
          </p>
        </div>

        <div className="space-y-1.5">
          <p className="text-xs font-medium text-text">
            Saved values — live from recorder (editable for preview)
          </p>
          {variables.length ? (
            <div className="space-y-1">
              {variables.map((v) => (
                <div key={v} className="flex items-center gap-2">
                  <code className="w-28 shrink-0 truncate rounded bg-surface2 px-2 py-1 text-[11px] text-text">
                    {v}
                  </code>
                  <Input
                    value={inputValues[v] ?? varValues[v] ?? ""}
                    onChange={(e) => setInputValues((prev) => ({ ...prev, [v]: e.target.value }))}
                    placeholder={varValues[v]?.slice(0, 40) || "value at replay"}
                    className="flex-1"
                  />
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => insertIntoPrompt(`{{${v}}}`)}
                    title="Mention in the instruction"
                  >
                    Insert
                  </Button>
                </div>
              ))}
            </div>
          ) : (
            <p className="text-[11px] text-faint">
              No saved values yet — extract one first, or write an instruction that produces an
              answer.
            </p>
          )}
        </div>

        <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
          <p className="text-xs font-medium text-text">Answers — what the AI will produce</p>
          {outputVars.length ? (
            <span className="inline-flex items-center gap-1.5 rounded-full bg-brand-500/10 px-2.5 py-1 text-xs font-medium text-brand-600 dark:text-brand-300">
              {outputVars.join(", ")}
              <button
                type="button"
                onClick={() => setOutputVars([])}
                className="ml-0.5 rounded-full p-0.5 hover:bg-surface"
                aria-label="Clear answers"
              >
                ×
              </button>
            </span>
          ) : (
            <span className="text-xs text-faint">
              None — will save a single answer called “output”
            </span>
          )}
          {outputVars.length > 1 ? (
            <div className="flex flex-wrap gap-1">
              <span className="text-[11px] text-faint">Answers:</span>
              {outputVars.map((v) => (
                <span
                  key={v}
                  className="inline-flex items-center gap-0.5 rounded-full bg-surface px-2 py-0.5 text-[11px] text-muted"
                >
                  <code className="text-text">{v}</code>
                  <button
                    type="button"
                    onClick={() => setOutputVars((prev) => prev.filter((x) => x !== v))}
                    className="rounded-full p-0.5 hover:bg-surface2"
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
          ) : null}
          <div className="flex gap-2">
            <Input
              placeholder="New answer name — e.g. summary"
              value={newVar}
              onChange={(e) => setNewVar(e.target.value.replace(/[^A-Za-z0-9_]/g, ""))}
              className="flex-1"
            />
            <Button size="sm" variant="secondary" onClick={addOutputVar} disabled={!newVar.trim()}>
              Add + mention
            </Button>
          </div>
          <p className="text-[11px] text-faint">
            Adding an answer also mentions it in the instruction so the AI knows what to return.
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
            No AI provider connected — connect one under Workflows → AI providers. Replays pause on
            AI steps until then.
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

        <Button
          variant="secondary"
          size="sm"
          onClick={() => void runPreview()}
          disabled={running || !prompt.trim()}
          className="w-full"
        >
          {running ? <Loader2 size={12} className="animate-spin" /> : <Sparkles size={12} />}{" "}
          {running ? "Running…" : "Run & preview result"}
        </Button>
        {error ? (
          <p className="rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </p>
        ) : null}
        {result ? (
          <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
            <p className="text-xs font-medium text-text">Result — answers with their values</p>
            <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words rounded-lg bg-surface px-3 py-2 font-mono text-[11px] text-muted">
              {result.output}
            </pre>
            {!result.pageAttached ? (
              <p className="text-[11px] text-faint">
                Preview ran page-blind — page actions like opening sites resolve during replay.{" "}
                {result.pageAttachNote ?? "Open the recorder browser and preview again."}
              </p>
            ) : null}
            {result.connectorCalls?.length ? (
              <div className="space-y-1">
                <p className="text-[11px] font-medium text-muted">Used your connected services:</p>
                <ul className="space-y-0.5">
                  {result.connectorCalls.map((call, i) => (
                    <li key={i} className="font-mono text-[11px] text-muted">
                      {call}
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
            {Object.keys(result.vars).length ? (
              <div className="flex flex-wrap gap-1.5">
                {Object.entries(result.vars).map(([k, v]) => (
                  <button
                    key={k}
                    type="button"
                    onClick={() => toast("info", `${k} = ${v}`)}
                    className="rounded-full bg-brand-500/10 px-2 py-1 text-[11px] font-medium text-brand-600 dark:text-brand-300"
                    title={v}
                  >
                    {k} = {v.slice(0, 24)}
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        ) : null}

        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          {result?.materializedSteps?.length && !isEdit ? (
            <Button
              variant="secondary"
              onClick={() => {
                const steps = (result.materializedSteps ?? []).map((ms) =>
                  newStep(ms.kind as HumanStepKind, {
                    url: ms.url ?? null,
                    selector: ms.selector ?? null,
                    locator: (ms.locator as Locator) ?? null,
                    value: ms.value ?? null,
                    key: ms.key ?? null,
                    meta: { ...(ms.meta ?? {}), origin: "ai" },
                    variable: ms.variable ?? null,
                    attribute: ms.attribute ?? null,
                  }),
                );
                if (onAddSteps) onAddSteps(steps);
                else for (const s of steps) onAdd(s);
                toast(
                  "success",
                  `Added ${steps.length} steps from the AI run — replay runs them directly, no model needed`,
                );
                onClose();
              }}
              title="Insert the AI's demonstrated actions as plain replay steps (deterministic — no model, no tokens on replay). Shown only when every action converted losslessly; judgment calls (conditions, services) still need the AI step."
            >
              {`Add ${result.materializedSteps.length} step${result.materializedSteps.length === 1 ? "" : "s"} instead`}
            </Button>
          ) : null}
          <Button
            variant="primary"
            disabled={!prompt.trim()}
            onClick={() => {
              const finalOutputs = outputVars.length ? outputVars : ["output"];
              const finalOutputStr = finalOutputs.join(", ");
              let finalPrompt = prompt;
              // ensure prompt references outputs — insert any missing {{output}} token
              for (const ov of finalOutputs) {
                const tok = `{{${ov}}}`;
                if (!finalPrompt.includes(tok))
                  finalPrompt = finalPrompt ? `${finalPrompt} ${tok}` : tok;
              }
              const meta: Record<string, string> = {};
              if (provider) meta["provider"] = provider;
              if (model) meta["model"] = model;
              if (allowDeletes) meta["allowDestructive"] = "true";
              if (result?.output) meta["preview"] = result.output.slice(0, 200);
              onAdd(
                newStep("ai", {
                  value: finalPrompt,
                  variable: finalOutputStr,
                  resilience: initial?.resilience ?? null,
                  label: `AI decides ${finalOutputStr}`,
                  meta,
                }),
              );
              toast(
                "success",
                isEdit
                  ? `AI step updated — it will decide ${finalOutputStr}`
                  : `AI step added — it will decide ${finalOutputStr}`,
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
      const script = `(() => { const el=document.querySelector(${JSON.stringify(selector)}); if(!el) return JSON.stringify({ok:false}); let v=""; const a=${JSON.stringify(attribute)}; if(a==="text") v=(el.innerText||el.textContent||"").trim(); else if(a==="value") v=el.value||""; else if(a==="href") v=el.href||el.getAttribute("href")||""; else v=el.getAttribute(a)||""; return JSON.stringify({ok:true,value:v}); })()`;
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
