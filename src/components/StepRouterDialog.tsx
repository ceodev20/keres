import { useState } from "react";
import { AppWindow, Bell, Loader2, MousePointer2, Sparkles, Wand2 } from "lucide-react";

import { Button, Input, Modal, Textarea, toast } from "./ui";
import { newStep } from "../lib/humanFlow";
import { generateScriptSource } from "../services/humanRecording";
import { AlertStepDialog } from "./AlertStepDialog";

/**
 * Intent-based step router (ADR-073/074).
 *
 * Users choose what they want to happen, not "Smart vs AI". Deterministic
 * data/text work goes through the Smart-step generator (AI writes Rhai once,
 * then it replays free); judgment work becomes an explicit AI step. Page work
 * returns to the recorder because it needs a live target.
 */
export function StepRouterDialog({
  open,
  onClose,
  profileId,
  variables,
  varValues,
  nextSeq,
  onAdd,
  onOpenRecorder,
}: {
  open: boolean;
  onClose: () => void;
  profileId: string | null;
  variables: string[];
  varValues: Record<string, string>;
  nextSeq: number;
  onAdd: (step: ReturnType<typeof newStep>) => void;
  onOpenRecorder: () => void;
}) {
  const [smartPrompt, setSmartPrompt] = useState("");
  const [aiPrompt, setAiPrompt] = useState("");
  const [appSlug, setAppSlug] = useState("");
  const [appAccount, setAppAccount] = useState("");
  const [appArgs, setAppArgs] = useState("");
  const [appVariable, setAppVariable] = useState("");
  const [appDestructive, setAppDestructive] = useState(false);
  const [busy, setBusy] = useState<"smart" | "ai" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showAlert, setShowAlert] = useState(false);

  function reset() {
    setSmartPrompt("");
    setAiPrompt("");
    setAppSlug("");
    setAppAccount("");
    setAppArgs("");
    setAppVariable("");
    setAppDestructive(false);
    setBusy(null);
    setError(null);
  }

  function close() {
    reset();
    onClose();
  }

  async function addSmart() {
    const prompt = smartPrompt.trim();
    if (!prompt || busy) return;
    setBusy("smart");
    setError(null);
    try {
      const result = await generateScriptSource(prompt, varValues, null, null, profileId, {
        mode: "create",
      });
      if (result.error || !result.source || !result.hash) {
        setError(
          result.error ??
            "Keres could not prove this as a free step. Try describing it differently, or let Keres decide with AI each run.",
        );
        return;
      }
      const variable = `smart_${nextSeq}`;
      onAdd(
        newStep("script", {
          label: prompt.slice(0, 120),
          script: {
            source: result.source,
            version: 1,
            verifiedOutputHash: result.hash,
            batch: null,
          },
          variable,
        }),
      );
      toast("success", `Added a free Smart step saving {{${variable}}}.`);
      close();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not create the step.");
    } finally {
      setBusy(null);
    }
  }

  function addAi() {
    const prompt = aiPrompt.trim();
    if (!prompt || busy) return;
    onAdd(
      newStep("ai", {
        label: prompt.slice(0, 120),
        value: prompt,
        variable: "",
      }),
    );
    toast("success", "Added an AI step. It will think on every run.");
    close();
  }

  function addApp() {
    const slug = appSlug.trim();
    if (!slug) return;
    let parsed: unknown = {};
    if (appArgs.trim()) {
      try {
        parsed = JSON.parse(appArgs);
      } catch {
        setError('The app inputs must be valid JSON, for example {"channel": "#ops"}.');
        return;
      }
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        setError("The app inputs must be a JSON object of named fields.");
        return;
      }
    }
    const meta: Record<string, string> = {
      toolSlug: slug,
      arguments: JSON.stringify(parsed),
    };
    if (appAccount.trim()) meta["connectedAccountId"] = appAccount.trim();
    if (appDestructive) meta["allowDestructive"] = "true";
    if (appVariable.trim()) meta["outputVariable"] = appVariable.trim();
    onAdd(
      newStep("app", {
        label: `Use ${slug}`.slice(0, 120),
        variable: appVariable.trim() || null,
        meta,
      }),
    );
    toast("success", "Added an app step. It runs without AI at replay.");
    close();
  }

  return (
    <Modal open={open} onClose={close} title="Add a step" wide>
      <div className="space-y-4" data-testid="step-router">
        <button
          type="button"
          onClick={() => {
            close();
            onOpenRecorder();
          }}
          data-testid="step-router-page"
          className="flex w-full items-start gap-3 rounded-xl border border-line bg-surface2/60 px-4 py-3 text-left transition-colors hover:border-brand-500/40 hover:bg-brand-500/5"
        >
          <MousePointer2 size={16} className="mt-0.5 shrink-0 text-brand-500" aria-hidden="true" />
          <span>
            <span className="block text-sm font-medium text-text">Do something on the page</span>
            <span className="mt-0.5 block text-xs text-muted">
              Click, type, open a page, or capture the steps in the browser.
            </span>
          </span>
        </button>

        <div className="rounded-xl border border-line bg-surface p-4">
          <div className="flex items-center gap-2">
            <Wand2 size={15} className="text-brand-500" aria-hidden="true" />
            <p className="text-sm font-medium text-text">Clean or transform data</p>
          </div>
          <p className="mt-1 text-xs text-muted">
            Keres writes and proves one Smart step — data, text, or live browser actions — then it
            runs free with no AI at replay.
          </p>
          <Textarea
            value={smartPrompt}
            onChange={(event) => setSmartPrompt(event.target.value)}
            rows={3}
            className="mt-2"
            placeholder="e.g. Wait for the invoice email, then open its payment link."
            data-testid="step-router-smart-prompt"
          />
          <div className="mt-2 flex justify-end">
            <Button
              size="sm"
              onClick={() => void addSmart()}
              disabled={!smartPrompt.trim() || busy !== null}
              data-testid="step-router-smart-add"
            >
              {busy === "smart" ? (
                <Loader2 size={12} className="animate-spin" aria-hidden="true" />
              ) : (
                <Wand2 size={12} aria-hidden="true" />
              )}
              {busy === "smart" ? "Writing and proving…" : "Add free step"}
            </Button>
          </div>
        </div>

        <div className="rounded-xl border border-line bg-surface p-4">
          <div className="flex items-center gap-2">
            <Sparkles size={15} className="text-brand-500" aria-hidden="true" />
            <p className="text-sm font-medium text-text">Let Keres decide</p>
          </div>
          <p className="mt-1 text-xs text-muted">
            Use AI when the page is unclear or the step needs judgment. It runs the model on every
            run.
          </p>
          <Textarea
            value={aiPrompt}
            onChange={(event) => setAiPrompt(event.target.value)}
            rows={3}
            className="mt-2"
            placeholder="e.g. Choose the best matching invoice and explain why."
            data-testid="step-router-ai-prompt"
          />
          <div className="mt-2 flex justify-end">
            <Button
              size="sm"
              variant="secondary"
              onClick={addAi}
              disabled={!aiPrompt.trim() || busy !== null}
              data-testid="step-router-ai-add"
            >
              <Sparkles size={12} aria-hidden="true" />
              Add AI step
            </Button>
          </div>
        </div>

        <button
          type="button"
          onClick={() => setShowAlert(true)}
          data-testid="step-router-alert"
          className="flex w-full items-start gap-3 rounded-xl border border-line bg-surface2/60 px-4 py-3 text-left transition-colors hover:border-brand-500/40 hover:bg-brand-500/5"
        >
          <Bell size={16} className="mt-0.5 shrink-0 text-brand-500" aria-hidden="true" />
          <span>
            <span className="block text-sm font-medium text-text">Send an alert</span>
            <span className="mt-0.5 block text-xs text-muted">
              Tell me at this point in the workflow, in Keres or a connected app.
            </span>
          </span>
        </button>

        <div className="rounded-xl border border-line bg-surface p-4">
          <div className="flex items-center gap-2">
            <AppWindow size={15} className="text-brand-500" aria-hidden="true" />
            <p className="text-sm font-medium text-text">Use an app</p>
          </div>
          <p className="mt-1 text-xs text-muted">
            Run one action in a connected app. This is deterministic: no AI is called at replay.
          </p>
          <div className="mt-2 grid gap-2 sm:grid-cols-2">
            <Input
              value={appSlug}
              onChange={(event) => setAppSlug(event.target.value)}
              placeholder="Action, e.g. SLACK_SEND_MESSAGE"
              aria-label="App action"
              data-testid="step-router-app-slug"
            />
            <Input
              value={appAccount}
              onChange={(event) => setAppAccount(event.target.value)}
              placeholder="Connected account (optional)"
              aria-label="Connected account"
              data-testid="step-router-app-account"
            />
          </div>
          <Textarea
            value={appArgs}
            onChange={(event) => setAppArgs(event.target.value)}
            rows={3}
            className="mt-2 font-mono text-xs"
            placeholder={'Inputs as JSON, e.g. {"channel": "#ops", "text": "{{summary}}"}'}
            data-testid="step-router-app-args"
          />
          <div className="mt-2 grid gap-2 sm:grid-cols-2">
            <Input
              value={appVariable}
              onChange={(event) => setAppVariable(event.target.value)}
              placeholder="Save result as (optional)"
              aria-label="Result variable"
              data-testid="step-router-app-variable"
            />
            <label className="flex items-center gap-2 text-xs text-muted">
              <input
                type="checkbox"
                checked={appDestructive}
                onChange={(event) => setAppDestructive(event.target.checked)}
                className="accent-brand-500"
                data-testid="step-router-app-destructive"
              />
              Allow destructive actions
            </label>
          </div>
          <div className="mt-2 flex justify-end">
            <Button
              size="sm"
              variant="secondary"
              onClick={addApp}
              disabled={!appSlug.trim() || busy !== null}
              data-testid="step-router-app-add"
            >
              <AppWindow size={12} aria-hidden="true" />
              Add app step
            </Button>
          </div>
        </div>

        {variables.length > 0 ? (
          <p className="text-[11px] text-faint">
            Available values: {variables.map((name) => `{{${name}}}`).join(", ")}
          </p>
        ) : null}
        {error ? (
          <p
            className="rounded-lg border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger"
            role="alert"
          >
            {error}
          </p>
        ) : null}
      </div>
      <AlertStepDialog
        open={showAlert}
        onClose={() => setShowAlert(false)}
        onAdd={(step) => {
          for (const item of Array.isArray(step) ? step : [step]) onAdd(item);
          close();
        }}
      />
    </Modal>
  );
}
