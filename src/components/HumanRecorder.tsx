import { useCallback, useEffect, useRef, useState } from "react";
import { Clock, Copy, Download, Eye, MousePointer2, Pause, Play, Plus, Save, Sparkles, Square, Trash2, type LucideIcon } from "lucide-react";

import { Button, Card, Input, Modal, toast } from "./ui";
import { runAutomation } from "../services/automation";
import { closePage, createPage, listPages } from "../services/session";
import { aiClean, getCaptureScript, getDrainScript, saveExtractFile } from "../services/humanRecording";
import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import type { HumanCondition, HumanRecording, HumanStep, HumanStepKind } from "../types";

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
  read: "Read page",
  write: "Write file",
};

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
  if ((step.kind === "extract" || step.kind === "read") && step.variable) return `→ {{${step.variable}}} from ${step.selector ?? "page"}`;
  if (step.kind === "ai" && step.variable) return `AI → {{${step.variable}}}: ${(step.value ?? "").slice(0, 60)}`;
  if (step.kind === "write") return `${step.meta["path"] ?? step.value ?? "file"} (${step.meta["format"] ?? "txt"})`;
  if (step.kind === "read" && !step.selector) return `Read whole page → {{${step.variable ?? ""}}}`;
  if (step.kind === "fill" || step.kind === "type") return `${step.selector ?? "field"} = ${step.value ?? ""}`;
  if (step.kind === "click") return step.selector ?? "element";
  if (step.kind === "navigate") return step.url ?? "";
  if (step.kind === "wait") return `${step.value ?? step.meta["ms"] ?? "1500"}ms`;
  if (step.kind === "if" && step.condition) return `If ${step.condition.expected} (${step.condition.operator})`;
  if (step.kind === "press") return step.key ?? step.value ?? "";
  return step.value ?? step.selector ?? step.url ?? "";
}

const PICKER_ENTER = `(() => { if (window.__keresPickActive) return "already picking"; window.__keresPickActive = true; window.__keresPickResult = null; const style = document.createElement('style'); style.id = '__keres_pick_style'; style.textContent = '*{cursor:crosshair !important} [data-keres-pick-hover]{outline:2px solid #7c3aed !important; outline-offset:2px; background:rgba(124,58,237,0.12) !important}'; document.head.appendChild(style); let last = null; function cssPath(el) { if (!el || el === document.documentElement) return "html"; const parts = []; let cur = el; let depth = 0; while (cur && cur !== document.documentElement && depth < 6) { let sel = cur.tagName.toLowerCase(); if (cur.id) { sel += "#" + CSS.escape(cur.id); parts.unshift(sel); break; } if (cur.classList && cur.classList.length > 0) { const cls = Array.from(cur.classList).slice(0,2).map(c => "."+CSS.escape(c)).join(""); sel += cls; } const parent = cur.parentElement; if (parent) { const siblings = Array.from(parent.children).filter(c => c.tagName === cur.tagName); if (siblings.length > 1) { const idx = siblings.indexOf(cur) + 1; sel += ":nth-of-type(" + idx + ")"; } } parts.unshift(sel); cur = cur.parentElement; depth++; } return parts.join(" > "); } function onMove(e) { const el = document.elementFromPoint(e.clientX, e.clientY); if (!el) return; if (last && last !== el) last.removeAttribute('data-keres-pick-hover'); last = el; el.setAttribute('data-keres-pick-hover','1'); } function cleanup() { document.removeEventListener('mousemove', onMove, true); document.removeEventListener('click', onClick, true); document.removeEventListener('keydown', onKey, true); if (last) last.removeAttribute('data-keres-pick-hover'); const s = document.getElementById('__keres_pick_style'); if (s) s.remove(); window.__keresPickActive = false; } function onClick(e) { e.preventDefault(); e.stopPropagation(); e.stopImmediatePropagation(); const el = document.elementFromPoint(e.clientX, e.clientY) || e.target; const selector = cssPath(el); const text = (el.innerText || el.textContent || "").trim().slice(0,300); const tag = el.tagName.toLowerCase(); const href = el.tagName === "A" ? (el.href || el.getAttribute("href") || null) : null; const anchor = el.closest ? el.closest('a[href]') : null; const finalHref = href || (anchor ? (anchor.href || anchor.getAttribute("href") || null) : null); window.__keresPickResult = { selector, tag, text, role: el.getAttribute("role"), name: el.getAttribute("aria-label") || el.getAttribute("name"), href: finalHref, pageUrl: location.href, pickedAt: Date.now() }; cleanup(); } function onKey(e) { if (e.key === "Escape") { window.__keresPickResult = { cancelled: true }; cleanup(); } } document.addEventListener('mousemove', onMove, true); document.addEventListener('click', onClick, true); document.addEventListener('keydown', onKey, true); return "picking"; })()`;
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
  const [name, setName] = useState("");
  const [steps, setSteps] = useState<DraftStep[]>([]);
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
  // Active page mirrored from props so Add → tab actions can update it live
  const [activePageId, setActivePageId] = useState<string | null>(pageId);
  useEffect(() => {
    setActivePageId(pageId);
  }, [pageId]);

  const saveStore = useHumanRecordingStore((s) => s.save);

  const canSave = name.trim().length > 0 && steps.length > 0;

  const addStep = useCallback((step: DraftStep) => {
    setSteps((prev) => [...prev, step]);
  }, []);

  const removeStep = useCallback((seq: number) => {
    setSteps((prev) => prev.filter((s) => s.seq !== seq));
  }, []);

  const injectCapture = useCallback(async () => {
    if (!sessionId || !activePageId) return;
    try {
      const script = await getCaptureScript();
      await runAutomation(sessionId, { type: "evaluate", pageId: activePageId, script });
    } catch {
      // Ignore — page may not be ready yet
    }
  }, [sessionId, activePageId]);

  const drainEvents = useCallback(async () => {
    if (!sessionId || !activePageId || isPaused) return;
    try {
      const script = await getDrainScript();
      const res = await runAutomation(sessionId, { type: "evaluate", pageId: activePageId, script });
      const raw = (res.data as string) ?? "[]";
      const text = typeof raw === "string" ? raw : JSON.stringify(raw);
      let events: Array<Record<string, unknown>> = [];
      try {
        const parsed = JSON.parse(text);
        events = Array.isArray(parsed) ? parsed : [];
      } catch {
        return;
      }
      // Dedup dynamic href navigations that are just anchor clicks with fixed URLs
      let lastClickHref: string | null = null;
      let lastClickTs: number | null = null;
      for (const ev of events) {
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

        // Track href clicks to suppress following static navigate
        if (kind === "click" && href) {
          lastClickHref = href;
          lastClickTs = ts;
        }

        if (kind === "navigate" && url) {
          // If this navigate came right after a click on same href, keep only the click (dynamic)
          if (lastClickHref && lastClickTs != null && Math.abs(ts - lastClickTs) < 1500) {
            const norm = (u: string) => u.split("#")[0].split("?")[0];
            if (norm(url) === norm(lastClickHref) || url === lastClickHref) {
              continue;
            }
          }
        }

        let step: DraftStep | null = null;
        if (kind === "click") step = newStep("click", { selector, tag, role, text: textVal, pageUrl, meta: href ? { href } : {} });
        else if (kind === "doubleClick") step = newStep("doubleClick", { selector, tag, role, text: textVal, pageUrl });
        else if (kind === "fill") step = newStep("fill", { selector, tag, role, text: textVal, value, pageUrl });
        else if (kind === "select") step = newStep("select", { selector, tag, value, pageUrl });
        else if (kind === "press") step = newStep("press", { selector, tag, key, pageUrl, value: key });
        else if (kind === "scroll") step = newStep("scroll", { value, pageUrl });
        else if (kind === "navigate" && url) step = newStep("navigate", { url, pageUrl: url });
        if (step) setSteps((prev) => [...prev, step]);
      }
    } catch {
      // Poll failures are non-fatal
    }
  }, [sessionId, activePageId, isPaused]);

  useEffect(() => {
    if (!isRecording || isPaused) {
      if (pollRef.current) window.clearInterval(pollRef.current);
      pollRef.current = null;
      return;
    }
    void injectCapture();
    pollRef.current = window.setInterval(() => void drainEvents(), 700);
    return () => {
      if (pollRef.current) window.clearInterval(pollRef.current);
    };
  }, [isRecording, isPaused, injectCapture, drainEvents]);

  const handleSave = async () => {
    if (!canSave) return;
    const now = Date.now();
    const recording: HumanRecording = {
      schemaVersion: 1,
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
      toast("success", `Saved "${saved.name}" â€” ${saved.steps.length} steps.`);
      onSaved();
    } else {
      toast("error", useHumanRecordingStore.getState().error ?? "Could not save recording");
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-2">
        <div className="flex items-center gap-2 rounded-full border border-line bg-surface px-3 py-1.5">
          <span className={`h-2.5 w-2.5 rounded-full ${isRecording && !isPaused ? "animate-pulse bg-danger" : "bg-faint"}`} />
          <span className="text-xs font-medium text-text">
            {isRecording ? (isPaused ? "Paused" : "Recording") : "Ready"}
          </span>
          <span className="text-xs text-faint">{steps.length} steps</span>
        </div>
        <div className="ml-auto flex items-center gap-1.5">
          {!isRecording ? (
            <Button
              size="sm"
              variant="primary"
              onClick={() => setIsRecording(true)}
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
                {isPaused ? <Play size={12} /> : <Pause size={12} />}
                {isPaused ? "Resume" : "Pause"}
              </Button>
              <Button size="sm" variant="secondary" onClick={() => setIsRecording(false)} data-testid="human-record-stop">
                <Square size={12} /> Stop
              </Button>
            </>
          )}
          <Button size="sm" variant="ghost" onClick={onClose}>
            Close
          </Button>
        </div>
      </div>

      {!sessionId || !pageId ? (
        <p className="rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-800 dark:bg-amber-950/30 dark:text-amber-200">
          Start the browser for this profile first â€” recording captures real clicks and typing in the live page.
        </p>
      ) : null}

      <div className="flex items-center gap-2">
        <Input
          placeholder="Recording name â€” e.g. Check inbox and save email"
          value={name}
          onChange={(e) => setName(e.target.value)}
          className="flex-1"
          data-testid="human-record-name"
        />
        <Button size="sm" variant="primary" onClick={() => void handleSave()} disabled={!canSave} data-testid="human-record-save">
          <Save size={12} /> Save
        </Button>
      </div>

      <Card>
        <div className="flex items-center justify-between border-b border-line px-4 py-3">
          <h3 className="text-sm font-medium text-text">Steps</h3>
          <div className="flex flex-wrap items-center gap-1">
            <Button size="sm" variant="secondary" onClick={() => setShowExtract(true)} data-testid="human-add-extract">
              <Copy size={12} /> Pick & save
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
              Hit Record and use the browser normally â€” clicks, typing, and navigation are captured automatically. Or add an Extract to save text as a variable like {"{{Email}}"}.
            </p>
          </div>
        ) : (
          <ul className="divide-y divide-line">
            {steps.map((step, idx) => {
              const Icon = KIND_ICON[step.kind] ?? Eye;
              return (
                <li key={step.seq} className="flex items-start gap-3 px-4 py-2.5">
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
                          {"{{"}{step.variable}{"}}"}
                        </span>
                      ) : null}
                    </p>
                    <p className="mt-0.5 truncate font-mono text-[11px] text-muted" title={toDisplayValue(step)}>
                      {toDisplayValue(step)}
                    </p>
                    {step.kind === "extract" ? (
                      <p className="mt-0.5 text-[11px] text-faint">Use {"{{"} {step.variable} {"}}"} in later fills or navigations</p>
                    ) : null}
                  </div>
                  <button
                    type="button"
                    onClick={() => removeStep(step.seq)}
                    className="rounded-lg p-1 text-faint hover:bg-surface2 hover:text-danger"
                    aria-label="Remove step"
                  >
                    <Trash2 size={13} />
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </Card>

      <p className="text-xs text-faint">
        Tip: Hit <strong>Record</strong> and use the browser — clicks are captured. For anything manual, click <strong>Pick on page</strong> (no selectors to type) and save as {"{{Name}}"} to reuse. AI can generate fresh <code className="rounded bg-surface2 px-1">{"{{username}}"}</code>/<code className="rounded bg-surface2 px-1">{"{{password}}"}</code> and talk to the recorder via variables.
      </p>

      {showAdd ? (
        <AddStepSheet
          onAdd={addStep}
          onClose={() => setShowAdd(false)}
          sessionId={sessionId}
          pageId={activePageId}
          onPageIdChange={setActivePageId}
        />
      ) : null}
      {showExtract ? (
        <ExtractSheet onAdd={addStep} onClose={() => setShowExtract(false)} sessionId={sessionId} pageId={activePageId} />
      ) : null}
      {showRead ? (
        <ReadSheet onAdd={addStep} onClose={() => setShowRead(false)} sessionId={sessionId} pageId={activePageId} steps={steps} />
      ) : null}
      {showWrite ? (
        <WriteSheet onAdd={addStep} onClose={() => setShowWrite(false)} steps={steps} />
      ) : null}
      {showAi ? (
        <AiSheet onAdd={addStep} onClose={() => setShowAi(false)} steps={steps} />
      ) : null}
      {showLogic ? <LogicSheet onAdd={addStep} onClose={() => setShowLogic(false)} sessionId={sessionId} pageId={activePageId} /> : null}
      {showExport ? (
        <ExportSheet
          onClose={() => setShowExport(false)}
          sessionId={sessionId}
          pageId={activePageId}
          steps={steps}
        />
      ) : null}
    </div>
  );
}

function AddStepSheet({
  onAdd,
  onClose,
  sessionId,
  pageId,
  onPageIdChange,
}: {
  onAdd: (s: DraftStep) => void;
  onClose: () => void;
  sessionId: string | null;
  pageId: string | null;
  onPageIdChange: (id: string | null) => void;
}) {
  const pickerKinds: HumanStepKind[] = ["click", "doubleClick", "fill", "type", "press", "select", "scroll", "hover", "navigate", "tabOpen", "tabSwitch", "tabClose", "wait", "clipboardCopy", "clipboardPaste", "upload", "screenshot"];
  const [kind, setKind] = useState<HumanStepKind>("click");
  const [url, setUrl] = useState("");
  const [value, setValue] = useState("");
  const [key, setKey] = useState("");
  const [tag, setTag] = useState("");
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const [busy, setBusy] = useState(false);

  const isTabKind = kind === "tabOpen" || kind === "tabSwitch" || kind === "tabClose";
  const needsPick = ["click", "doubleClick", "hover", "fill", "type", "select"].includes(kind);
  const canLive = Boolean(sessionId);

  const handlePick = async () => {
    if (!sessionId || !pageId) { toast("error", "Start the browser to pick"); return; }
    setPicking(true);
    const r = await pickOnPage(sessionId, pageId);
    setPicking(false);
    if (r) { setPick(r); toast("success", `Picked ${r.tag} — "${r.text.slice(0, 40)}"`); }
    else toast("error", "Pick cancelled");
  };

  return (
    <Modal open onClose={onClose} title="Add step">
      <div className="space-y-3">
        <label className="block text-xs font-medium text-text">
          What to do
          <select
            value={kind}
            onChange={(e) => { setKind(e.target.value as HumanStepKind); setPick(null); }}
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
            <p className="text-xs font-medium text-text">Pick what to {kind === "click" ? "click" : kind === "fill" ? "fill" : kind} on the page</p>
            {!pick ? (
              <Button variant="primary" size="sm" onClick={() => void handlePick()} disabled={picking || !canLive} className="w-full">
                <MousePointer2 size={12} /> {picking ? "Move mouse & click on page…" : "Pick on page — hover then click"}
              </Button>
            ) : (
              <div className="rounded-lg border border-line bg-surface px-3 py-2">
                <p className="text-xs font-medium text-text">{pick.tag} — "{pick.text.slice(0, 60)}"</p>
                <p className="truncate font-mono text-[11px] text-muted">{pick.selector}</p>
                <div className="mt-2 flex gap-2">
                  <Button variant="secondary" size="sm" onClick={() => void handlePick()} disabled={picking}>Pick again</Button>
                  <Button variant="ghost" size="sm" onClick={() => setPick(null)}>Clear</Button>
                </div>
              </div>
            )}
            <p className="text-[11px] text-faint">No selectors to type — just click the element in the live browser.</p>
          </div>
        ) : null}

        {kind === "navigate" ? (
          <Input placeholder="https://example.com  (supports {{var}})" value={url} onChange={(e) => setUrl(e.target.value)} />
        ) : null}
        {kind === "tabOpen" ? (
          <>
            <Input placeholder="https://example.com  (new tab URL)" value={url} onChange={(e) => setUrl(e.target.value)} />
            <Input placeholder='Tag name — e.g. inbox (used for Switch/Close)' value={tag} onChange={(e) => setTag(e.target.value)} />
            {canLive ? <p className="text-[11px] text-faint">Will open a new tab in the live browser immediately.</p> : <p className="text-[11px] text-amber-600">Start the browser to open live.</p>}
          </>
        ) : null}
        {kind === "tabSwitch" ? (
          <>
            <Input placeholder='Tag or URL hint — e.g. inbox or example.com' value={value} onChange={(e) => setValue(e.target.value)} />
            {canLive ? <p className="text-[11px] text-faint">Switches to the live tab whose URL contains the hint.</p> : null}
          </>
        ) : null}
        {kind === "tabClose" ? (
          <>
            <Input placeholder='Tag or URL hint of tab to close — e.g. inbox' value={value} onChange={(e) => setValue(e.target.value)} />
            {canLive ? <p className="text-[11px] text-faint">Closes the live tab and moves to the next one.</p> : null}
          </>
        ) : null}

        {kind === "fill" || kind === "type" || kind === "select" ? (
          <Input placeholder="Value — use {{Username}} to insert a variable" value={value} onChange={(e) => setValue(e.target.value)} />
        ) : null}
        {kind === "press" ? <Input placeholder="Key — e.g. Enter, Tab, Ctrl+V" value={key} onChange={(e) => setKey(e.target.value)} /> : null}
        {kind === "wait" ? <Input placeholder="Milliseconds — e.g. 2000" value={value} onChange={(e) => setValue(e.target.value)} /> : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose} disabled={busy}>Cancel</Button>
          <Button
            variant="primary"
            disabled={
              busy ||
              (kind === "navigate" && !url.trim()) ||
              (kind === "tabOpen" && !url.trim()) ||
              (kind === "tabSwitch" && !value.trim()) ||
              (needsPick && !pick)
            }
            onClick={async () => {
              setBusy(true);
              try {
                // Live mirror for tab + navigate kinds before recording the step
                if (canLive && sessionId) {
                  if (kind === "tabOpen") {
                    try {
                      const newPage = await createPage(sessionId);
                      if (url.trim()) {
                        await runAutomation(sessionId, { type: "navigate", pageId: newPage.pageId, url: url.trim() });
                      }
                      onPageIdChange(newPage.pageId);
                    } catch (e) {
                      toast("error", `Tab open live failed: ${String((e as Error)?.message ?? e).slice(0, 200)}`);
                    }
                  } else if (kind === "tabSwitch") {
                    try {
                      const pages = await listPages(sessionId);
                      const hint = value.trim().toLowerCase();
                      const found = pages.find((p) => p.url.toLowerCase().includes(hint) || p.pageId.includes(hint)) ?? pages[0];
                      if (found) onPageIdChange(found.pageId);
                    } catch {
                      // ignore
                    }
                  } else if (kind === "tabClose") {
                    try {
                      if (pageId) await closePage(sessionId, pageId);
                      const pages = await listPages(sessionId);
                      onPageIdChange(pages[0]?.pageId ?? null);
                    } catch {
                      // ignore
                    }
                  } else if (kind === "navigate" && pageId && url.trim()) {
                    try {
                      await runAutomation(sessionId, { type: "navigate", pageId, url: url.trim() });
                    } catch (e) {
                      toast("error", `Navigate live failed: ${String((e as Error)?.message ?? e).slice(0, 160)}`);
                    }
                  }
                }

                const step = newStep(kind, {
                  selector: pick?.selector || null,
                  url: url || null,
                  value: kind === "press" ? key || value || null : (kind === "tabOpen" ? tag || value || null : value || null),
                  key: key || null,
                  variable: null,
                  tag: pick?.tag || null,
                  text: pick?.text || null,
                  name: pick?.name || null,
                  meta: kind === "tabOpen" && tag ? { tag } : pick?.href ? { href: pick.href } : {},
                });
                onAdd(step);
                toast("success", canLive && isTabKind ? `${KIND_LABEL[kind]} added and mirrored live in browser.` : `${KIND_LABEL[kind]} step added.`);
              } finally {
                setBusy(false);
                onClose();
              }
            }}
          >
            {busy ? "Adding…" : "Add step"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function ExtractSheet({ onAdd, onClose, sessionId, pageId }: { onAdd: (s: DraftStep) => void; onClose: () => void; sessionId: string | null; pageId: string | null }) {
  const [variable, setVariable] = useState("");
  const [attribute, setAttribute] = useState("text");
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const canPick = Boolean(sessionId && pageId);
  const handlePick = async () => {
    if (!sessionId || !pageId) { toast("error", "Start the browser to pick"); return; }
    setPicking(true);
    const r = await pickOnPage(sessionId, pageId);
    setPicking(false);
    if (r) { setPick(r); toast("success", `Picked ${r.tag}`); }
  };
  return (
    <Modal open onClose={onClose} title="Pick & save as variable">
      <div className="space-y-3">
        <p className="text-xs text-muted">
          Click <strong>Pick on page</strong>, hover the element and click — we grab it for you. No code. Later steps can use <code className="rounded bg-surface2 px-1">{"{{"}{variable || "Name"}{"}}"}</code>.
        </p>
        {!pick ? (
          <Button variant="primary" size="sm" onClick={() => void handlePick()} disabled={picking || !canPick} className="w-full">
            <MousePointer2 size={12} /> {picking ? "On page — hover then click…" : "Pick on page"}
          </Button>
        ) : (
          <div className="rounded-xl border border-line bg-surface2/50 p-3">
            <p className="text-xs font-medium text-text">{pick.tag} — "{pick.text.slice(0, 80)}"</p>
            <p className="truncate font-mono text-[11px] text-muted">{pick.selector}</p>
            <div className="mt-2 flex gap-2">
              <Button variant="secondary" size="sm" onClick={() => void handlePick()} disabled={picking}>Pick again</Button>
              <Button variant="ghost" size="sm" onClick={() => setPick(null)}>Clear</Button>
            </div>
          </div>
        )}
        <div className="flex gap-2">
          <Input placeholder='Variable name — e.g. Email, Code' value={variable} onChange={(e) => setVariable(e.target.value)} className="flex-1" />
          <select value={attribute} onChange={(e) => setAttribute(e.target.value)} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            <option value="text">Text</option>
            <option value="value">Value</option>
            <option value="href">Link</option>
          </select>
        </div>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            onClick={() => {
              if (!pick) return;
              onAdd(newStep("extract", { selector: pick.selector, variable, attribute, tag: pick.tag, text: pick.text, name: pick.name, label: `Extract ${variable}` }));
              onClose();
            }}
            disabled={!pick || !variable.trim()}
          >
            Save extract
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function LogicSheet({ onAdd, onClose, sessionId, pageId }: { onAdd: (s: DraftStep) => void; onClose: () => void; sessionId: string | null; pageId: string | null }) {
  const [preset, setPreset] = useState("waitForText");
  const [selector, setSelector] = useState("");
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const [expected, setExpected] = useState("");
  const [timeout, setTimeout] = useState("20000");
  const [operator, setOperator] = useState<HumanCondition["operator"]>("contains");
  const handlePick = async () => {
    if (!sessionId || !pageId) { toast("error", "Start browser to pick"); return; }
    setPicking(true);
    const r = await pickOnPage(sessionId, pageId);
    setPicking(false);
    if (r) { setPick(r); setSelector(r.selector); toast("success", `Picked ${r.tag}`); }
  };

  const apply = () => {
    let condition: HumanCondition;
    if (preset === "waitForText") {
      condition = {
        source: "element",
        selector: selector || null,
        locator: null,
        attribute: "text",
        operator,
        expected,
        timeoutMs: Number(timeout) || 15000,
        elseAction: "continue",
      };
    } else if (preset === "ifExists") {
      condition = {
        source: "element",
        selector: selector || null,
        locator: null,
        attribute: "text",
        operator: "exists",
        expected: "",
        timeoutMs: Number(timeout) || 5000,
        elseAction: "continue",
      };
    } else {
      condition = {
        source: "element",
        selector: selector || null,
        locator: null,
        attribute: "text",
        operator,
        expected,
        timeoutMs: Number(timeout) || 10000,
        elseAction: "continue",
      };
    }
    onAdd(newStep("if", { condition, label: `If ${expected || "element"} ${operator}` }));
    onClose();
  };

  return (
    <Modal open onClose={onClose} title="If â€” smart wait">
      <div className="space-y-3">
        <p className="text-xs text-muted">A simple If that waits for a condition. No code â€” just pick what to check and how long to wait.</p>
        <label className="block text-xs font-medium text-text">
          Preset
          <select value={preset} onChange={(e) => setPreset(e.target.value)} className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            <option value="waitForText">Wait for text to appear</option>
            <option value="ifExists">If element exists</option>
            <option value="custom">Custom check</option>
          </select>
        </label>
        {!pick ? (
          <Button variant="secondary" size="sm" onClick={() => void handlePick()} disabled={picking || !sessionId} className="w-full">
            <MousePointer2 size={12} /> {picking ? "On page — hover then click…" : "Pick element to watch"}
          </Button>
        ) : (
          <div className="rounded-xl border border-line bg-surface2/50 p-3">
            <p className="text-xs font-medium text-text">{pick.tag} — "{pick.text.slice(0, 60)}"</p>
            <p className="truncate font-mono text-[11px] text-muted">{pick.selector}</p>
            <div className="mt-2 flex gap-2">
              <Button variant="secondary" size="sm" onClick={() => void handlePick()} disabled={picking}>Pick again</Button>
              <Button variant="ghost" size="sm" onClick={() => { setPick(null); setSelector(""); }}>Clear</Button>
            </div>
          </div>
        )}
        {pick ? <p className="text-[11px] text-faint">Watching: {pick.selector}</p> : <p className="text-[11px] text-faint">{selector ? `Selected: ${selector}` : "Or pick on the live page — no typing needed."}</p>}
        {preset !== "ifExists" ? (
          <div className="flex gap-2">
            <select value={operator} onChange={(e) => setOperator(e.target.value as HumanCondition["operator"])} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
              <option value="contains">contains</option>
              <option value="equals">equals</option>
              <option value="notContains">does not contain</option>
            </select>
            <Input placeholder='Expected text â€” e.g. Nairaland, Welcome, {{Email}}' value={expected} onChange={(e) => setExpected(e.target.value)} className="flex-1" />
          </div>
        ) : null}
        <Input placeholder="Wait up to (ms) â€” e.g. 20000" value={timeout} onChange={(e) => setTimeout(e.target.value)} />
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={apply} disabled={!selector.trim() || (preset !== "ifExists" && !expected.trim())}>
            Add If
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function ReadSheet({ onAdd, onClose, sessionId, pageId, steps }: { onAdd: (s: DraftStep) => void; onClose: () => void; sessionId: string | null; pageId: string | null; steps: DraftStep[] }) {
  const [mode, setMode] = useState<"whole" | "pick">("pick");
  const [pick, setPick] = useState<PickResult | null>(null);
  const [picking, setPicking] = useState(false);
  const [variable, setVariable] = useState("");
  const existingVars = Array.from(new Set(steps.filter((s) => s.variable).map((s) => s.variable!)));
  const handlePick = async () => {
    if (!sessionId || !pageId) { toast("error", "Start browser to pick"); return; }
    setPicking(true);
    const r = await pickOnPage(sessionId, pageId);
    setPicking(false);
    if (r) setPick(r);
  };
  return (
    <Modal open onClose={onClose} title="Read — page or highlighted area">
      <div className="space-y-3">
        <p className="text-xs text-muted">Read the <strong>whole page</strong> or <strong>pick an area</strong> (just click it) and save as <code className="rounded bg-surface2 px-1">{"{{var}}"}</code> for later steps or AI.</p>
        <div className="flex gap-2">
          <Button variant={mode === "whole" ? "primary" : "secondary"} size="sm" onClick={() => setMode("whole")}>Whole page</Button>
          <Button variant={mode === "pick" ? "primary" : "secondary"} size="sm" onClick={() => setMode("pick")}>Pick area</Button>
        </div>
        {mode === "pick" ? (
          !pick ? (
            <Button variant="primary" size="sm" onClick={() => void handlePick()} disabled={picking || !sessionId} className="w-full">
              <MousePointer2 size={12} /> {picking ? "On page — hover then click…" : "Pick area on page"}
            </Button>
          ) : (
            <div className="rounded-xl border border-line bg-surface2/50 p-3">
              <p className="text-xs font-medium text-text">{pick.tag} — "{pick.text.slice(0, 80)}"</p>
              <p className="truncate font-mono text-[11px] text-muted">{pick.selector}</p>
              <div className="mt-2 flex gap-2">
                <Button variant="secondary" size="sm" onClick={() => void handlePick()} disabled={picking}>Pick again</Button>
                <Button variant="ghost" size="sm" onClick={() => setPick(null)}>Clear</Button>
              </div>
            </div>
          )
        ) : (
          <p className="rounded-lg border border-line bg-surface2 px-3 py-2 text-xs text-muted">Will read the entire visible page text (up to 15k chars) when this step runs.</p>
        )}
        <Input placeholder='Save as variable — e.g. pageContent, productList' value={variable} onChange={(e) => setVariable(e.target.value)} />
        {existingVars.length ? <p className="text-[11px] text-faint">Existing: {existingVars.map((v) => `{{${v}}}`).join("  ")}</p> : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            disabled={!variable.trim() || (mode === "pick" && !pick)}
            onClick={() => {
              const sel = mode === "whole" ? null : pick?.selector ?? null;
              onAdd(newStep("read", { selector: sel, variable, attribute: "text", tag: pick?.tag ?? null, text: pick?.text ?? null, name: pick?.name ?? null, label: `Read → {{${variable}}}`, meta: { scope: mode } }));
              toast("success", `Read step will save as {{${variable}}}`);
              onClose();
            }}
          >
            Add Read step
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function WriteSheet({ onAdd, onClose, steps }: { onAdd: (s: DraftStep) => void; onClose: () => void; steps: DraftStep[] }) {
  const [path, setPath] = useState("");
  const [format, setFormat] = useState("json");
  const [sourceVar, setSourceVar] = useState("");
  const vars = Array.from(new Set(steps.filter((s) => s.variable).map((s) => s.variable!)));
  return (
    <Modal open onClose={onClose} title="Write — save to file">
      <div className="space-y-3">
        <p className="text-xs text-muted">Save a variable (or rendered value) to a file. Choose the output format — saved under <code className="rounded bg-surface2 px-1">data/extracts</code> or temp during replay.</p>
        <Input placeholder='File name / path — e.g. products' value={path} onChange={(e) => setPath(e.target.value)} />
        <div className="flex gap-2">
          <select value={format} onChange={(e) => setFormat(e.target.value)} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            <option value="json">JSON (.json)</option>
            <option value="csv">CSV (.csv)</option>
            <option value="xlsx">Excel (.xlsx)</option>
            <option value="txt">Text (.txt)</option>
          </select>
          <select value={sourceVar} onChange={(e) => setSourceVar(e.target.value)} className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            <option value="">Pick variable…</option>
            {vars.map((v) => <option key={v} value={v}>{`{{${v}}}`}</option>)}
          </select>
        </div>
        <p className="text-[11px] text-faint">Content will be the value of <strong>{sourceVar ? `{{${sourceVar}}}` : "the variable you pick"}</strong> formatted as {format}. Leave source empty only if you will let AI write via prompt.</p>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            disabled={!path.trim() || (!sourceVar && vars.length > 0)}
            onClick={() => {
              const v = sourceVar ? `{{${sourceVar}}}` : "";
              onAdd(newStep("write", { value: v, variable: sourceVar || null, label: `Write ${path}.${format}`, meta: { path, format } }));
              toast("success", `Write step → ${path}.${format} via {{${sourceVar}}}`);
              onClose();
            }}
          >
            Add Write step
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function AiSheet({ onAdd, onClose, steps }: { onAdd: (s: DraftStep) => void; onClose: () => void; steps: DraftStep[] }) {
  const [prompt, setPrompt] = useState("");
  const [outputVar, setOutputVar] = useState("");
  const [provider, setProvider] = useState<string>("");
  const [model, setModel] = useState<string>("");
  // Pull providers lazily — will be empty until Agents page loads, so fallback to manual entry
  const vars = Array.from(new Set(steps.filter((s) => s.variable).map((s) => s.variable!)));
  return (
    <Modal open onClose={onClose} title="AI — generate variable">
      <div className="space-y-3">
        <p className="text-xs text-muted">Intercept any step with AI. The prompt can use recorder variables like <code className="rounded bg-surface2 px-1">{"{{username}}"}</code>. AI's output is stored as <code className="rounded bg-surface2 px-1">{"{{var}}"}</code> so recorder and AI talk both ways.</p>
        {vars.length ? <p className="text-[11px] text-faint">Available: {vars.map((v) => `{{${v}}}`).join("  ")}</p> : <p className="text-[11px] text-faint">Tip: add an Extract/Read first, then let AI fill {"{{username}}"} / {"{{password}}"} with this step.</p>}
        <textarea
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          rows={3}
          placeholder='Prompt — e.g. "Generate a random username (8-12 chars, lowercase) and a strong password (12 chars, mix). Return JSON {\"username\":\"...\",\"password\":\"...\"}." You can use {{pageContent}} from a Read step.'
          className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
        />
        <div className="flex gap-2">
          <Input placeholder='Output variable(s) — e.g. username or username, password' value={outputVar} onChange={(e) => setOutputVar(e.target.value)} className="flex-1" />
        </div>
        <div className="flex gap-2">
          <Input placeholder='Provider — e.g. openai (or leave empty for first configured)' value={provider} onChange={(e) => setProvider(e.target.value)} className="flex-1" />
          <Input placeholder='Model — e.g. gpt-4o-mini' value={model} onChange={(e) => setModel(e.target.value)} className="flex-1" />
        </div>
        <p className="text-[11px] text-faint">If provider/model left empty, the first configured AI is used. Set output to <code className="rounded bg-surface2 px-1">username, password</code> and AI should return JSON — both variables are set at once. Later steps use {"{{username}}"} / {"{{password}}"} normally.</p>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            disabled={!prompt.trim() || !outputVar.trim()}
            onClick={() => {
              const meta: Record<string, string> = {};
              if (provider.trim()) meta["provider"] = provider.trim();
              if (model.trim()) meta["model"] = model.trim();
              onAdd(newStep("ai", { value: prompt, variable: outputVar, label: `AI → {{${outputVar}}}`, meta }));
              toast("success", `AI step will set {{${outputVar}}}`);
              onClose();
            }}
          >
            Add AI step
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
      try { parsed = JSON.parse(raw); } catch { /* fallback */ }
      if (!parsed.ok) {
        toast("error", "Element not found on the page — check the selector.");
        return;
      }
      let content = parsed.value ?? "";
      // Format per chosen file type
      if (format === "json") content = JSON.stringify([{ value: parsed.value }], null, 2);
      else if (format === "csv") content = `value\n"${(parsed.value ?? "").replace(/"/g, '""')}"\n`;
      // txt leaves raw
      const saved = await saveExtractFile({ content, format, filename: filename || "keres-manual" });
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
      // Snapshot via page text
      const script = `(() => { const t=(document.body.innerText||document.documentElement.innerText||"").slice(0, 12000); return JSON.stringify({text:t, url: location.href, title: document.title}); })()`;
      const res = await runAutomation(sessionId!, { type: "evaluate", pageId: pageId!, script });
      const raw = typeof res.data === "string" ? res.data : JSON.stringify(res.data);
      const snap: { text: string } = { text: "" };
      try {
        const p = JSON.parse(raw);
        snap.text = typeof p === "string" ? (JSON.parse(p).text as string) ?? p : (p.text as string) ?? raw;
      } catch { snap.text = raw; }
      const cleaned = await aiClean({ rawText: snap.text, prompt: prompt.trim(), format });
      setPreview(cleaned.slice(0, 4000));
      const saved = await saveExtractFile({ content: cleaned, format, filename: filename || "keres-ai" });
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
          <Button variant={mode === "manual" ? "primary" : "secondary"} size="sm" onClick={() => setMode("manual")}>
            <Copy size={12} /> Manual
          </Button>
          <Button variant={mode === "ai" ? "primary" : "secondary"} size="sm" onClick={() => setMode("ai")}>
            <Sparkles size={12} /> Ask AI
          </Button>
          <span className="ml-auto text-[11px] text-faint">{hasLive ? "Live page ✓" : "Start browser for live extract"}</span>
        </div>

        {mode === "manual" ? (
          <>
            <p className="text-xs text-muted">Pick an element on the last page and save its content. Choose a file format — saved under <code className="rounded bg-surface2 px-1">data/extracts</code>.</p>
            <Input placeholder='Selector — e.g. table, .results, #content' value={selector} onChange={(e) => setSelector(e.target.value)} />
            <div className="flex gap-2">
              <select value={attribute} onChange={(e) => setAttribute(e.target.value)} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
                <option value="text">Text</option>
                <option value="value">Value</option>
                <option value="href">Link</option>
                <option value="html">HTML</option>
              </select>
              <select value={format} onChange={(e) => setFormat(e.target.value)} className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm">
                <option value="json">JSON (.json)</option>
                <option value="csv">CSV (.csv)</option>
                <option value="xlsx">Excel (.xlsx)</option>
                <option value="txt">Text (.txt)</option>
              </select>
            </div>
            <Input placeholder='Filename without extension — e.g. products' value={filename} onChange={(e) => setFilename(e.target.value)} />
            <Button variant="primary" onClick={() => void manualExtract()} disabled={busy || !selector.trim()} className="w-full">
              <Download size={12} /> {busy ? "Saving…" : "Extract & save"}
            </Button>
          </>
        ) : (
          <>
            <p className="text-xs text-muted">Tell the AI what to get from the last page. It reads the live page, cleans it to your format, and saves it.</p>
            <textarea
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
              rows={3}
              placeholder='E.g. "Get all product names, prices and ratings as a table with columns name, price, rating"'
              className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
            />
            <div className="flex gap-2">
              <select value={format} onChange={(e) => setFormat(e.target.value)} className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm">
                <option value="json">JSON (.json)</option>
                <option value="csv">CSV (.csv)</option>
                <option value="xlsx">Excel (.xlsx)</option>
                <option value="txt">Text (.txt)</option>
              </select>
              <Input placeholder="Filename — e.g. report" value={filename} onChange={(e) => setFilename(e.target.value)} className="flex-1" />
            </div>
            {steps.length > 0 ? <p className="text-[11px] text-faint">{steps.length} steps recorded — AI will read the page after the last step.</p> : null}
            <Button variant="primary" onClick={() => void aiExtract()} disabled={busy || !prompt.trim()} className="w-full">
              <Sparkles size={12} /> {busy ? "Asking AI…" : "Ask AI & save"}
            </Button>
            {!hasLive ? <p className="text-xs text-amber-600">Tip: hit Record and navigate to the page first so there is live content to extract.</p> : null}
          </>
        )}

        {preview ? (
          <div className="rounded-xl border border-line bg-surface2 p-3">
            <p className="mb-1 text-xs font-medium text-text">Preview</p>
            <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words text-[11px] text-muted">{preview}</pre>
          </div>
        ) : null}

        <div className="flex justify-end">
          <Button variant="ghost" onClick={onClose}>Close</Button>
        </div>
      </div>
    </Modal>
  );
}
