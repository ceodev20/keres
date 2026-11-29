import { useMemo, useRef, useState } from "react";
import { Loader2, MousePointer2, Send, Sparkles, Undo2, Wand2 } from "lucide-react";

import { Button, Input, Modal, Textarea, toast } from "./ui";
import { toKeresError } from "../lib/errors";
import type { DraftStep } from "../lib/humanFlow";
import { pickElement } from "../services/pagePicker";
import type { PickedElement } from "../services/pagePicker";
import {
  authorPlan,
  previewSummary,
  previewToSteps,
  previewVariables,
  refinePlan,
  type AuthoringPreview,
  type AuthoringScope,
} from "../services/stepAuthoring";

type Scope = AuthoringScope;
type Preview = AuthoringPreview;

export function StepComposerDialog({
  open,
  onClose,
  profileId,
  sessionId,
  pageId,
  variables,
  varValues,
  nextSeq,
  onAdd,
}: {
  open: boolean;
  onClose: () => void;
  profileId: string | null;
  sessionId: string | null;
  pageId: string | null;
  variables: string[];
  varValues: Record<string, string>;
  nextSeq: number;
  onAdd: (steps: DraftStep[], produced?: Record<string, string>) => void;
}) {
  const [prompt, setPrompt] = useState("");
  const [aiEveryRun, setAiEveryRun] = useState(false);
  const [scope, setScope] = useState<Scope>("page");
  const [selector, setSelector] = useState("");
  const [pickedTarget, setPickedTarget] = useState<PickedElement | null>(null);
  const [pickedLabel, setPickedLabel] = useState("");
  const [picking, setPicking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [refining, setRefining] = useState(false);
  const [refine, setRefine] = useState("");
  const [history, setHistory] = useState<Array<{ role: "user" | "assistant"; text: string }>>([]);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [undoStack, setUndoStack] = useState<
    Array<{
      preview: Preview | null;
      history: Array<{ role: "user" | "assistant"; text: string }>;
    }>
  >([]);
  const addingRef = useRef(false);

  const effectiveScope: Scope = pickedTarget ? "element" : scope;
  const targetLabel = useMemo(() => {
    if (pickedTarget) return pickedLabel || pickedTarget.selector;
    if (scope === "page") return "Whole page";
    if (scope === "element") return selector.trim() || "Pick or describe an element";
    return "No page";
  }, [pickedTarget, pickedLabel, scope, selector]);

  function reset() {
    setPrompt("");
    setAiEveryRun(false);
    setScope("page");
    setSelector("");
    setPickedTarget(null);
    setPickedLabel("");
    setPicking(false);
    setBusy(false);
    setRefining(false);
    setRefine("");
    setHistory([]);
    setError(null);
    setPreview(null);
    setUndoStack([]);
    addingRef.current = false;
  }

  function close() {
    reset();
    onClose();
  }

  async function pick() {
    if (!sessionId || !pageId) {
      setError("Open this profile's browser first, then pick an element.");
      return;
    }
    setPicking(true);
    setError(null);
    try {
      const target = await pickElement(sessionId, pageId);
      if (!target) {
        setError("No element was selected. Try again, or describe the target in the prompt.");
        return;
      }
      setPickedTarget(target);
      setSelector(target.selector);
      setScope("element");
      setPickedLabel(
        target.name
          ? `${target.role ?? target.tag} "${target.name}"`
          : target.text.trim() || target.selector,
      );
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setPicking(false);
    }
  }

  async function generate() {
    const request = prompt.trim();
    if (!request || busy) return;
    setBusy(true);
    setError(null);
    const before = { preview, history };
    setPreview(null);
    setHistory([{ role: "user", text: request }]);
    try {
      const result = await authorPlan({
        prompt: request,
        profileId,
        sessionId,
        pageId,
        variables: varValues,
        scope: effectiveScope,
        target: pickedTarget,
        nextSeq,
        forceJudgment: aiEveryRun,
      });
      setPreview(result);
      setUndoStack((stack) => [...stack, before]);
      setHistory((messages) => [...messages, { role: "assistant", text: previewSummary(result) }]);
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy(false);
    }
  }

  async function applyRefinement() {
    if (!preview || !refine.trim() || refining) return;
    const message = refine.trim();
    setRefining(true);
    setError(null);
    const before = { preview, history };
    setHistory((messages) => [...messages, { role: "user", text: message }]);
    try {
      const result = await refinePlan(
        {
          prompt: prompt.trim(),
          profileId,
          sessionId,
          pageId,
          variables: varValues,
          scope: effectiveScope,
          target: pickedTarget,
          nextSeq,
          forceJudgment: aiEveryRun,
        },
        preview,
        message,
      );
      setPreview(result);
      setUndoStack((stack) => [...stack, before]);
      setRefine("");
      setHistory((messages) => [...messages, { role: "assistant", text: previewSummary(result) }]);
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setRefining(false);
    }
  }

  function undo() {
    if (refining || busy) return;
    const previous = undoStack[undoStack.length - 1];
    if (!previous) return;
    setPreview(previous.preview);
    setHistory(previous.history);
    setError(null);
    setRefine("");
    setUndoStack((stack) => stack.slice(0, -1));
  }

  function add() {
    if (!preview || addingRef.current) return;
    addingRef.current = true;
    onAdd(previewToSteps(preview, prompt, nextSeq), previewVariables(preview));
    toast(
      "success",
      preview.kind === "smart" ? "Added a proved step. It runs free." : "Added the step.",
    );
    close();
  }

  return (
    <Modal open={open} onClose={close} title="Add a step" wide>
      <div className="space-y-4" data-testid="step-composer">
        <p className="text-xs text-muted">
          Describe the outcome. Keres checks the picked element first, then the whole page, then no
          page. It proves what it can and shows judgment before adding.
        </p>
        <Textarea
          value={prompt}
          onChange={(event) => setPrompt(event.target.value)}
          rows={3}
          placeholder={
            'e.g. Wait for the email containing "nairaland", then click its verification link.'
          }
          data-testid="step-composer-prompt"
        />

        <label className="flex items-start gap-2 rounded-lg border border-line bg-surface2/40 px-3 py-2 text-xs text-muted">
          <input
            type="checkbox"
            checked={aiEveryRun}
            onChange={(event) => setAiEveryRun(event.target.checked)}
            className="mt-0.5"
            data-testid="step-composer-ai-every-run"
          />
          <span>
            <span className="font-medium text-text">Use AI on every run</span>
            <span className="block text-[11px] text-faint">
              Off keeps the free proved step. On calls the model each replay and shows its real
              result before adding.
            </span>
          </span>
        </label>

        <div className="space-y-2">
          <p className="text-xs font-medium text-text">Where?</p>
          <div className="flex flex-wrap gap-2" data-testid="step-composer-scope">
            {(
              [
                ["page", "Whole page"],
                ["element", "Pick an element"],
                ["none", "No page"],
              ] as const
            ).map(([value, label]) => (
              <button
                key={value}
                type="button"
                onClick={() => setScope(value)}
                className={`rounded-full border px-3 py-1.5 text-xs font-medium transition-colors ${
                  effectiveScope === value
                    ? "border-brand-500 bg-brand-500/10 text-brand-700 dark:text-brand-300"
                    : "border-line bg-surface text-muted hover:bg-surface2 hover:text-text"
                }`}
                data-testid={`step-composer-scope-${value}`}
              >
                {label}
              </button>
            ))}
          </div>
          {scope === "element" ? (
            <div className="space-y-1.5">
              <div className="flex items-center gap-2">
                <Input
                  value={selector}
                  onChange={(event) => {
                    setSelector(event.target.value);
                    setPickedTarget(null);
                  }}
                  placeholder="CSS selector, or describe the element in the prompt"
                  data-testid="step-composer-selector"
                />
                {sessionId && pageId ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => void pick()}
                    disabled={picking}
                    data-testid="step-composer-pick"
                  >
                    <MousePointer2 size={12} aria-hidden="true" />
                    {picking ? "Picking..." : "Pick"}
                  </Button>
                ) : null}
              </div>
              <p className="flex items-center gap-1 text-[11px] text-muted">
                <MousePointer2 size={11} aria-hidden="true" />
                {pickedLabel ||
                  "If the element is not visible yet, describe its text or role in the prompt."}
              </p>
            </div>
          ) : null}
          <p className="text-[11px] text-faint">Target: {targetLabel}</p>
        </div>

        {variables.length > 0 ? (
          <p className="text-[11px] text-faint">
            Available values: {variables.map((name) => `{{${name}}}`).join(", ")}
          </p>
        ) : null}

        {history.length > 0 ? (
          <div
            className="space-y-1.5 rounded-xl border border-line bg-surface2/40 p-3"
            data-testid="step-composer-chat"
          >
            {history.map((message, index) => (
              <p
                key={`${message.role}-${index}`}
                className={`text-xs ${message.role === "user" ? "font-medium text-text" : "text-muted"}`}
              >
                <span className="text-faint">{message.role === "user" ? "You" : "Keres"}: </span>
                {message.text}
              </p>
            ))}
          </div>
        ) : null}

        {error ? (
          <p
            className="rounded-lg border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger"
            role="alert"
          >
            {error}
          </p>
        ) : null}

        {preview ? (
          <div
            className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3"
            data-testid="step-composer-preview"
          >
            <p className="text-xs font-medium text-text">{previewSummary(preview)}</p>
            {pickedTarget ? (
              <div
                className="space-y-1 rounded-lg border border-line bg-surface p-2"
                data-testid="step-composer-target"
              >
                <p className="text-[10px] font-medium uppercase tracking-wide text-faint">
                  Picked element used
                </p>
                <p className="break-all font-mono text-[10px] text-muted">
                  {pickedTarget.selector}
                </p>
                {pickedTarget.text ? (
                  <p className="max-h-16 overflow-auto text-[11px] text-text">
                    {pickedTarget.text}
                  </p>
                ) : null}
              </div>
            ) : null}
            {preview.kind === "plan" ? (
              <div className="space-y-2" data-testid="step-composer-plan">
                {preview.parts.map((part, index) => (
                  <div key={index} className="rounded-lg border border-line bg-surface p-2">
                    <p className="text-[10px] font-medium uppercase tracking-wide text-faint">
                      Step {index + 1} ·{" "}
                      {part.kind === "smart" ? "Smart · free replay" : "AI · model each run"}
                    </p>
                    {part.kind === "smart" ? (
                      <pre className="max-h-24 overflow-auto rounded bg-surface2 p-2 text-[10px] text-text">
                        {part.source}
                      </pre>
                    ) : (
                      <p className="max-h-24 overflow-auto text-[11px] text-text">
                        {Object.keys(part.vars).length
                          ? Object.entries(part.vars)
                              .map(([key, value]) => `${key} = ${value}`)
                              .join("\n")
                          : part.output || "No output."}
                      </p>
                    )}
                  </div>
                ))}
              </div>
            ) : preview.kind === "smart" ? (
              <>
                <pre className="max-h-40 overflow-auto rounded-lg bg-surface p-2 text-[10px] text-text">
                  {preview.source}
                </pre>
                {preview.output ? (
                  <p className="max-h-24 overflow-auto text-[11px] text-muted">{preview.output}</p>
                ) : null}
              </>
            ) : (
              <>
                <p className="max-h-32 overflow-auto text-xs text-text">
                  {preview.output || "No output."}
                </p>
                {preview.connectorCalls.length > 0 ? (
                  <p className="text-[11px] text-muted">
                    Used: {preview.connectorCalls.join(", ")}
                  </p>
                ) : null}
              </>
            )}
            <div className="flex items-center gap-2 border-t border-line pt-2">
              <Input
                value={refine}
                onChange={(event) => setRefine(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void applyRefinement();
                }}
                placeholder="Tell Keres what to change..."
                data-testid="step-composer-refine"
              />
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void applyRefinement()}
                disabled={!refine.trim() || refining}
                data-testid="step-composer-refine-submit"
              >
                {refining ? (
                  <Loader2 size={12} className="animate-spin" aria-hidden="true" />
                ) : (
                  <Send size={12} aria-hidden="true" />
                )}
                Refine
              </Button>
            </div>
          </div>
        ) : null}

        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-[11px] text-faint">
            <Sparkles size={11} aria-hidden="true" />
            Keres picks the cheapest reliable form.
          </div>
          <div className="flex items-center gap-2">
            <Button variant="ghost" onClick={close}>
              Cancel
            </Button>
            {undoStack.length > 0 ? (
              <Button
                variant="secondary"
                onClick={undo}
                disabled={busy || refining}
                data-testid="step-composer-undo"
              >
                <Undo2 size={13} aria-hidden="true" />
                Undo
              </Button>
            ) : null}
            {preview ? (
              <Button onClick={add} data-testid="step-composer-add">
                <Wand2 size={13} aria-hidden="true" />
                Add step
              </Button>
            ) : (
              <Button
                onClick={() => void generate()}
                disabled={!prompt.trim() || busy}
                data-testid="step-composer-generate"
              >
                {busy ? (
                  <Loader2 size={13} className="animate-spin" aria-hidden="true" />
                ) : (
                  <Sparkles size={13} aria-hidden="true" />
                )}
                {busy ? "Working live..." : "Generate"}
              </Button>
            )}
          </div>
        </div>
      </div>
    </Modal>
  );
}
