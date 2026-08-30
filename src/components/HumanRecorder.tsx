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
  if (step.kind === "extract" && step.variable) return `â†’ {{${step.variable}}} from ${step.selector ?? "element"}`;
  if (step.kind === "fill" || step.kind === "type") return `${step.selector ?? "field"} = ${step.value ?? ""}`;
  if (step.kind === "click") return step.selector ?? "element";
  if (step.kind === "navigate") return step.url ?? "";
  if (step.kind === "wait") return `${step.value ?? step.meta["ms"] ?? "1500"}ms`;
  if (step.kind === "if" && step.condition) return `If ${step.condition.expected} (${step.condition.operator})`;
  if (step.kind === "press") return step.key ?? step.value ?? "";
  return step.value ?? step.selector ?? step.url ?? "";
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

        let step: DraftStep | null = null;
        if (kind === "click") step = newStep("click", { selector, tag, role, text: textVal, pageUrl });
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
          <div className="flex items-center gap-1">
            <Button size="sm" variant="secondary" onClick={() => setShowExtract(true)} data-testid="human-add-extract">
              <Copy size={12} /> Extract
            </Button>
            <Button size="sm" variant="secondary" onClick={() => setShowLogic(true)} data-testid="human-add-logic">
              <Eye size={12} /> If
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setShowAdd(true)} data-testid="human-add-step">
              <Plus size={12} /> Add
            </Button>
            <Button size="sm" variant="primary" onClick={() => setShowExport(true)} data-testid="human-export-data">
              <Download size={12} /> Export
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
        Tip: highlight text on the page and click <strong>+ Extract</strong> â€” save it as {"{{Name}}"} then use it in a Fill step as {"{{Name}}"} to replay with fresh data. Keyboard (Enter, Tab, Ctrl+V) and clipboard are captured automatically.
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
        <ExtractSheet onAdd={addStep} onClose={() => setShowExtract(false)} />
      ) : null}
      {showLogic ? <LogicSheet onAdd={addStep} onClose={() => setShowLogic(false)} /> : null}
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
  const [kind, setKind] = useState<HumanStepKind>("navigate");
  const [url, setUrl] = useState("");
  const [selector, setSelector] = useState("");
  const [value, setValue] = useState("");
  const [key, setKey] = useState("");
  const [tag, setTag] = useState("");
  const [busy, setBusy] = useState(false);

  const isTabKind = kind === "tabOpen" || kind === "tabSwitch" || kind === "tabClose";
  const canLive = Boolean(sessionId);

  return (
    <Modal open onClose={onClose} title="Add step">
      <div className="space-y-3">
        <label className="block text-xs font-medium text-text">
          Kind
          <select
            value={kind}
            onChange={(e) => setKind(e.target.value as HumanStepKind)}
            className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          >
            {(Object.keys(KIND_LABEL) as HumanStepKind[]).map((k) => (
              <option key={k} value={k}>
                {KIND_LABEL[k]}
              </option>
            ))}
          </select>
        </label>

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

        {kind !== "navigate" && kind !== "wait" && kind !== "if" && kind !== "extract" && !isTabKind ? (
          <Input placeholder='CSS selector — e.g. #email or [data-testid="submit"]' value={selector} onChange={(e) => setSelector(e.target.value)} />
        ) : null}
        {kind === "fill" || kind === "type" || kind === "select" ? (
          <Input placeholder="Value — use {{Email}} to insert a saved extract" value={value} onChange={(e) => setValue(e.target.value)} />
        ) : null}
        {kind === "press" ? <Input placeholder="Key — e.g. Enter, Tab, Ctrl+V" value={key} onChange={(e) => setKey(e.target.value)} /> : null}
        {kind === "wait" ? <Input placeholder="Milliseconds — e.g. 2000" value={value} onChange={(e) => setValue(e.target.value)} /> : null}
        {kind === "extract" ? (
          <>
            <Input placeholder='Selector to read — e.g. #email' value={selector} onChange={(e) => setSelector(e.target.value)} />
            <Input placeholder='Variable name — e.g. Email' value={value} onChange={(e) => setValue(e.target.value)} />
          </>
        ) : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose} disabled={busy}>Cancel</Button>
          <Button
            variant="primary"
            disabled={
              busy ||
              (kind === "navigate" && !url.trim()) ||
              (kind === "tabOpen" && !url.trim()) ||
              (kind === "tabSwitch" && !value.trim()) ||
              (kind === "extract" && (!selector.trim() || !value.trim())) ||
              ((kind === "click" || kind === "fill") && !selector.trim())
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
                  selector: selector || null,
                  url: url || null,
                  value: kind === "press" ? key || value || null : (kind === "tabOpen" ? tag || value || null : value || null),
                  key: key || null,
                  variable: kind === "extract" ? value || null : null,
                  meta: kind === "tabOpen" && tag ? { tag } : {},
                });
                // For tabOpen keep tag in meta + value for replay hints
                if (kind === "tabOpen" && tag) {
                  step.meta = { tag };
                }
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

function ExtractSheet({ onAdd, onClose }: { onAdd: (s: DraftStep) => void; onClose: () => void }) {
  const [selector, setSelector] = useState("");
  const [variable, setVariable] = useState("");
  const [attribute, setAttribute] = useState("text");

  return (
    <Modal open onClose={onClose} title="Save text as variable">
      <div className="space-y-3">
        <p className="text-xs text-muted">
          Pick an element on the page and save its text. Later steps can use <code className="rounded bg-surface2 px-1">{"{{"}{variable || "Name"}{"}}"}</code> to replay with the fresh value.
        </p>
        <Input placeholder='Selector â€” e.g. #email, .inbox-row, [data-testid="code"]' value={selector} onChange={(e) => setSelector(e.target.value)} />
        <div className="flex gap-2">
          <Input placeholder='Variable name â€” e.g. Email, Code, Link' value={variable} onChange={(e) => setVariable(e.target.value)} className="flex-1" />
          <select value={attribute} onChange={(e) => setAttribute(e.target.value)} className="rounded-xl border border-line bg-surface px-3 py-2 text-sm">
            <option value="text">Text</option>
            <option value="value">Value</option>
            <option value="href">Link (href)</option>
          </select>
        </div>
        <p className="text-xs text-faint">Tip: highlight the text on the page first â€” then click <strong>PrintScreen</strong> (or Extract button) to auto-fill the selector.</p>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            onClick={() => {
              onAdd(newStep("extract", { selector, variable, attribute, label: `Extract ${variable}` }));
              onClose();
            }}
            disabled={!selector.trim() || !variable.trim()}
          >
            Save extract
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function LogicSheet({ onAdd, onClose }: { onAdd: (s: DraftStep) => void; onClose: () => void }) {
  const [preset, setPreset] = useState("waitForText");
  const [selector, setSelector] = useState("");
  const [expected, setExpected] = useState("");
  const [timeout, setTimeout] = useState("20000");
  const [operator, setOperator] = useState<HumanCondition["operator"]>("contains");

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
        <Input placeholder='Element selector â€” e.g. .inbox, #status' value={selector} onChange={(e) => setSelector(e.target.value)} />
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
