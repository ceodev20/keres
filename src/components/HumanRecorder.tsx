import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Clock, Copy, Download, Eye, FolderOpen, Loader2, MousePointer2, Pause, Play, Plus, Save, Sparkles, Square, Trash2, type LucideIcon } from "lucide-react";

import { Button, Card, Input, Modal, toast } from "./ui";
import { runAutomation } from "../services/automation";
import { activatePage, closePage, createPage, listPages } from "../services/session";
import { aiClean, aiRun, filePreview, getCaptureScript, getDrainScript, saveExtractFile } from "../services/humanRecording";
import { providerStatus as fetchProviderStatus } from "../services/agent";
import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";
import type { AdapterStatus, AutomationOperation, ElementTarget, HumanCondition, HumanRecording, HumanStep, HumanStepKind } from "../types";

type DraftStep = Omit<HumanStep, "seq"> & { seq: number };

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
};

const KIND_LABEL: Record<HumanStepKind, string> = {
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
};

// Resolves {{var}} and combined {{a, b}} tokens against the live recorded variable
// values, so Add-tool steps mirrored into the browser show the real resolved text.
function resolveVars(raw: string, varValues: Record<string, string>): string {
  return raw.replace(/\{\{\s*([A-Za-z0-9_,\s]+?)\s*\}\}/g, (_m, inner: string) => {
    const names = inner.split(",").map((s) => s.trim()).filter(Boolean);
    return names.map((n) => varValues[n] ?? "").join(" ");
  });
}

function newStep(kind: HumanStepKind, overrides: Partial<DraftStep> = {}): DraftStep {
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

function toDisplayValue(step: DraftStep): string {
  if ((step.kind === "extract" || step.kind === "read") && step.variable) {
    const scope = step.meta["scope"] || step.meta["source"] || "";
    if (step.kind === "read" && step.meta["source"] === "file") {
      return `File ${step.meta["fileName"] ?? step.meta["filePath"] ?? "file"} → {{${step.variable}}} [${step.meta["mode"] ?? "whole"}]`;
    }
    return `→ {{${step.variable}}} from ${step.selector ?? (scope === "whole" ? "whole page" : "page")}`;
  }
  if (step.kind === "ai" && step.variable) return `AI → {{${step.variable}}}: ${(step.value ?? "").slice(0, 60)}`;
  if (step.kind === "write") return `${step.meta["path"] ?? step.value ?? "file"} (${step.meta["format"] ?? "txt"}) [${step.meta["writeMode"] ?? "write"}]`;
  if (step.kind === "read" && !step.selector) return `Read whole page → {{${step.variable ?? ""}}}`;
  if (step.kind === "fill" || step.kind === "type") return `${step.selector ?? "field"} = ${step.value ?? ""}`;
  if (step.kind === "click") return step.selector ?? "element";
  if (step.kind === "navigate") return step.url ?? "";
  if (step.kind === "wait") return `${step.value ?? step.meta["ms"] ?? "1500"}ms`;
  if (step.kind === "if" && step.condition) return `If ${step.condition.expected} (${step.condition.operator})`;
  if (step.kind === "press") return step.key ?? step.value ?? "";
  if (step.kind === "tabOpen") return `${step.url ?? ""} [${step.meta["tag"] ?? step.value ?? ""}]`;
  if (step.kind === "tabSwitch" || step.kind === "tabClose") return step.value ?? step.meta["target"] ?? "";
  if (step.kind === "setVariable" && step.variable) return `Set {{${step.variable}}} = ${step.value ?? ""}`;
  return step.value ?? step.selector ?? step.url ?? "";
}

const PICKER_ENTER = `(() => { if (window.__keresPickActive) return "already picking"; window.__keresPickActive = true; window.__keresPickResult = null; const style = document.createElement('style'); style.id = '__keres_pick_style'; style.textContent = '*{cursor:crosshair !important} [data-keres-pick-hover]{outline:2px solid #7c3aed !important; outline-offset:2px; background:rgba(124,58,237,0.12) !important}'; document.head.appendChild(style); let last = null; function cssPath(el) { if (!el || el === document.documentElement) return "html"; const parts = []; let cur = el; let depth = 0; while (cur && cur !== document.documentElement && depth < 6) { let sel = cur.tagName.toLowerCase(); if (cur.id) { sel += "#" + CSS.escape(cur.id); parts.unshift(sel); break; } if (cur.classList && cur.classList.length > 0) { const cls = Array.from(cur.classList).slice(0,2).map(c => "."+CSS.escape(c)).join(""); sel += cls; } const parent = cur.parentElement; if (parent) { const siblings = Array.from(parent.children).filter(c => c.tagName === cur.tagName); if (siblings.length > 1) { const idx = siblings.indexOf(cur) + 1; sel += ":nth-of-type(" + idx + ")"; } } parts.unshift(sel); cur = cur.parentElement; depth++; } return parts.join(" > "); } function onMove(e) { const el = document.elementFromPoint(e.clientX, e.clientY); if (!el) return; if (last && last !== el) last.removeAttribute('data-keres-pick-hover'); last = el; el.setAttribute('data-keres-pick-hover','1'); } function cleanup() { document.removeEventListener('mousemove', onMove, true); document.removeEventListener('click', onClick, true); document.removeEventListener('keydown', onKey, true); if (last) last.removeAttribute('data-keres-pick-hover'); const s = document.getElementById('__keres_pick_style'); if (s) s.remove(); window.__keresPickActive = false; } function onClick(e) { e.preventDefault(); e.stopPropagation(); e.stopImmediatePropagation(); const el = document.elementFromPoint(e.clientX, e.clientY) || e.target; const selector = cssPath(el); const text = (el.innerText || el.textContent || "").trim().slice(0,300); const tag = el.tagName.toLowerCase(); const href = el.tagName === "A" ? (el.href || el.getAttribute("href") || null) : null; const anchor = el.closest ? el.closest('a[href]') : null; const finalHref = href || (anchor ? (anchor.href || anchor.getAttribute("href") || null) : null); window.__keresPickResult = { selector, tag, text, role: el.getAttribute("role"), name: el.getAttribute("aria-label") || el.getAttribute("name"), href: finalHref, pageUrl: location.href, pickedAt: Date.now() }; cleanup(); } function onKey(e) { if (e.key === "Escape") { window.__keresPickResult = { cancelled: true }; cleanup(); } } document.addEventListener('mousemove', onMove, true); document.addEventListener('click', onClick, true); document.addEventListener('keydown', onKey, true); return "picking"; })();`;
const PICKER_POLL = `JSON.stringify(window.__keresPickResult || null)`;
const PICKER_CANCEL = `(() => { window.__keresPickResult = { cancelled: true }; window.__keresPickActive = false; const s = document.getElementById('__keres_pick_style'); if (s) s.remove(); const h = document.querySelector('[data-keres-pick-hover]'); if (h) h.removeAttribute('data-keres-pick-hover'); return "cancelled"; })()`;

type PickResult = { selector: string; tag: string; text: string; role?: string | null; name?: string | null; href?: string | null; pageUrl?: string; cancelled?: boolean };

async function pickOnPage(sessionId: string, pageId: string): Promise<PickResult | null> {
  try {
    await runAutomation(sessionId, { type: "evaluate", pageId, script: PICKER_ENTER });
  } catch { return null; }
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
      } catch { /* ignore */ }
      if (parsed && (parsed.selector || parsed.cancelled)) {
        if (parsed.cancelled) return null;
        return parsed;
      }
    } catch { /* poll failed */ }
  }
  try { await runAutomation(sessionId, { type: "evaluate", pageId, script: PICKER_CANCEL }); } catch { /* ignore */ }
  return null;
}

function VariableSelect({ value, onChange, variables, placeholder, allowCreate = true }: { value: string; onChange: (v: string) => void; variables: string[]; placeholder?: string; allowCreate?: boolean }) {
  const [isNew, setIsNew] = useState(false);
  const [newName, setNewName] = useState("");
  if (isNew) {
    return (
      <div className="flex gap-2">
        <Input placeholder={placeholder ?? "New variable name"} value={newName} onChange={(e) => setNewName(e.target.value.replace(/[^A-Za-z0-9_]/g, ""))} className="flex-1" />
        <Button size="sm" variant="primary" onClick={() => { if (newName.trim()) { onChange(newName.trim()); setIsNew(false); setNewName(""); } }}>Use</Button>
        <Button size="sm" variant="ghost" onClick={() => setIsNew(false)}>Cancel</Button>
      </div>
    );
  }
  return (
    <div className="flex gap-2">
      <select value={value} onChange={(e) => { if (e.target.value === "__new__") setIsNew(true); else onChange(e.target.value); }} className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm">
        <option value="">{placeholder ?? "Choose variable…"}</option>
        {variables.map((v) => <option key={v} value={v}>{`{{${v}}}`}</option>)}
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
  const [activePageIdState, setActivePageIdState] = useState<string | null>(draft.activePageId ?? pageId);
  const setActivePageId = useCallback((id: string | null) => {
    setActivePageIdState(id);
    draft.setActivePageId(id);
  }, [draft]);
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
  const [showLoad, setShowLoad] = useState(false);
  const [navConflict, setNavConflict] = useState<{ click: DraftStep; navigate: DraftStep } | null>(null);
  // draft is stable store object — intentional one-shot per profile
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => { if (profileId) draft.setProfile(profileId); }, [profileId]);

  // tabNames derived from draft + steps history (kept for future UI — currently rendered inline)

  const saveStore = useHumanRecordingStore((s) => s.save);
  const canSave = name.trim().length > 0 && steps.length > 0;
  const wrapAddStep = useCallback((step: DraftStep) => {
    // capture live variable values so AI preview has real inputs
    if (step.kind === "extract" && step.variable && step.text) draft.setVarValue(step.variable!, step.text);
    if (step.kind === "setVariable" && step.variable && step.value) draft.setVarValue(step.variable!, step.value);
    addStepRaw(step);
  }, [addStepRaw, draft]);

  const injectCapture = useCallback(async () => {
    // Inject the capture script into every page so the recorder follows whichever
    // tab the user is actually on — including tabs switched to manually.
    if (!sessionId) return;
    try {
      const script = await getCaptureScript();
      const pages = await listPages(sessionId);
      await Promise.all(pages.map(async (p) => {
        try { await runAutomation(sessionId, { type: "evaluate", pageId: p.pageId, script }); } catch { /* ignore */ }
      }));
    } catch { /* ignore */ }
  }, [sessionId]);

  const drainEvents = useCallback(async () => {
    if (!sessionId || isPaused) return;
    try {
      const drainScript = await getDrainScript();
      const capScript = await getCaptureScript();
      let pages: Array<{ pageId: string; url: string; title: string }> = [];
      try { pages = (await listPages(sessionId)) as unknown as typeof pages; } catch { return; }
      // Ensure capture is installed on every page (idempotent — re-installs after reloads).
      await Promise.all(pages.map(async (p) => {
        try { await runAutomation(sessionId, { type: "evaluate", pageId: p.pageId, script: capScript }); } catch { /* ignore */ }
      }));
      // Drain every page, tagging events with the page they came from.
      const collected: Array<{ pageId: string; url: string; title: string; ev: Record<string, unknown> }> = [];
      await Promise.all(pages.map(async (p) => {
        try {
          const res = await runAutomation(sessionId, { type: "evaluate", pageId: p.pageId, script: drainScript });
          const raw = (res.data as string) ?? "[]";
          const text = typeof raw === "string" ? raw : JSON.stringify(raw);
          let events: Array<Record<string, unknown>> = [];
          try { const parsed = JSON.parse(text); events = Array.isArray(parsed) ? parsed : []; } catch { return; }
          for (const ev of events) collected.push({ pageId: p.pageId, url: p.url, title: p.title, ev });
        } catch { /* skip page */ }
      }));
      if (!collected.length) return;
      collected.sort((a, b) => Number(a.ev["ts"] ?? 0) - Number(b.ev["ts"] ?? 0));
      const built: DraftStep[] = [];
      // A click that also navigated is deferred to a manual resolution modal, so the
      // user picks click / navigate / both — navigation URLs often carry dynamic ids.
      let pendingClick: DraftStep | null = null;
      let pendingNav: DraftStep | null = null;
      let lastClickHref: string | null = null; let lastClickTs: number | null = null;
      let currentPageId = activePageId;
      let followedChanged = false;
      for (const item of collected) {
        const { pageId, url: pageFullUrl, title } = item;
        const ev = item.ev;
        // The user moved to another tab (manual switch in the browser) — record a
        // Switch tab step so replay follows too, and follow it from here on.
        if (pageId !== currentPageId) {
          const tabName = draft.tabNames[pageId] ?? (title?.trim() ? title.trim().slice(0, 32) : `tab${Object.keys(draft.tabNames).length + 1}`);
          built.push(newStep("tabSwitch", { value: tabName, label: `Switch tab → ${tabName}`, meta: { target: tabName, targetUrl: pageFullUrl } }));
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
        if (kind === "click") step = newStep("click", { selector, tag, role, text: textVal, pageUrl, meta: href ? { href } : {} });
        else if (kind === "doubleClick") step = newStep("doubleClick", { selector, tag, role, text: textVal, pageUrl });
        else if (kind === "fill") step = newStep("fill", { selector, tag, role, text: textVal, value, pageUrl });
        else if (kind === "select") step = newStep("select", { selector, tag, value, pageUrl });
        else if (kind === "press") step = newStep("press", { selector, tag, key, pageUrl, value: key });
        else if (kind === "scroll") step = newStep("scroll", { value, pageUrl });
        else if (kind === "navigate" && url) step = newStep("navigate", { url, pageUrl: url });
        if (!step) continue;
        if (step.kind === "click" && step.meta["href"]) {
          lastClickHref = step.meta["href"] as string;
          lastClickTs = ts;
          pendingClick = step;
          continue;
        }
        if (step.kind === "navigate" && url && lastClickHref && lastClickTs != null && Math.abs(ts - lastClickTs) < 1500) {
          const norm = (u: string) => u.split("#")[0].split("?")[0];
          if (norm(url) === norm(lastClickHref) || url === lastClickHref) {
            pendingNav = step;
            continue;
          }
        }
        built.push(step);
      }
      if (pendingClick && pendingNav) {
        setNavConflict({ click: pendingClick, navigate: pendingNav });
      } else {
        if (pendingClick) built.push(pendingClick);
        if (pendingNav) built.push(pendingNav);
      }
      for (const s of built) addStepRaw(s);
      if (followedChanged && currentPageId !== activePageId) setActivePageId(currentPageId);
    } catch { /* ignore */ }
  }, [sessionId, isPaused, activePageId, addStepRaw, setActivePageId, draft.tabNames]);

  useEffect(() => {
    if (!isRecording || isPaused || navConflict) { if (pollRef.current) window.clearInterval(pollRef.current); pollRef.current = null; return; }
    void injectCapture();
    pollRef.current = window.setInterval(() => void drainEvents(), 700);
    return () => { if (pollRef.current) window.clearInterval(pollRef.current); };
  }, [isRecording, isPaused, navConflict, injectCapture, drainEvents]);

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
      steps: steps.map((s, i) => ({ ...s, seq: i + 1, meta: s.meta ?? {} })) as HumanStep[],
    };
    const saved = await saveStore(recording);
    if (saved) {
      toast("success", `Saved "${saved.name}" — ${saved.steps.length} steps.`);
      draft.clear();
      onSaved();
    } else toast("error", useHumanRecordingStore.getState().error ?? "Could not save recording");
  };

  // AI steps can produce several vars as one comma-separated token ({{username, password}}).
  // Split so every dropdown offers each variable individually — each holds its own value at replay.
  const variables = useMemo(() => {
    const set = new Set<string>();
    for (const s of steps) {
      if (s.variable) {
        for (const v of s.variable.split(",").map((x) => x.trim()).filter(Boolean)) set.add(v);
      }
    }
    return Array.from(set);
  }, [steps]);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-2">
        <div className="flex items-center gap-2 rounded-full border border-line bg-surface px-3 py-1.5">
          <span className={`h-2.5 w-2.5 rounded-full ${isRecording && !isPaused ? "animate-pulse bg-danger" : "bg-faint"}`} />
          <span className="text-xs font-medium text-text">{isRecording ? (isPaused ? "Paused" : "Recording") : "Ready"}</span>
          <span className="text-xs text-faint">{steps.length} steps</span>
        </div>
        <div className="ml-auto flex items-center gap-1.5">
          {!isRecording ? (
            <Button size="sm" variant="primary" onClick={() => setIsRecording(true)} disabled={!sessionId || !pageId} data-testid="human-record-start">
              <Play size={12} /> Record
            </Button>
          ) : (
            <>
              <Button size="sm" variant="secondary" onClick={() => setIsPaused((v) => !v)} data-testid="human-record-pause">
                {isPaused ? <Play size={12} /> : <Pause size={12} />} {isPaused ? "Resume" : "Pause"}
              </Button>
              <Button size="sm" variant="secondary" onClick={() => setIsRecording(false)} data-testid="human-record-stop">
                <Square size={12} /> Stop
              </Button>
            </>
          )}
          <Button size="sm" variant="ghost" onClick={() => { if (steps.length > 0) setShowConfirmClose(true); else onClose(); }}>Close</Button>
        </div>
      </div>

      <div className="flex items-center gap-2">
        <Input placeholder="Recording name — e.g. Check inbox and save email" value={name} onChange={(e) => setName(e.target.value)} className="flex-1" data-testid="human-record-name" />
        <Button size="sm" variant="secondary" onClick={() => setShowLoad(true)} data-testid="human-record-load">
          <FolderOpen size={12} /> Load
        </Button>
        <Button size="sm" variant="primary" onClick={() => void handleSave()} disabled={!canSave} data-testid="human-record-save">
          <Save size={12} /> Save
        </Button>
        {steps.length > 0 ? <Button size="sm" variant="ghost" onClick={() => setShowConfirmClear(true)}>Clear</Button> : null}
      </div>

      {!sessionId || !pageId ? (
        <p className="rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-800 dark:bg-amber-950/30 dark:text-amber-200">
          Start the browser for this profile first — recording captures real clicks and typing in the live page.
        </p>
      ) : null}

      <Card className="flex max-h-[42vh] flex-col">
        <div className="flex items-center justify-between border-b border-line px-4 py-3">
          <h3 className="text-sm font-medium text-text">Steps</h3>
          <div className="flex flex-wrap items-center gap-1">
            <Button size="sm" variant="secondary" onClick={() => setShowExtract(true)} data-testid="human-add-extract">
              <Copy size={12} /> Extract
            </Button>
            <Button size="sm" variant="secondary" onClick={() => setShowRead(true)} data-testid="human-add-read">
              <Eye size={12} /> Read
            </Button>
            <Button size="sm" variant="secondary" onClick={() => setShowWrite(true)} data-testid="human-add-write">
              <Save size={12} /> Write
            </Button>
            <Button size="sm" variant="secondary" onClick={() => setShowAi(true)} data-testid="human-add-ai">
              <Sparkles size={12} /> AI
            </Button>
            <Button size="sm" variant="secondary" onClick={() => setShowLogic(true)} data-testid="human-add-logic">
              <Eye size={12} /> If
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setShowAdd(true)} data-testid="human-add-step">
              <Plus size={12} /> Add
            </Button>
          </div>
        </div>

        {steps.length === 0 ? (
          <div className="px-4 py-10 text-center">
            <MousePointer2 size={20} className="mx-auto text-faint" />
            <p className="mt-2 text-sm text-muted">No steps yet</p>
            <p className="mx-auto mt-1 max-w-sm text-xs text-faint">
              Hit Record and use the browser normally — clicks and typing are captured. Or use Add (New tab is first) and Extract to save text as variables.
            </p>
          </div>
        ) : (
          <ul className="flex-1 overflow-y-auto divide-y divide-line pb-8">
            {steps.map((step, idx) => {
              const Icon = KIND_ICON[step.kind] ?? Eye;
              return (
                <li key={step.seq} className="flex items-start gap-3 px-4 py-2.5">
                  <span className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-lg bg-surface2 text-faint"><Icon size={13} /></span>
                  <div className="min-w-0 flex-1">
                    <p className="flex flex-wrap items-center gap-2 text-xs font-medium text-text">
                      <span>{idx + 1}. {step.label ?? KIND_LABEL[step.kind]}</span>
                      {step.variable ? <span className="rounded-full bg-brand-500/10 px-2 py-0.5 text-[11px] font-medium text-brand-600 dark:text-brand-300">{"{{"}{step.variable}{"}}"}</span> : null}
                    </p>
                    <p className="mt-0.5 truncate font-mono text-[11px] text-muted" title={toDisplayValue(step)}>{toDisplayValue(step)}</p>
                    {step.kind === "extract" ? <p className="mt-0.5 text-[11px] text-faint">Use {"{{"} {step.variable} {"}}"} in later steps</p> : null}
                  </div>
                  <button type="button" onClick={() => removeStep(step.seq)} className="rounded-lg p-1 text-faint hover:bg-surface2 hover:text-danger" aria-label="Remove step"><Trash2 size={13} /></button>
                </li>
              );
            })}
          </ul>
        )}
      </Card>

      <p className="text-xs text-faint">
        Tip: <strong>Add → New tab</strong> first, then navigate/click. Pick elements (no selectors) and save as variables via dropdown. AI prompt is the only place to type {"{{var}}"}.
      </p>

      {showAdd ? <AddStepSheet onAdd={wrapAddStep} onClose={() => setShowAdd(false)} sessionId={sessionId} pageId={activePageId} onPageIdChange={setActivePageId} variables={variables} draft={draft} /> : null}
      {showExtract ? <ExtractSheet onAdd={wrapAddStep} onClose={() => setShowExtract(false)} sessionId={sessionId} pageId={activePageId} variables={variables} draft={draft} /> : null}
      {showRead ? <ReadFileSheet onAdd={wrapAddStep} onClose={() => setShowRead(false)} variables={variables} draft={draft} /> : null}
      {showWrite ? <WriteFileSheet onAdd={wrapAddStep} onClose={() => setShowWrite(false)} variables={variables} /> : null}
      {showAi ? <AiSheet onAdd={wrapAddStep} onClose={() => setShowAi(false)} variables={variables} varValues={draft.varValues} setVarValues={draft.setVarValues} /> : null}
      {showLogic ? <LogicSheet onAdd={wrapAddStep} onClose={() => setShowLogic(false)} sessionId={sessionId} pageId={activePageId} variables={variables} draft={draft} /> : null}
      {navConflict ? (
        <ResolveNavSheet
          conflict={navConflict}
          onResolve={(choice) => {
            if (choice === "click") addStepRaw(navConflict.click);
            else if (choice === "navigate") addStepRaw(navConflict.navigate);
            else if (choice === "both") { addStepRaw(navConflict.click); addStepRaw(navConflict.navigate); }
            setNavConflict(null);
          }}
        />
      ) : null}
      {showExport ? <ExportSheet onClose={() => setShowExport(false)} sessionId={sessionId} pageId={activePageId} steps={steps} /> : null}
      {showConfirmClear ? (
        <Modal open onClose={() => setShowConfirmClear(false)} title="Clear recording?">
          <div className="space-y-3">
            <p className="text-sm text-muted">You have {steps.length} unsaved steps. Clearing will discard them permanently unless you save first.</p>
            <div className="flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setShowConfirmClear(false)}>Cancel</Button>
              <Button variant="primary" onClick={() => { draft.clear(); toast("success", "Draft cleared"); setShowConfirmClear(false); }}>Clear anyway</Button>
            </div>
          </div>
        </Modal>
      ) : null}
      {showConfirmClose ? (
        <Modal open onClose={() => setShowConfirmClose(false)} title="Close without saving?">
          <div className="space-y-3">
            <p className="text-sm text-muted">You have {steps.length} unsaved steps. They stay persisted until you clear or save, but closing will hide the recorder. Save first?</p>
            <div className="flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setShowConfirmClose(false)}>Keep editing</Button>
              <Button variant="secondary" onClick={() => { setShowConfirmClose(false); onClose(); }}>Close anyway</Button>
              <Button variant="primary" onClick={() => { setShowConfirmClose(false); void handleSave(); }}>Save first</Button>
            </div>
          </div>
        </Modal>
      ) : null}
      {showLoad ? <LoadSheet onClose={() => setShowLoad(false)} onLoad={(rec) => { draft.setSteps(rec.steps as DraftStep[]); draft.setName(rec.name); setShowLoad(false); toast("success", `Loaded "${rec.name}" — continue editing.`); }} /> : null}
    </div>
  );
}

function LoadSheet({ onClose, onLoad }: { onClose: () => void; onLoad: (r: HumanRecording) => void }) {
  const { recordings, loading, load } = useHumanRecordingStore();
  const [busyId, setBusyId] = useState<string | null>(null);
  useEffect(() => { void load(); }, [load]);
  return (
    <Modal open onClose={onClose} title="Load previous recording">
      <div className="space-y-2 max-h-[55vh] overflow-y-auto pr-1">
        {loading && recordings.length === 0 ? <p className="text-sm text-muted">Loading recordings…</p> : null}
        {recordings.length === 0 ? (
          <p className="text-sm text-muted">No saved recordings yet.</p>
        ) : (
          recordings.map((r) => (
            <button
              key={r.recordingId}
              type="button"
              onClick={() => { if (busyId) return; setBusyId(r.recordingId); onLoad(r); }}
              disabled={busyId !== null}
              className="flex w-full items-center gap-3 rounded-xl border border-line bg-surface2/50 px-3 py-2 text-left hover:bg-surface2 disabled:opacity-50"
            >
              <FolderOpen size={14} className="shrink-0 text-faint" />
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm font-medium text-text">{r.name}</p>
                <p className="truncate text-[11px] text-faint">{r.steps.length} steps · {new Date(r.createdAtMs).toLocaleString()}</p>
              </div>
            </button>
          ))
        )}
      </div>
      <div className="mt-3 flex justify-end"><Button variant="ghost" onClick={onClose}>Close</Button></div>
    </Modal>
  );
}

function ResolveNavSheet({ conflict, onResolve }: { conflict: { click: DraftStep; navigate: DraftStep }; onResolve: (choice: "click" | "navigate" | "both" | "skip") => void }) {
  return (
    <Modal open onClose={() => onResolve("skip")} title="Click or navigate?">
      <div className="space-y-3">
        <p className="text-xs text-muted">This click also navigated to a new URL. Navigation URLs often contain changing ids that break replays — clicking the element is usually safer.</p>
        <div className="rounded-xl border border-line bg-surface2/50 p-3">
          <p className="text-xs font-medium text-text">Click</p>
          <p className="mt-0.5 truncate font-mono text-[11px] text-muted">{conflict.click.selector}</p>
          <p className="mt-1 truncate text-[11px] text-faint">{conflict.click.tag}{conflict.click.text ? ` — "${conflict.click.text.slice(0, 80)}"` : ""}</p>
        </div>
        <div className="rounded-xl border border-line bg-surface2/50 p-3">
          <p className="text-xs font-medium text-text">Navigated to</p>
          <p className="mt-0.5 truncate font-mono text-[11px] text-muted">{conflict.navigate.url}</p>
        </div>
        <div className="space-y-2">
          <Button variant="primary" className="w-full" onClick={() => onResolve("click")}>Use click only (recommended)</Button>
          <Button variant="secondary" className="w-full" onClick={() => onResolve("navigate")}>Use navigate URL</Button>
          <div className="flex gap-2">
            <Button variant="ghost" className="flex-1" onClick={() => onResolve("both")}>Add both</Button>
            <Button variant="ghost" className="flex-1" onClick={() => onResolve("skip")}>Skip</Button>
          </div>
        </div>
      </div>
    </Modal>
  );
}

function AddStepSheet({ onAdd, onClose, sessionId, pageId, onPageIdChange, variables, draft }: { onAdd: (s: DraftStep) => void; onClose: () => void; sessionId: string | null; pageId: string | null; onPageIdChange: (id: string | null) => void; variables: string[]; draft: ReturnType<typeof useHumanRecorderDraft.getState> }) {
  // Reordered: most-used first: New tab
  const pickerKinds: HumanStepKind[] = ["tabOpen","tabSwitch","tabClose","setVariable","navigate","click","doubleClick","fill","type","press","select","scroll","hover","wait","clipboardCopy","clipboardPaste","upload","screenshot"];
  const [kind, setKind] = useState<HumanStepKind>("tabOpen");
  const [url, setUrl] = useState("");
  const [value, setValue] = useState(""); // for fill/type/select value or switch target
  const [selectedVar, setSelectedVar] = useState(""); // dropdown for variable-based values
  const [key, setKey] = useState("");
  const [tag, setTag] = useState("");
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [liveTabs, setLiveTabs] = useState<Array<{ pageId: string; url: string; title: string }>>([]);
  const isTabKind = kind === "tabOpen" || kind === "tabSwitch" || kind === "tabClose";
  const needsPick = ["click","doubleClick","hover","fill","type","select"].includes(kind);
  const needsValueVar = ["fill","type","select"].includes(kind);
  const canLive = Boolean(sessionId);
  useEffect(() => {
    if (!sessionId || !isTabKind) return;
    let cancelled = false;
    (async () => { try { const pages = await listPages(sessionId); if (!cancelled) setLiveTabs(pages as unknown as typeof liveTabs); } catch { /* ignore */ } })();
    return () => { cancelled = true; };
  }, [sessionId, kind, isTabKind]);
  const tabOptions = useMemo(() => {
    const map = new Map<string, { value: string; label: string; pageId: string; url: string }>();
    for (const [pid, nm] of Object.entries(draft.tabNames)) {
      const key = nm.toLowerCase();
      if (!map.has(key)) {
        const live = liveTabs.find((t) => t.pageId === pid);
        let suffix = pid.slice(0, 6);
        if (live) {
          try { const u = new URL(live.url); suffix = u.hostname; } catch { suffix = live.url.slice(0, 24); }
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
        try { const u = new URL(t.url); suffix = u.hostname; } catch { suffix = t.url.slice(0, 24); }
        map.set(key, { value: nm, label: `${nm} — ${suffix}`, pageId: t.pageId, url: t.url });
      }
    });
    const syn = Array.from(new Set(draft.steps.filter((s) => s.kind === "tabOpen").map((s) => (s.meta["tag"] ?? s.value) as string | null).filter(Boolean) as string[]));
    syn.forEach((nm) => {
      const key = nm.toLowerCase();
      if (!map.has(key)) map.set(key, { value: nm, label: nm, pageId: "", url: "" });
    });
    return Array.from(map.values());
  }, [draft.tabNames, draft.steps, liveTabs]);
  // Resolve a picked tab name to its live page id — exact draft name first, then live tab match. No arbitrary fallback.
  const resolveTabPageId = useCallback((hint: string): string | null => {
    const lower = hint.toLowerCase();
    const entry = Object.entries(draft.tabNames).find(([, nm]) => nm.toLowerCase() === lower);
    if (entry) return entry[0];
    const live = liveTabs.find((t) => t.title.toLowerCase().includes(lower) || t.url.toLowerCase().includes(lower) || t.pageId.toLowerCase().includes(lower));
    return live ? live.pageId : null;
  }, [draft.tabNames, liveTabs]);
  const handlePick = async () => {
    if (!sessionId || !pageId) { toast("error", "Start the browser to pick"); return; }
    setPicking(true); const r = await pickOnPage(sessionId, pageId); setPicking(false);
    if (r) { setPick(r); toast("success", `Picked ${r.tag} — "${r.text.slice(0, 40)}"`); } else toast("error", "Pick cancelled");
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
    if (!canLive || !sessionId || !pageId) return;
    const finalValue = resolveVars(resolvedValue || "", draft.varValues);
    const sel = pick?.selector;
    let op: AutomationOperation | null = null;
    if (sel && ["click","doubleClick","hover","fill","type","select"].includes(kind)) {
      const target: ElementTarget = { type: "locator", locator: { type: "css", selector: sel } };
      if (kind === "click") op = { type: "click", pageId, target };
      else if (kind === "doubleClick") op = { type: "doubleClick", pageId, target };
      else if (kind === "hover") op = { type: "hover", pageId, target };
      else if (kind === "fill") op = { type: "fill", pageId, target, value: finalValue };
      else if (kind === "type") op = { type: "type", pageId, target, text: finalValue };
      else if (kind === "select") op = { type: "selectOption", pageId, target, values: [finalValue] };
    } else if (kind === "press" && (key || value)) {
      const target: ElementTarget = { type: "locator", locator: { type: "css", selector: "body" } };
      op = { type: "press", pageId, target, key: key || value || "" };
    } else if (kind === "scroll" && value) {
      const y = parseInt(value, 10);
      if (!Number.isNaN(y)) op = { type: "scroll", pageId, x: 0, y };
    }
    if (!op) return;
    try {
      try { await runAutomation(sessionId, { type: "evaluate", pageId, script: "(() => { window.__keresSuppressCapture = true; return 'ok'; })()" }); } catch { /* ignore */ }
      await runAutomation(sessionId, op);
    } catch (e) {
      toast("error", `${KIND_LABEL[kind]} live failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`);
    } finally {
      try { await runAutomation(sessionId, { type: "evaluate", pageId, script: "(() => { window.__keresSuppressCapture = false; return 'ok'; })()" }); } catch { /* ignore */ }
    }
  }, [canLive, sessionId, pageId, kind, pick, resolvedValue, key, value, draft.varValues]);
  return (
    <Modal open onClose={onClose} title="Add step">
      <div className="space-y-3">
        <label className="block text-xs font-medium text-text">
          What to do
          <select value={kind} onChange={(e) => { setKind(e.target.value as HumanStepKind); setPick(null); setValue(""); setSelectedVar(""); }} className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            {pickerKinds.map((k) => <option key={k} value={k}>{KIND_LABEL[k]}</option>)}
          </select>
        </label>
        {needsPick ? (
          <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
            <p className="text-xs font-medium text-text">Pick what to {kind} on the page</p>
            {!pick ? (
              <Button variant="primary" size="sm" onClick={() => void handlePick()} disabled={picking || !canLive} className="w-full">
                <MousePointer2 size={12} /> {picking ? "Move mouse & click on page…" : "Pick on page — hover then click"}
              </Button>
            ) : (
              <div className="rounded-lg border border-line bg-surface px-3 py-2">
                <p className="text-xs font-medium text-text">{pick.tag} — "{pick.text.slice(0, 60)}"</p>
                <p className="truncate font-mono text-[11px] text-muted">{pick.selector}</p>
                <div className="mt-2 flex gap-2"><Button variant="secondary" size="sm" onClick={() => void handlePick()} disabled={picking}>Pick again</Button><Button variant="ghost" size="sm" onClick={() => setPick(null)}>Clear</Button></div>
              </div>
            )}
            <p className="text-[11px] text-faint">No selectors to type.</p>
          </div>
        ) : null}
        {kind === "navigate" ? <Input placeholder="https://example.com" value={url} onChange={(e) => setUrl(e.target.value)} /> : null}
        {kind === "tabOpen" ? (
          <>
            <Input placeholder="https://example.com  (new tab URL)" value={url} onChange={(e) => setUrl(e.target.value)} />
            <Input placeholder="Tab name — e.g. inbox (auto: tab1, tab2 if empty)" value={tag} onChange={(e) => setTag(e.target.value)} />
            {canLive ? <p className="text-[11px] text-faint">Will open live and be named {tag.trim() || `tab${draft.nextTabIndex}`}.</p> : null}
          </>
        ) : null}
        {kind === "tabSwitch" ? (
          <div className="space-y-2">
            <label className="block text-xs font-medium text-text">Switch to tab</label>
            <select value={value} onChange={(e) => setValue(e.target.value)} className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm">
              <option value="">Choose a tab…</option>
              {tabOptions.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
            </select>
            {canLive ? <p className="text-[11px] text-faint">Recorder will follow the tab switch live and stay there even if you click elsewhere in the browser.</p> : null}
          </div>
        ) : null}
        {kind === "tabClose" ? (
          <div className="space-y-2">
            <label className="block text-xs font-medium text-text">Close tab</label>
            <select value={value} onChange={(e) => setValue(e.target.value)} className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm">
              <option value="">Choose a tab…</option>
              {tabOptions.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
            </select>
          </div>
        ) : null}
        {kind === "setVariable" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Set a variable the recorder will use later</p>
            <VariableSelect value={selectedVar} onChange={setSelectedVar} variables={variables} placeholder="Variable to set (choose or create)" />
            <div className="flex items-center gap-2 text-[11px] text-faint"><span className="flex-1 border-t border-line" /> value <span className="flex-1 border-t border-line" /></div>
            <Input placeholder={selectedVar ? `Value for {{${selectedVar}}} — can reference {{otherVar}}` : "Value — e.g. hello, {{Name}}"} value={value} onChange={(e) => setValue(e.target.value)} />
            {selectedVar ? <p className="text-[11px] text-faint">Will store the (resolved) value into <code className="rounded bg-surface2 px-1">{"{{"}{selectedVar}{"}}"}</code> at replay.</p> : null}
          </div>
        ) : null}
        {needsValueVar ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Value to {kind}</p>
            {variables.length > 0 ? (
              <VariableSelect value={selectedVar} onChange={setSelectedVar} variables={variables} placeholder="Choose a variable for the value" />
            ) : null}
            <div className="flex items-center gap-2 text-[11px] text-faint"><span className="flex-1 border-t border-line" /> or type <span className="flex-1 border-t border-line" /></div>
            <Input placeholder={selectedVar ? `Using {{${selectedVar}}} — or override by typing` : "Type a value"} value={value} onChange={(e) => { setValue(e.target.value); if (e.target.value) setSelectedVar(""); }} />
            {selectedVar ? <p className="text-[11px] text-faint">Will insert <code className="rounded bg-surface2 px-1">{"{{"}{selectedVar}{"}}"}</code> at replay.</p> : null}
          </div>
        ) : null}
        {kind === "press" ? <Input placeholder="Key — e.g. Enter, Tab, Ctrl+V" value={key} onChange={(e) => setKey(e.target.value)} /> : null}
        {kind === "wait" ? <Input placeholder="Milliseconds — e.g. 2000" value={value} onChange={(e) => setValue(e.target.value)} /> : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose} disabled={busy}>Cancel</Button>
          <Button
            variant="primary"
            disabled={busy || (kind === "navigate" && !url.trim()) || (kind === "tabOpen" && !url.trim()) || (kind === "tabSwitch" && !value.trim()) || (kind === "setVariable" && !selectedVar) || (needsPick && !pick)}
            onClick={async () => {
              setBusy(true);
              try {
                if (canLive && sessionId) {
                  if (kind === "tabOpen") {
                    try {
                      const newPage = await createPage(sessionId);
                      const resolvedTag = tag.trim() || draft.registerTab(newPage.pageId, null);
                      if (!tag.trim()) draft.registerTab(newPage.pageId, resolvedTag);
                      else draft.setTabName(newPage.pageId, tag.trim());
                      if (url.trim()) await runAutomation(sessionId, { type: "navigate", pageId: newPage.pageId, url: url.trim() });
                      // Show the new tab in the browser and follow it automatically.
                      try { await activatePage(sessionId, newPage.pageId); } catch { /* ignore */ }
                      onPageIdChange(newPage.pageId);
                      // also mirror capture injection
                      setTimeout(() => void (async () => { try { const s = await getCaptureScript(); await runAutomation(sessionId, { type: "evaluate", pageId: newPage.pageId, script: s }); } catch { void 0; } })(), 400);
                    } catch (e) { toast("error", `Tab open live failed: ${String((e as Error)?.message ?? e).slice(0, 200)}`); }
                  } else if (kind === "tabSwitch") {
                    try {
                      const pages = await listPages(sessionId);
                      const pid = resolveTabPageId(value.trim());
                      const found = pid ? (pages.find((p) => p.pageId === pid) ?? null) : null;
                      if (found) {
                        onPageIdChange(found.pageId);
                        // Actually show the tab in the browser and follow it.
                        try { await activatePage(sessionId, found.pageId); } catch { /* ignore */ }
                        // inject capture on new page
                        try { const s = await getCaptureScript(); await runAutomation(sessionId, { type: "evaluate", pageId: found.pageId, script: s }); } catch { void 0; }
                        toast("success", `Switched to ${draft.tabNames[found.pageId] ?? found.title ?? found.pageId}`);
                      } else {
                        toast("error", `Could not find tab "${value.trim()}"`);
                      }
                    } catch { void 0; }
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
                        try { localStorage.setItem("keres-human-recorder-draft", JSON.stringify({ ...JSON.parse(localStorage.getItem("keres-human-recorder-draft") ?? "{}"), tabNames: rest })); } catch { void 0; }
                        const fresh = await listPages(sessionId);
                        onPageIdChange(fresh[0]?.pageId ?? null);
                      } else {
                        toast("error", `Could not find tab "${value.trim()}" to close`);
                      }
                    } catch { void 0; }
                  } else if (kind === "navigate" && pageId && url.trim()) {
                    try { await runAutomation(sessionId, { type: "navigate", pageId, url: url.trim() }); } catch (e) { toast("error", `Navigate live failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`); }
                  } else {
                    // Element-based / input actions — mirror them in the browser so the
                    // recorded step is immediately visible, resolving {{variables}} live.
                    await mirrorElementAction();
                  }
                }
                const step = newStep(kind, {
                  selector: pick?.selector || null,
                  url: url || null,
                  value: kind === "press" ? key || value || null : (kind === "tabOpen" ? tag || null : (kind === "setVariable" ? value || null : resolvedValue || null)),
                  key: key || null,
                  variable: kind === "setVariable" ? (selectedVar || null) : null,
                  tag: pick?.tag || null,
                  text: pick?.text || null,
                  name: pick?.name || null,
                  meta: kind === "tabOpen" ? { tag: tag.trim() || `tab${draft.nextTabIndex - 1}` } : kind === "setVariable" ? { variable: selectedVar || "" } : pick?.href ? { href: pick.href } : kind==="tabSwitch" || kind==="tabClose" ? { target: value, ...(tabOptions.find((o) => o.value === value)?.url ? { targetUrl: tabOptions.find((o) => o.value === value)!.url } : {}) } : {},
                });
                onAdd(step);
                const mirrored = canLive && (isTabKind || kind === "navigate" || ["click","doubleClick","hover","fill","type","select","press","scroll"].includes(kind));
                toast("success", mirrored ? `${KIND_LABEL[kind]} added and mirrored live.` : `${KIND_LABEL[kind]} step added.`);
              } finally { setBusy(false); onClose(); }
            }}
          >
            {busy ? "Adding…" : "Add step"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function ExtractSheet({ onAdd, onClose, sessionId, pageId, variables, draft }: { onAdd: (s: DraftStep) => void; onClose: () => void; sessionId: string | null; pageId: string | null; variables: string[]; draft: ReturnType<typeof useHumanRecorderDraft.getState> }) {
  const [mode, setMode] = useState<"element" | "page">("element");
  const [variable, setVariable] = useState("");
  const [useExisting, setUseExisting] = useState("");
  const [attribute, setAttribute] = useState("text");
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const canPick = Boolean(sessionId && pageId);
  const handlePick = async () => {
    if (!sessionId || !pageId) { toast("error", "Start the browser to pick"); return; }
    setPicking(true); const r = await pickOnPage(sessionId, pageId); setPicking(false);
    if (r) { setPick(r); toast("success", `Picked ${r.tag}`); }
  };
  const finalVar = useExisting || variable;
  return (
    <Modal open onClose={onClose} title="Extract — save text as variable">
      <div className="space-y-3">
        <div className="flex gap-2">
          <Button variant={mode === "element" ? "primary" : "secondary"} size="sm" onClick={() => setMode("element")}>Pick element</Button>
          <Button variant={mode === "page" ? "primary" : "secondary"} size="sm" onClick={() => setMode("page")}>Page content</Button>
        </div>
        <p className="text-xs text-muted">
          {mode === "element" ? "Click Pick, hover the element and click — no code. Page content saves the whole visible page." : "Saves the whole visible page text (up to 15k chars) as a variable for AI or later steps."}
        </p>
        {mode === "element" ? (
          !pick ? (
            <Button variant="primary" size="sm" onClick={() => void handlePick()} disabled={picking || !canPick} className="w-full">
              <MousePointer2 size={12} /> {picking ? "On page — hover then click…" : "Pick on page"}
            </Button>
          ) : (
            <div className="rounded-xl border border-line bg-surface2/50 p-3">
              <p className="text-xs font-medium text-text">{pick.tag} — "{pick.text.slice(0, 80)}"</p>
              <p className="truncate font-mono text-[11px] text-muted">{pick.selector}</p>
              <div className="mt-2 flex gap-2"><Button variant="secondary" size="sm" onClick={() => void handlePick()} disabled={picking}>Pick again</Button><Button variant="ghost" size="sm" onClick={() => setPick(null)}>Clear</Button></div>
            </div>
          )
        ) : (
          <p className="rounded-lg border border-line bg-surface2 px-3 py-2 text-xs text-muted">Will capture the entire page text when this step runs.</p>
        )}
        <div className="flex gap-2">
          <select value={attribute} onChange={(e) => setAttribute(e.target.value)} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            <option value="text">Text</option>
            <option value="value">Value</option>
            <option value="href">Link</option>
            <option value="html">HTML</option>
          </select>
          <div className="flex-1">
            {variables.length ? (
              <select value={useExisting} onChange={(e) => setUseExisting(e.target.value)} className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm">
                <option value="">Pick existing or create new…</option>
                {variables.map((v) => <option key={v} value={v}>{`{{${v}}}`}</option>)}
              </select>
            ) : null}
          </div>
        </div>
        <Input placeholder="Variable name — e.g. Email (creates {{Email}})" value={variable} onChange={(e) => setVariable(e.target.value.replace(/[^A-Za-z0-9_]/g, ""))} />
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            onClick={() => {
              if (mode === "element" && !pick) return;
              const v = finalVar.trim(); if (!v) { toast("error", "Variable name required"); return; }
              const sel = mode === "page" ? null : pick!.selector;
              onAdd(newStep("extract", { selector: sel, variable: v, attribute, tag: pick?.tag ?? null, text: pick?.text ?? null, name: pick?.name ?? null, label: `Extract ${v}`, meta: { scope: mode } }));
              if (mode === "element" && pick?.text) draft.setVarValue(v, pick.text);
              toast("success", `Extract → {{${v}}}`); onClose();
            }}
            disabled={(mode === "element" && !pick) || !finalVar.trim()}
          >
            Save extract
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function LogicSheet({ onAdd, onClose, sessionId, pageId, variables, draft }: { onAdd: (s: DraftStep) => void; onClose: () => void; sessionId: string | null; pageId: string | null; variables: string[]; draft: ReturnType<typeof useHumanRecorderDraft.getState> }) {
  const [source, setSource] = useState<HumanCondition["source"]>("element");
  const [selector, setSelector] = useState("");
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const [checkVar, setCheckVar] = useState(""); // WHICH variable to check (source === "variable")
  const [expected, setExpected] = useState("");
  const [expectedVar, setExpectedVar] = useState("");
  const [timeoutSec, setTimeoutSec] = useState("20");
  const [operator, setOperator] = useState<HumanCondition["operator"]>("contains");
  const [thenDoSteps, setThenDoSteps] = useState<DraftStep[]>([]);
  // mini action builder — includes tab actions
  const actionKinds: HumanStepKind[] = ["tabOpen","tabSwitch","tabClose","click","doubleClick","fill","type","press","select","scroll","hover","navigate","wait","setVariable","clipboardCopy","clipboardPaste","screenshot"];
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
  const actNeedsPick = ["click","doubleClick","hover","fill","type","select"].includes(actKind);
  const actNeedsValueVar = ["fill","type","select"].includes(actKind);
  const tabOptions = useMemo(() => {
    const seen = new Set<string>();
    const opts: Array<{ value: string; label: string }> = [];
    for (const nm of Object.values(draft.tabNames)) {
      const key = nm.toLowerCase();
      if (!seen.has(key)) { seen.add(key); opts.push({ value: nm, label: nm }); }
    }
    for (const s of draft.steps) {
      if (s.kind === "tabOpen") {
        const nm = (s.meta["tag"] ?? s.value) as string | undefined;
        if (nm) { const key = nm.toLowerCase(); if (!seen.has(key)) { seen.add(key); opts.push({ value: nm, label: nm }); } }
      }
    }
    return opts;
  }, [draft.tabNames, draft.steps]);
  const handlePick = async () => {
    if (!sessionId || !pageId) { toast("error", "Start browser to pick"); return; }
    setPicking(true); const r = await pickOnPage(sessionId, pageId); setPicking(false);
    if (r) { setPick(r); setSelector(r.selector); toast("success", `Picked ${r.tag}`); }
  };
  const handleActPick = async () => {
    if (!sessionId || !pageId) { toast("error", "Start browser to pick"); return; }
    setActPicking(true); const r = await pickOnPage(sessionId, pageId); setActPicking(false);
    if (r) setActPick(r);
  };
  const addThenAction = () => {
    const actValueResolved = actNeedsValueVar && actVar ? `{{${actVar}}}` : actValue;
    const meta: Record<string, string> = {};
    if (actPick?.href) meta["href"] = actPick.href;
    if (actKind === "setVariable") meta["variable"] = actVar;
    if (actKind === "tabOpen") { if (actTag.trim()) meta["tag"] = actTag.trim(); }
    if (actKind === "tabSwitch" || actKind === "tabClose") meta["target"] = actTabTarget;
    const s: DraftStep = newStep(actKind, {
      selector: actNeedsPick ? (actPick?.selector ?? null) : null,
      url: actKind === "navigate" || actKind === "tabOpen" ? (actUrl || null) : null,
      value: actKind === "press" ? (actKey || actValue || null)
        : actKind === "wait" ? String(Number(actSec) * 1000 || 2000)
        : actKind === "tabSwitch" || actKind === "tabClose" ? (actTabTarget || null)
        : actKind === "tabOpen" ? (actTag || null)
        : actKind === "setVariable" ? (actValue || null)
        : (actValueResolved || null),
      key: actKind === "press" ? (actKey || null) : null,
      variable: actKind === "setVariable" ? (actVar || null) : null,
      tag: actPick?.tag ?? (actKind === "tabOpen" ? actTag || null : null),
      text: actPick?.text ?? null,
      name: actPick?.name ?? null,
      meta,
    });
    setThenDoSteps((prev) => [...prev, s]);
    setActPick(null); setActUrl(""); setActTag(""); setActTabTarget(""); setActValue(""); setActVar(""); setActKey(""); setActSec("2");
  };
  const apply = () => {
    let condition: HumanCondition;
    const finalExpected = expectedVar ? `{{${expectedVar}}}` : expected;
    const timeoutMs = Math.round((Number(timeoutSec) || 15) * 1000);
    const thenDoJson = thenDoSteps.length ? JSON.stringify(thenDoSteps.map((x, i) => ({ ...x, seq: i + 1 }))) : undefined;
    if (source === "element" && operator === "exists") {
      condition = { source, selector: selector || null, locator: null, attribute: "text", operator: "exists", expected: "", timeoutMs, elseAction: "continue", thenDo: thenDoJson };
    } else if (source === "element") {
      condition = { source, selector: selector || null, locator: null, attribute: "text", operator, expected: finalExpected, timeoutMs, elseAction: "continue", thenDo: thenDoJson };
    } else if (source === "variable") {
      condition = { source, selector: checkVar || null, locator: null, attribute: null, operator, expected: finalExpected, timeoutMs, elseAction: "continue", thenDo: thenDoJson };
    } else {
      condition = { source, selector: selector || null, locator: null, attribute: null, operator, expected: finalExpected, timeoutMs, elseAction: "continue", thenDo: thenDoJson };
    }
    onAdd(newStep("if", { condition, label: `If ${source === "variable" ? `{{${checkVar}}}` : finalExpected || "element"} ${operator}${thenDoSteps.length ? ` → ${thenDoSteps.length} action(s)` : ""}` }));
    onClose();
  };
  const isElementOp = operator === "exists" || operator === "visible" || operator === "hidden";
  const needsExpected = !(source === "element" && isElementOp) && source !== "constant";
  const canAddThen = !((actNeedsPick && !actPick)
    || (actKind === "navigate" && !actUrl.trim())
    || (actKind === "tabOpen" && !actUrl.trim())
    || ((actKind === "tabSwitch" || actKind === "tabClose") && !actTabTarget.trim())
    || (actKind === "setVariable" && !actVar)
    || (actNeedsValueVar && !actVar && !actValue.trim()));
  const canApply = !((source === "element" && operator !== "exists" && !selector.trim())
    || (needsExpected && !expected.trim() && !expectedVar)
    || (source === "variable" && !checkVar));
  return (
    <Modal open onClose={onClose} title="If — smart condition">
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <p className="text-xs text-muted">If the check is true, the recorder runs your chosen actions. Pick elements — no typing.</p>
        <label className="block text-xs font-medium text-text">Check
          <select value={source} onChange={(e) => { setSource(e.target.value as HumanCondition["source"]); setCheckVar(""); }} className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm">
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
            <VariableSelect value={checkVar} onChange={setCheckVar} variables={variables} placeholder="Choose variable to read" />
            {checkVar ? <p className="text-[11px] text-faint">Reads the value of <code className="rounded bg-surface2 px-1">{"{{"}{checkVar}{"}}"}</code> at replay.</p> : null}
          </div>
        ) : null}
        {source === "element" ? (
          !pick ? (
            <Button variant="secondary" size="sm" onClick={() => void handlePick()} disabled={picking || !sessionId} className="w-full">
              <MousePointer2 size={12} /> {picking ? "On page — hover then click…" : "Pick element to watch"}
            </Button>
          ) : (
            <div className="rounded-xl border border-line bg-surface2/50 p-3">
              <p className="text-xs font-medium text-text">{pick.tag} — "{pick.text.slice(0, 60)}"</p><p className="truncate font-mono text-[11px] text-muted">{pick.selector}</p>
              <div className="mt-2 flex gap-2"><Button variant="secondary" size="sm" onClick={() => void handlePick()} disabled={picking}>Pick again</Button><Button variant="ghost" size="sm" onClick={() => { setPick(null); setSelector(""); }}>Clear</Button></div>
            </div>
          )
        ) : null}
        <div className="flex gap-2">
          <select value={operator} onChange={(e) => setOperator(e.target.value as HumanCondition["operator"])} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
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
                  <select value={expectedVar} onChange={(e) => setExpectedVar(e.target.value)} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
                    <option value="">Use variable…</option>
                    {variables.map((v) => <option key={v} value={v}>{`{{${v}}}`}</option>)}
                  </select>
                ) : null}
                <Input placeholder="Expected value" value={expected} onChange={(e) => { setExpected(e.target.value); if (e.target.value) setExpectedVar(""); }} />
              </div>
            ) : null}
          </div>
        </div>
        {expectedVar ? <p className="text-[11px] text-faint">Comparing against <code className="rounded bg-surface2 px-1">{"{{"}{expectedVar}{"}}"}</code> live.</p> : null}
        <div className="flex items-center gap-2">
          <Input placeholder="Wait timeout" value={timeoutSec} onChange={(e) => setTimeoutSec(e.target.value.replace(/[^\d.]/g, ""))} className="w-28" />
          <span className="text-xs text-muted">seconds</span>
        </div>

        <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
          <p className="text-xs font-medium text-text">Then do — when true, run these actions</p>
          {thenDoSteps.length ? (
            <ul className="space-y-1">
              {thenDoSteps.map((s, i) => (
                <li key={i} className="flex items-center gap-2 rounded-lg bg-surface px-2 py-1 text-xs">
                  <span className="font-medium text-text">{i + 1}. {s.label ?? KIND_LABEL[s.kind]}</span>
                  <span className="min-w-0 flex-1 truncate font-mono text-faint">{toDisplayValue(s)}</span>
                  <button type="button" onClick={() => setThenDoSteps((prev) => prev.filter((_, x) => x !== i))} className="text-faint hover:text-danger">×</button>
                </li>
              ))}
            </ul>
          ) : <p className="text-[11px] text-faint">None yet — add one below.</p>}
          <div className="flex gap-2">
            <select value={actKind} onChange={(e) => { setActKind(e.target.value as HumanStepKind); setActPick(null); }} className="rounded-xl border border-line bg-surface px-2 py-1.5 text-sm">
              {actionKinds.map((k) => <option key={k} value={k}>{KIND_LABEL[k]}</option>)}
            </select>
            {actNeedsPick ? (
              <Button size="sm" variant="secondary" onClick={() => void handleActPick()} disabled={actPicking || !sessionId}>
                <MousePointer2 size={12} /> {actPicking ? "Picking…" : actPick ? actPick.tag : "Pick"}
              </Button>
            ) : null}
          </div>
          {actNeedsPick && actPick ? <p className="truncate font-mono text-[11px] text-faint">{actPick.tag} — "{actPick.text.slice(0, 40)}"</p> : null}
          {actKind === "navigate" || actKind === "tabOpen" ? <Input placeholder={actKind === "tabOpen" ? "https://example.com  (new tab URL)" : "https://example.com"} value={actUrl} onChange={(e) => setActUrl(e.target.value)} /> : null}
          {actKind === "tabOpen" ? <Input placeholder="Tab name — e.g. inbox (auto tab1/tab2)" value={actTag} onChange={(e) => setActTag(e.target.value)} /> : null}
          {actKind === "tabSwitch" || actKind === "tabClose" ? (
            <select value={actTabTarget} onChange={(e) => setActTabTarget(e.target.value)} className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm">
              <option value="">{actKind === "tabSwitch" ? "Switch to tab…" : "Close tab…"}</option>
              {tabOptions.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
            </select>
          ) : null}
          {actKind === "wait" ? (
            <div className="flex items-center gap-2">
              <Input placeholder="Seconds" value={actSec} onChange={(e) => setActSec(e.target.value.replace(/[^\d.]/g, ""))} className="w-28" />
              <span className="text-xs text-muted">seconds</span>
            </div>
          ) : null}
          {actKind === "press" ? <Input placeholder="Key — e.g. Enter" value={actKey} onChange={(e) => setActKey(e.target.value)} /> : null}
          {actKind === "setVariable" ? <VariableSelect value={actVar} onChange={setActVar} variables={variables} placeholder="Variable to set" /> : null}
          {actNeedsValueVar || actKind === "setVariable" ? (
            <Input placeholder={actKind === "setVariable" ? "Value (may reference {{var}})" : "Value (or pick variable)"} value={actValue} onChange={(e) => { setActValue(e.target.value); if (e.target.value) setActVar(""); }} />
          ) : null}
          {actNeedsValueVar && actVar ? <p className="text-[11px] text-faint">Using <code className="rounded bg-surface2 px-1">{"{{"}{actVar}{"}}"}</code></p> : null}
          <Button size="sm" variant="secondary" onClick={addThenAction} disabled={!canAddThen} className="w-full">+ Add action</Button>
        </div>

        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={apply} disabled={!canApply}>
            Add If{thenDoSteps.length ? ` (${thenDoSteps.length} action${thenDoSteps.length > 1 ? "s" : ""})` : ""}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

async function tryOpenFilePicker(filterName?: string, extensions?: string[]): Promise<string | null> {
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

function ReadFileSheet({ onAdd, onClose, variables, draft }: { onAdd: (s: DraftStep) => void; onClose: () => void; variables: string[]; draft: ReturnType<typeof useHumanRecorderDraft.getState> }) {
  const [filePath, setFilePath] = useState<string>("");
  const [fileName, setFileName] = useState<string>("");
  const [format, setFormat] = useState<"txt"|"csv"|"json"|"xlsx">("txt");
  const [mode, setMode] = useState<"whole"|"first"|"last"|"nth"|"incremental">("whole");
  const [lineNumber, setLineNumber] = useState("1");
  const [csvHeaders, setCsvHeaders] = useState<string[]>([]);
  const [csvMap, setCsvMap] = useState<Record<string,string>>({});
  const [jsonKeys, setJsonKeys] = useState<string[]>([]);
  const [jsonMap, setJsonMap] = useState<Record<string,string>>({});
  const [preview, setPreview] = useState<string>("");
  const [variable, setVariable] = useState("");
  const [picking, setPicking] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  // For csv/xlsx/json masking, variable per column/key
  const handlePickFile = async () => {
    setPicking(true);
    let picked: string | null = null;
    try {
      picked = await tryOpenFilePicker("Data", ["txt","csv","json","xlsx","xls"]);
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
          const headers = firstLine.split(",").map((h) => h.trim().replace(/^"|"$/g, "")).filter(Boolean);
          setCsvHeaders(headers);
          const init: Record<string,string> = {};
          headers.forEach((h) => init[h] = "");
          setCsvMap(init);
        } else if (pv.format === "json") {
          try {
            const parsed = JSON.parse(pv.content);
            let keys: string[] = [];
            if (Array.isArray(parsed) && parsed[0] && typeof parsed[0] === "object") keys = Object.keys(parsed[0] as Record<string,unknown>);
            else if (parsed && typeof parsed === "object") {
              for (const [k, v] of Object.entries(parsed as Record<string,unknown>)) {
                keys.push(k);
                if (v && typeof v === "object" && !Array.isArray(v)) {
                  for (const sub of Object.keys(v as Record<string,unknown>)) keys.push(`${k}.${sub}`);
                }
              }
            }
            setJsonKeys(keys);
            const init: Record<string,string> = {};
            keys.forEach((k) => init[k] = "");
            setJsonMap(init);
          } catch { /* ignore */ }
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
      const headers = firstLine.split(",").map((h) => h.trim().replace(/^"|"$/g, "")).filter(Boolean);
      setCsvHeaders(headers);
      if (headers.length) {
        const init: Record<string,string> = {};
        headers.forEach((h) => init[h] = "");
        setCsvMap(init);
      }
    } else if (ext === "json" && text) {
      try {
        const parsed = JSON.parse(text);
        let keys: string[] = [];
        if (Array.isArray(parsed) && parsed[0] && typeof parsed[0] === "object") keys = Object.keys(parsed[0] as Record<string,unknown>);
        else if (parsed && typeof parsed === "object") {
          // flatten one level for nested
          for (const [k, v] of Object.entries(parsed as Record<string,unknown>)) {
            keys.push(k);
            if (v && typeof v === "object" && !Array.isArray(v)) {
              for (const sub of Object.keys(v as Record<string,unknown>)) keys.push(`${k}.${sub}`);
            }
          }
        }
        setJsonKeys(keys);
        const init: Record<string,string> = {};
        keys.forEach((k) => init[k] = "");
        setJsonMap(init);
      } catch { /* ignore */ }
    }
  };
  const canAdd = filePath.trim() || preview.trim();
  return (
    <Modal open onClose={onClose} title="Read — file to variables">
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <p className="text-xs text-muted">Pick a file via the explorer. We detect columns (csv/xlsx) or keys (json) and let you map each to a variable. Works even after app restart — cursor for incremental is persisted.</p>
        <div className="flex gap-2">
          <Button variant="primary" size="sm" onClick={() => void handlePickFile()} disabled={picking}>{picking ? "Picking…" : "Choose file…"}</Button>
          <input ref={fileInputRef} type="file" accept=".txt,.csv,.json,.xlsx,.xls" onChange={onFileInput} className="flex-1 rounded-xl border border-line bg-surface px-2 py-1.5 text-xs" />
        </div>
        <Input placeholder="File path (from picker) — you can also paste a path" value={filePath} onChange={(e) => setFilePath(e.target.value)} />
        <div className="flex gap-2">
          <select value={format} onChange={(e) => setFormat(e.target.value as typeof format)} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm"><option value="txt">Text (.txt)</option><option value="csv">CSV (.csv)</option><option value="xlsx">Excel (.xlsx)</option><option value="json">JSON (.json)</option></select>
          <select value={mode} onChange={(e) => setMode(e.target.value as typeof mode)} className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            <option value="whole">Whole file</option>
            <option value="first">First line / first row</option>
            <option value="last">Last line / last row</option>
            <option value="nth">Nth line</option>
            <option value="incremental">Incremental (next each replay, persisted)</option>
          </select>
        </div>
        {mode === "nth" ? <Input placeholder="Line number (1-based)" value={lineNumber} onChange={(e) => setLineNumber(e.target.value.replace(/\D/g,""))} /> : null}
        {mode === "incremental" ? <p className="rounded-lg border border-line bg-surface2 px-3 py-2 text-[11px] text-faint">Cursor key <code className="rounded bg-surface px-1">{fileName || "file"}::{mode}</code> — current index {draft.getCursor(`${fileName}::${mode}`)} (persists after restart via draft store; Rust side persists under human_recordings/.cursors).</p> : null}
        {format === "txt" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Map file content to variable</p>
            <VariableSelect value={variable} onChange={setVariable} variables={variables} placeholder="Variable to store file text/line" />
            {mode !== "whole" ? <p className="text-[11px] text-faint">Will read <strong>{mode}</strong> line and store in {"{{"} {variable || "var"} {"}}"}</p> : null}
          </div>
        ) : null}
        {format === "csv" || format === "xlsx" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Columns → variables</p>
            {!csvHeaders.length ? <p className="text-[11px] text-faint">Pick a CSV/Excel file via the HTML input to auto-detect headers, then map each column to a variable.</p> : null}
            {csvHeaders.map((h) => (
              <div key={h} className="flex items-center gap-2">
                <span className="w-28 truncate rounded bg-surface2 px-2 py-1 text-xs font-mono text-text">{h}</span>
                <span className="text-faint">→</span>
                <div className="flex-1"><VariableSelect value={csvMap[h] ?? ""} onChange={(v) => setCsvMap((m) => ({ ...m, [h]: v }))} variables={variables} placeholder={`Variable for ${h}`} /></div>
              </div>
            ))}
            {csvHeaders.length === 0 ? <Input placeholder="Or type headers comma-separated, e.g. email, name, price" value={csvHeaders.join(",")} onChange={(e) => { const hs = e.target.value.split(",").map(s=>s.trim()).filter(Boolean); setCsvHeaders(hs); const m: Record<string,string> = {}; hs.forEach(h=> m[h]=csvMap[h]??""); setCsvMap(m); }} /> : null}
            {csvHeaders.length ? <p className="text-[11px] text-faint">Mode <strong>{mode}</strong> — whole reads all rows, other modes pick row. Variables are set as {"{{colVar}}"}.</p> : null}
          </div>
        ) : null}
        {format === "json" ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">JSON keys → variables</p>
            {!jsonKeys.length ? <p className="text-[11px] text-faint">Load a JSON file via the HTML picker to detect keys (supports nested e.g. user.name will appear as "user.name").</p> : null}
            {jsonKeys.map((k) => (
              <div key={k} className="flex items-center gap-2">
                <span className="w-36 truncate rounded bg-surface2 px-2 py-1 text-xs font-mono text-text">{k}</span>
                <span className="text-faint">→</span>
                <div className="flex-1"><VariableSelect value={jsonMap[k] ?? ""} onChange={(v) => setJsonMap((m) => ({ ...m, [k]: v }))} variables={variables} placeholder={`Variable for ${k}`} /></div>
              </div>
            ))}
            {jsonKeys.length===0 ? <Input placeholder="Or type keys comma-separated, e.g. email, user.name, items.0.price" value={jsonKeys.join(",")} onChange={(e)=>{ const ks=e.target.value.split(",").map(s=>s.trim()).filter(Boolean); setJsonKeys(ks); const m: Record<string,string>={}; ks.forEach(k=> m[k]=jsonMap[k]??""); setJsonMap(m);}} /> : null}
            <p className="text-[11px] text-faint">Use dot notation for nested (user.profile.email).</p>
          </div>
        ) : null}
        {preview ? <div className="rounded-xl border border-line bg-surface2 p-3"><p className="mb-1 text-xs font-medium text-text">Preview (first 2k)</p><pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words text-[11px] text-muted">{preview}</pre></div> : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            disabled={!canAdd}
            onClick={() => {
              const meta: Record<string,string> = {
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
              const primaryVar = format === "txt" ? variable : format==="csv" ? Object.values(csvMap).find(Boolean) ?? "" : format==="json" ? Object.values(jsonMap).find(Boolean) ?? "" : "";
              onAdd(newStep("read", { variable: primaryVar || variable || "content", label: `Read ${fileName || "file"} → ${primaryVar || variable || "var"}`, meta }));
              // seed test values for AI preview from the loaded preview text
              if (format === "txt" && variable && preview) draft.setVarValue(variable, preview.slice(0, 1000));
              else if (format === "csv" || format === "xlsx") {
                const vals: Record<string,string> = {};
                for (const h of csvHeaders) {
                  const mapVar = csvMap[h];
                  if (mapVar) vals[mapVar] = preview.slice(0, 200);
                }
                if (Object.keys(vals).length) draft.setVarValues(vals);
              }
              toast("success", `Read file step added for ${fileName || filePath}`); onClose();
            }}
          >
            Add Read step
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function WriteFileSheet({ onAdd, onClose, variables }: { onAdd: (s: DraftStep) => void; onClose: () => void; variables: string[] }) {
  // Single full destination path — like a normal "Save As" dialog, no separate dir/file fields.
  const [savePath, setSavePath] = useState("");
  const [format, setFormat] = useState<"txt"|"csv"|"xlsx"|"json">("txt");
  const [writeMode, setWriteMode] = useState<"write"|"append">("write");
  const [sourceVar, setSourceVar] = useState("");
  const [csvMap, setCsvMap] = useState<Record<string,string>>({ column1: "" });
  const [jsonTemplate, setJsonTemplate] = useState('{\n  "name": "{{Name}}",\n  "email": "{{Email}}"\n}');
  const [jsonMap, setJsonMap] = useState<Record<string,string>>({ key1: "" });
  const [preview, setPreview] = useState("");
  const dirPath = useMemo(() => { const i = Math.max(savePath.lastIndexOf("/"), savePath.lastIndexOf("\\")); return i >= 0 ? savePath.slice(0, i) : ""; }, [savePath]);
  const fileName = useMemo(() => { const base = savePath.split(/[/\\]/).pop() ?? ""; return base.replace(/\.\w+$/, ""); }, [savePath]);
  // simple preview: substitute {{var}} with dummy values
  const previewText = useMemo(() => {
    if (format === "json" && jsonTemplate) {
      let out = jsonTemplate;
      variables.forEach((v) => { out = out.split(`{{${v}}}`).join(`__${v}__`); });
      // also catch map vars
      Object.values(jsonMap).forEach((v) => { if (v) out = out.split(`{{${v}}}`).join(`__${v}__`); });
      return out;
    }
    if (format === "txt") {
      return sourceVar ? `{{${sourceVar}}} → will be written as text to ${fileName || "file"}.${format}` : "Pick a variable to write";
    }
    if (format === "csv" || format === "xlsx") {
      const cols = Object.keys(csvMap);
      const vars = Object.values(csvMap);
      return `CSV columns: ${cols.join(", ")} → variables: ${vars.map(v=> v?`{{${v}}}`:"_").join(", ")}`;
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
    if (ext && ["txt", "csv", "xlsx", "json"].includes(ext)) setFormat(ext as "txt" | "csv" | "xlsx" | "json");
    toast("success", `Save to: ${picked}`);
  };
  const changeFormat = (f: "txt" | "csv" | "xlsx" | "json") => {
    setFormat(f);
    // Keep the path's extension in sync, like choosing a type in a Save dialog.
    if (savePath) setSavePath((p) => p.replace(/\.\w+$/, "") + `.${f}`);
  };
  return (
    <Modal open onClose={onClose} title="Write — save variables to file">
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <p className="text-xs text-muted">Choose where to save the file (same as Save As), then map variables to columns/keys. Preview shows the expanded content.</p>
        <div className="flex gap-2">
          <Input placeholder="Save to — e.g. C:\Users\you\Documents\report.xlsx" value={savePath} onChange={(e) => setSavePath(e.target.value)} className="flex-1" />
          <Button variant="secondary" size="sm" onClick={() => void handleDirPick()}>Choose location…</Button>
        </div>
        <div className="flex gap-2">
          <select value={writeMode} onChange={(e) => setWriteMode(e.target.value as typeof writeMode)} className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            <option value="write">Write (override)</option><option value="append">Append to existing</option>
          </select>
          <select value={format} onChange={(e) => changeFormat(e.target.value as typeof format)} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            <option value="txt">Text (.txt)</option><option value="csv">CSV (.csv)</option><option value="xlsx">Excel (.xlsx)</option><option value="json">JSON (.json)</option>
          </select>
          {format === "txt" ? <div className="flex-1"><VariableSelect value={sourceVar} onChange={setSourceVar} variables={variables} placeholder="Variable to write" /></div> : null}
        </div>
        {format === "txt" && sourceVar ? <p className="text-[11px] text-faint">Will {writeMode} <code className="rounded bg-surface2 px-1">{"{{"}{sourceVar}{"}}"}</code> to {savePath || "chosen location"}</p> : null}
        {!savePath.trim() ? <p className="text-xs text-amber-600">Pick a location first — click "Choose location…" to open the normal save dialog.</p> : null}
        {(format === "csv" || format === "xlsx") ? (
          <div className="space-y-2">
            <p className="text-xs font-medium text-text">Columns → variables</p>
            {Object.entries(csvMap).map(([col, v]) => (
              <div key={col} className="flex gap-2">
                <Input placeholder="Column name" value={col} onChange={(e) => { const nv=e.target.value; setCsvMap((m)=>{ const n={...m}; delete n[col]; n[nv]=v; return n; }); }} className="w-32" />
                <div className="flex-1"><VariableSelect value={v} onChange={(val)=> setCsvMap((m)=>({ ...m, [col]: val }))} variables={variables} placeholder={`Variable for ${col}`} /></div>
                <Button variant="ghost" size="sm" onClick={()=> setCsvMap((m)=>{ const n={...m}; delete n[col]; return n; })}>×</Button>
              </div>
            ))}
            <Button variant="secondary" size="sm" onClick={()=> setCsvMap((m)=>({ ...m, [`column${Object.keys(m).length+1}`]: "" }))}>+ Column</Button>
            <p className="text-[11px] text-faint">Each column header is written as the first row; {writeMode} controls if we add rows or replace file.</p>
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
                <Input placeholder="Key name" value={k} onChange={(e)=>{ const nk=e.target.value; setJsonMap((m)=>{ const n={...m}; delete n[k]; n[nk]=v; return n; });}} className="w-36" />
                <div className="flex-1"><VariableSelect value={v} onChange={(val)=> setJsonMap((m)=>({ ...m, [k]: val }))} variables={variables} placeholder={`Variable for ${k}`} /></div>
                <Button variant="ghost" size="sm" onClick={()=> setJsonMap((m)=>{ const n={...m}; delete n[k]; return n; })}>×</Button>
              </div>
            ))}
            <Button variant="secondary" size="sm" onClick={()=> setJsonMap((m)=>({ ...m, [`key${Object.keys(m).length+1}`]: "" }))}>+ Key</Button>
            <p className="text-xs font-medium text-text">Custom JSON template (with {"{{var}}"} — preview on the right)</p>
            <textarea value={jsonTemplate} onChange={(e)=> setJsonTemplate(e.target.value)} rows={5} className="w-full rounded-xl border border-line bg-surface px-3 py-2 font-mono text-xs" placeholder='{"users":[{"name":"{{Name}}"}]}' />
            <div className="rounded-xl border border-line bg-surface2 p-3"><p className="mb-1 text-xs font-medium text-text">Preview</p><pre className="whitespace-pre-wrap break-words text-[11px] text-muted">{previewText}</pre></div>
          </div>
        ) : null}
        {preview ? <div className="rounded-xl border border-line bg-surface2 p-3"><p className="mb-1 text-xs font-medium text-text">Last preview</p><pre className="whitespace-pre-wrap break-words text-[11px] text-muted">{preview}</pre></div> : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            disabled={!savePath.trim()}
            onClick={() => {
              const fullPath = savePath;
              const meta: Record<string,string> = { path: fullPath, dir: dirPath, fileName, format, writeMode };
              if (format === "txt") meta["variable"] = sourceVar;
              if (format === "csv" || format === "xlsx") meta["columnMap"] = JSON.stringify(csvMap);
              if (format === "json") { meta["jsonMap"] = JSON.stringify(jsonMap); meta["template"] = jsonTemplate; setPreview(previewText); }
              const value = format === "txt" && sourceVar ? `{{${sourceVar}}}` : "";
              onAdd(newStep("write", { value: value || null, variable: sourceVar || Object.values(csvMap).find(Boolean) || Object.values(jsonMap).find(Boolean) || null, label: `Write ${fileName || "file"}.${format}`, meta }));
              toast("success", `Write step → ${fullPath} (${writeMode})`); onClose();
            }}
          >
            Add Write step
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function AiSheet({ onAdd, onClose, variables, varValues, setVarValues }: { onAdd: (s: DraftStep) => void; onClose: () => void; variables: string[]; varValues: Record<string, string>; setVarValues: (m: Record<string, string>) => void }) {
  const [prompt, setPrompt] = useState("");
  const [outputVars, setOutputVars] = useState<string[]>([]);
  const [newVar, setNewVar] = useState("");
  const [provider, setProvider] = useState<string>("");
  const [model, setModel] = useState<string>("");
  const [providers, setProviders] = useState<AdapterStatus[]>([]);
  const [loadingProviders, setLoadingProviders] = useState(false);
  const [inputValues, setInputValues] = useState<Record<string, string>>(varValues);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<null | { output: string; vars: Record<string, string> }>(null);
  const [error, setError] = useState<string | null>(null);
  // token suggestions parsed from prompt (input vars already-known excluded)
  const promptTokens = useMemo(() => {
    const tokens = new Set<string>();
    const re = /\{\{\s*([A-Za-z0-9_]+)\s*\}\}/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(prompt)) !== null) tokens.add(m[1]);
    return Array.from(tokens);
  }, [prompt]);
  const suggestedOutputs = useMemo(() => promptTokens.filter((t) => !variables.includes(t)), [promptTokens, variables]);
  const suggestedInputs = useMemo(() => promptTokens.filter((t) => variables.includes(t)), [promptTokens, variables]);
  useEffect(() => {
    let cancelled = false;
    setLoadingProviders(true);
    fetchProviderStatus().then((list) => { if (!cancelled) setProviders(list); }).catch(()=>{}).finally(()=> { if (!cancelled) setLoadingProviders(false); });
    return () => { cancelled = true; };
  }, []);
  const configured = useMemo(() => providers.filter((p) => p.configured), [providers]);
  const modelsForProvider = useMemo(() => {
    if (!provider) return [];
    const found = providers.find((p) => String(p.providerId) === provider);
    return found?.models ?? [];
  }, [provider, providers]);
  useEffect(() => { if (!provider && configured.length === 1) setProvider(String(configured[0].providerId)); }, [configured, provider]);
  useEffect(() => { if (provider && modelsForProvider.length && !model) setModel(modelsForProvider[0].id); }, [provider, modelsForProvider, model]);
  const addOutputVar = () => {
    const v = newVar.trim().replace(/[^A-Za-z0-9_]/g,"");
    if (!v || outputVars.includes(v)) return;
    setOutputVars((prev) => [...prev, v]); setNewVar("");
  };
  const primaryOutput = outputVars.join(", ");
  const runPreview = async () => {
    if (!prompt.trim()) { toast("error", "Write a prompt first"); return; }
    setRunning(true); setResult(null); setError(null);
    try {
      const res = await aiRun({ prompt, variables: inputValues, provider, model, outputVars: primaryOutput });
      setResult(res);
      // update draft varValues so subsequent previews / steps use them
      if (Object.keys(res.vars).length) setVarValues(res.vars);
    } catch (e) {
      setError(String((e as Error)?.message ?? e).slice(0, 300));
    } finally { setRunning(false); }
  };
  return (
    <Modal open onClose={onClose} title="AI — generate variables">
      <div className="space-y-3 max-h-[70vh] overflow-y-auto pr-1">
        <p className="text-xs text-muted">Type your prompt — use <code className="rounded bg-surface2 px-1">{"{{inputVar}}"}</code> from the recorder and say what to output (e.g. "output as {"{{username}}"}, {"{{password}}"}"). Run it first to see results, then add the step.</p>

        <div className="space-y-1.5">
          <p className="text-xs font-medium text-text">Prompt</p>
          <textarea value={prompt} onChange={(e) => setPrompt(e.target.value)} rows={4} placeholder='e.g. "Generate a username and password, output as {{username}} and {{password}}"' className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm" />
          {suggestedInputs.length ? <p className="text-[11px] text-faint">Inputs from recorder: {suggestedInputs.map((v) => `{{${v}}}`).join("  ")}</p> : null}
          {suggestedOutputs.length ? (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-[11px] text-faint">Output tokens found:</span>
              {suggestedOutputs.map((t) => (
                <button key={t} type="button" onClick={() => { if (!outputVars.includes(t)) setOutputVars((prev) => [...prev, t]); }} className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${outputVars.includes(t) ? "bg-brand-500/20 text-brand-600 dark:text-brand-300" : "bg-surface2 text-muted hover:bg-surface"}`}>{"{{"}{t}{"}}"} {outputVars.includes(t) ? "✓" : "+"}</button>
              ))}
            </div>
          ) : null}
        </div>

        <div className="space-y-1.5">
          <p className="text-xs font-medium text-text">Input variable values (test values for the run)</p>
          {variables.length ? (
            <div className="space-y-1">
              {variables.map((v) => (
                <div key={v} className="flex items-center gap-2">
                  <code className="w-28 shrink-0 truncate rounded bg-surface2 px-2 py-1 text-[11px] text-text">{"{{"}{v}{"}}"}</code>
                  <Input value={inputValues[v] ?? ""} onChange={(e) => setInputValues((prev) => ({ ...prev, [v]: e.target.value }))} placeholder="value" className="flex-1" />
                </div>
              ))}
            </div>
          ) : <p className="text-[11px] text-faint">No recorder variables yet — extract/set one first, or the run will just use the prompt.</p>}
        </div>

        <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
          <p className="text-xs font-medium text-text">Output variables (AI will fill these)</p>
          {outputVars.length ? (
            <span className="inline-flex items-center gap-1.5 rounded-full bg-brand-500/10 px-2.5 py-1 text-xs font-medium text-brand-600 dark:text-brand-300">
              {"{{"}{outputVars.join(", ")}{"}}"}
              <button type="button" onClick={() => setOutputVars([])} className="ml-0.5 rounded-full p-0.5 hover:bg-surface" aria-label="Clear outputs">×</button>
            </span>
          ) : <span className="text-xs text-faint">No outputs yet</span>}
          {outputVars.length > 1 ? (
            <div className="flex flex-wrap gap-1">
              <span className="text-[11px] text-faint">Editing:</span>
              {outputVars.map((v) => (
                <span key={v} className="inline-flex items-center gap-0.5 rounded-full bg-surface px-2 py-0.5 text-[11px] text-muted">
                  <code className="text-text">{v}</code>
                  <button type="button" onClick={()=> setOutputVars((prev)=> prev.filter((x)=> x!==v))} className="rounded-full p-0.5 hover:bg-surface2">×</button>
                </span>
              ))}
            </div>
          ) : null}
          <div className="flex gap-2">
            <Input placeholder="New output var — e.g. states" value={newVar} onChange={(e)=> setNewVar(e.target.value.replace(/[^A-Za-z0-9_]/g,""))} className="flex-1" />
            <Button size="sm" variant="secondary" onClick={addOutputVar} disabled={!newVar.trim()}>Add</Button>
          </div>
          {variables.length ? (
            <select value="" onChange={(e)=> { const v=e.target.value; if (v && !outputVars.includes(v)) setOutputVars((prev)=> [...prev, v]); }} className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm">
              <option value="">Pick existing variable → add as output…</option>
              {variables.map((v)=> <option key={v} value={v}>{`{{${v}}}`}</option>)}
            </select>
          ) : null}
        </div>

        <div className="grid grid-cols-2 gap-2">
          <label className="block text-xs font-medium text-text">Provider
            <select value={provider} onChange={(e)=> { setProvider(e.target.value); setModel(""); }} className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm">
              <option value="">{loadingProviders ? "Loading…" : "Choose provider…"}</option>
              {providers.map((p)=> <option key={String(p.providerId)} value={String(p.providerId)}>{String(p.providerId)}{p.configured ? " ✓" : ""}</option>)}
            </select>
          </label>
          <label className="block text-xs font-medium text-text">Model
            <select value={model} onChange={(e)=> setModel(e.target.value)} className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm" disabled={!provider}>
              <option value="">{modelsForProvider.length ? "Choose model…" : "Pick provider first"}</option>
              {modelsForProvider.map((m)=> <option key={m.id} value={m.id}>{m.id}</option>)}
            </select>
          </label>
        </div>
        {configured.length===0 ? <p className="text-xs text-amber-600">No configured AI — set up a provider under Agents first. Runs fall back to a generated sample so you can still preview.</p> : null}

        <Button variant="secondary" size="sm" onClick={() => void runPreview()} disabled={running || !prompt.trim()} className="w-full">
          {running ? <Loader2 size={12} className="animate-spin" /> : <Sparkles size={12} />} {running ? "Running…" : "Run & preview result"}
        </Button>
        {error ? <p className="rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">{error}</p> : null}
        {result ? (
          <div className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3">
            <p className="text-xs font-medium text-text">Result — click {"{{var}}"} to view value</p>
            <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words rounded-lg bg-surface px-3 py-2 font-mono text-[11px] text-muted">{result.output}</pre>
            {Object.keys(result.vars).length ? (
              <div className="flex flex-wrap gap-1.5">
                {Object.entries(result.vars).map(([k, v]) => (
                  <button key={k} type="button" onClick={() => toast("info", `${k} = ${v}`)} className="rounded-full bg-brand-500/10 px-2 py-1 text-[11px] font-medium text-brand-600 dark:text-brand-300" title={v}>
                    {"{{"}{k}{"}}"} = {v.slice(0, 24)}
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        ) : null}

        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={!prompt.trim() || outputVars.length===0} onClick={() => { const meta: Record<string,string> = {}; if (provider) meta["provider"]=provider; if (model) meta["model"]=model; if (result?.output) meta["preview"] = result.output.slice(0, 200); onAdd(newStep("ai", { value: prompt, variable: primaryOutput, label: `AI → {{${primaryOutput}}}`, meta })); toast("success", `AI step will set {{${primaryOutput}}}`); onClose(); }}>Add AI step</Button>
        </div>
      </div>
    </Modal>
  );
}

function ExportSheet({ onClose, sessionId, pageId, steps }: { onClose: () => void; sessionId: string | null; pageId: string | null; steps: DraftStep[] }) {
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
    if (!hasLive || !selector.trim()) { toast("error", "Pick a selector and make sure the browser is running."); return; }
    setBusy(true);
    try {
      const script = `(() => { const el=document.querySelector(${JSON.stringify(selector)}); if(!el) return JSON.stringify({ok:false}); let v=""; const a=${JSON.stringify(attribute)}; if(a==="text") v=(el.innerText||el.textContent||"").trim(); else if(a==="value") v=el.value||""; else if(a==="href") v=el.href||el.getAttribute("href")||""; else v=el.getAttribute(a)||""; return JSON.stringify({ok:true,value:v}); })()`;
      const res = await runAutomation(sessionId!, { type: "evaluate", pageId: pageId!, script });
      const raw = typeof res.data === "string" ? res.data : JSON.stringify(res.data);
      let parsed: { ok: boolean; value?: string } = { ok: false };
      try { parsed = JSON.parse(raw); } catch { /* fallback */ }
      if (!parsed.ok) { toast("error", "Element not found on the page — check the selector."); return; }
      let content = parsed.value ?? "";
      if (format === "json") content = JSON.stringify([{ value: parsed.value }], null, 2);
      else if (format === "csv") content = `value\n"${(parsed.value ?? "").replace(/"/g, '""')}"\n`;
      const saved = await saveExtractFile({ content, format, filename: filename || "keres-manual" });
      setPreview(content.slice(0, 4000)); toast("success", `Saved to ${saved.path} (${saved.bytes} bytes)`);
    } catch (e) { toast("error", String((e as Error)?.message ?? e).slice(0, 300)); } finally { setBusy(false); }
  };
  const aiExtract = async () => {
    if (!prompt.trim()) { toast("error", "Describe what to extract."); return; }
    if (!hasLive) { toast("error", "Start the browser — AI reads the live page."); return; }
    setBusy(true);
    try {
      const script = `(() => { const t=(document.body.innerText||document.documentElement.innerText||"").slice(0, 12000); return JSON.stringify({text:t, url: location.href, title: document.title}); })()`;
      const res = await runAutomation(sessionId!, { type: "evaluate", pageId: pageId!, script });
      const raw = typeof res.data === "string" ? res.data : JSON.stringify(res.data);
      const snap: { text: string } = { text: "" };
      try { const p = JSON.parse(raw); snap.text = typeof p === "string" ? (JSON.parse(p).text as string) ?? p : (p.text as string) ?? raw; } catch { snap.text = raw; }
      const cleaned = await aiClean({ rawText: snap.text, prompt: prompt.trim(), format });
      setPreview(cleaned.slice(0, 4000));
      const saved = await saveExtractFile({ content: cleaned, format, filename: filename || "keres-ai" });
      toast("success", `AI extract saved to ${saved.path}`);
    } catch (e) { toast("error", String((e as Error)?.message ?? e).slice(0, 350)); } finally { setBusy(false); }
  };
  return (
    <Modal open onClose={onClose} title="Export data">
      <div className="space-y-3">
        <div className="flex gap-2">
          <Button variant={mode === "manual" ? "primary" : "secondary"} size="sm" onClick={() => setMode("manual")}><Copy size={12} /> Manual</Button>
          <Button variant={mode === "ai" ? "primary" : "secondary"} size="sm" onClick={() => setMode("ai")}><Sparkles size={12} /> Ask AI</Button>
          <span className="ml-auto text-[11px] text-faint">{hasLive ? "Live page ✓" : "Start browser for live extract"}</span>
        </div>
        {mode === "manual" ? (
          <>
            <p className="text-xs text-muted">Pick an element on the last page and save its content. Choose a file format — saved under <code className="rounded bg-surface2 px-1">data/extracts</code>.</p>
            <Input placeholder='Selector — e.g. table, .results, #content' value={selector} onChange={(e) => setSelector(e.target.value)} />
            <div className="flex gap-2">
              <select value={attribute} onChange={(e) => setAttribute(e.target.value)} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
                <option value="text">Text</option><option value="value">Value</option><option value="href">Link</option><option value="html">HTML</option>
              </select>
              <select value={format} onChange={(e) => setFormat(e.target.value)} className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm">
                <option value="json">JSON (.json)</option><option value="csv">CSV (.csv)</option><option value="xlsx">Excel (.xlsx)</option><option value="txt">Text (.txt)</option>
              </select>
            </div>
            <Input placeholder='Filename without extension — e.g. products' value={filename} onChange={(e) => setFilename(e.target.value)} />
            <Button variant="primary" onClick={() => void manualExtract()} disabled={busy || !selector.trim()} className="w-full"><Download size={12} /> {busy ? "Saving…" : "Extract & save"}</Button>
          </>
        ) : (
          <>
            <p className="text-xs text-muted">Tell the AI what to get from the last page. It reads the live page, cleans it to your format, and saves it.</p>
            <textarea value={prompt} onChange={(e) => setPrompt(e.target.value)} rows={3} placeholder='E.g. "Get all product names, prices and ratings as a table with columns name, price, rating"' className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm" />
            <div className="flex gap-2">
              <select value={format} onChange={(e) => setFormat(e.target.value)} className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm">
                <option value="json">JSON (.json)</option><option value="csv">CSV (.csv)</option><option value="xlsx">Excel (.xlsx)</option><option value="txt">Text (.txt)</option>
              </select>
              <Input placeholder="Filename — e.g. report" value={filename} onChange={(e) => setFilename(e.target.value)} className="flex-1" />
            </div>
            {steps.length > 0 ? <p className="text-[11px] text-faint">{steps.length} steps recorded — AI will read the page after the last step.</p> : null}
            <Button variant="primary" onClick={() => void aiExtract()} disabled={busy || !prompt.trim()} className="w-full"><Sparkles size={12} /> {busy ? "Asking AI…" : "Ask AI & save"}</Button>
            {!hasLive ? <p className="text-xs text-amber-600">Tip: hit Record and navigate to the page first so there is live content to extract.</p> : null}
          </>
        )}
        {preview ? <div className="rounded-xl border border-line bg-surface2 p-3"><p className="mb-1 text-xs font-medium text-text">Preview</p><pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words text-[11px] text-muted">{preview}</pre></div> : null}
        <div className="flex justify-end"><Button variant="ghost" onClick={onClose}>Close</Button></div>
      </div>
    </Modal>
  );
}
