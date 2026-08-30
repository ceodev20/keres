import { useCallback, useEffect, useRef, useState } from "react";
import { Clock, Copy, Eye, MousePointer2, Pause, Play, Plus, Save, Square, Trash2, type LucideIcon } from "lucide-react";

import { Button, Card, Input, Modal, toast } from "./ui";
import { runAutomation } from "../services/automation";
import { getCaptureScript, getDrainScript } from "../services/humanRecording";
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
  const pollRef = useRef<number | null>(null);

  const saveStore = useHumanRecordingStore((s) => s.save);

  const canSave = name.trim().length > 0 && steps.length > 0;

  const addStep = useCallback((step: DraftStep) => {
    setSteps((prev) => [...prev, step]);
  }, []);

  const removeStep = useCallback((seq: number) => {
    setSteps((prev) => prev.filter((s) => s.seq !== seq));
  }, []);

  const injectCapture = useCallback(async () => {
    if (!sessionId || !pageId) return;
    try {
      const script = await getCaptureScript();
      await runAutomation(sessionId, { type: "evaluate", pageId, script });
    } catch {
      // Ignore â€” page may not be ready yet
    }
  }, [sessionId, pageId]);

  const drainEvents = useCallback(async () => {
    if (!sessionId || !pageId || isPaused) return;
    try {
      const script = await getDrainScript();
      const res = await runAutomation(sessionId, { type: "evaluate", pageId, script });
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
  }, [sessionId, pageId, isPaused]);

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
          profileId={profileId}
        />
      ) : null}
      {showExtract ? (
        <ExtractSheet onAdd={addStep} onClose={() => setShowExtract(false)} />
      ) : null}
      {showLogic ? <LogicSheet onAdd={addStep} onClose={() => setShowLogic(false)} /> : null}
    </div>
  );
}

function AddStepSheet({ onAdd, onClose }: { onAdd: (s: DraftStep) => void; onClose: () => void; profileId: string }) {
  const [kind, setKind] = useState<HumanStepKind>("navigate");
  const [url, setUrl] = useState("");
  const [selector, setSelector] = useState("");
  const [value, setValue] = useState("");
  const [key, setKey] = useState("");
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
        {kind === "navigate" || kind === "tabOpen" ? (
          <Input placeholder="https://example.com  (supports {{var}})" value={url} onChange={(e) => setUrl(e.target.value)} />
        ) : null}
        {kind !== "navigate" && kind !== "wait" && kind !== "if" && kind !== "extract" ? (
          <Input placeholder='CSS selector â€” e.g. #email or [data-testid="submit"]' value={selector} onChange={(e) => setSelector(e.target.value)} />
        ) : null}
        {kind === "fill" || kind === "type" || kind === "select" ? (
          <Input placeholder='Value â€” use {{Email}} to insert a saved extract' value={value} onChange={(e) => setValue(e.target.value)} />
        ) : null}
        {kind === "press" ? <Input placeholder="Key â€” e.g. Enter, Tab, Ctrl+V" value={key} onChange={(e) => setKey(e.target.value)} /> : null}
        {kind === "wait" ? <Input placeholder="Milliseconds â€” e.g. 2000" value={value} onChange={(e) => setValue(e.target.value)} /> : null}
        {kind === "extract" ? (
          <>
            <Input placeholder='Selector to read â€” e.g. #email' value={selector} onChange={(e) => setSelector(e.target.value)} />
            <Input placeholder='Variable name â€” e.g. Email' value={value} onChange={(e) => setValue(e.target.value)} />
          </>
        ) : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            onClick={() => {
              const step = newStep(kind, {
                selector: selector || null,
                url: url || null,
                value: kind === "press" ? key || value || null : value || null,
                key: key || null,
                variable: kind === "extract" ? value || null : null,
              });
              onAdd(step);
              onClose();
            }}
            disabled={
              (kind === "navigate" && !url.trim()) ||
              (kind === "extract" && (!selector.trim() || !value.trim())) ||
              ((kind === "click" || kind === "fill") && !selector.trim())
            }
          >
            Add step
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
