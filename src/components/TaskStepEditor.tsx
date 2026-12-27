import { useEffect, useState } from "react";
import { Sparkles, Wand2 } from "lucide-react";

import { Button, Field, Input, Modal, Textarea, toast } from "./ui";
import { KIND_LABEL } from "../lib/humanFlow";
import { insertTriggerToken, suggestTriggerField, tokenFor } from "../lib/triggerMapping";
import type { HumanStep, TriggerSampleField } from "../types";

function metaValue(step: HumanStep, key: string): string {
  return step.meta?.[key] ?? "";
}

export function TaskStepEditor({
  open,
  step,
  onClose,
  onSave,
  triggerFields = [],
}: {
  open: boolean;
  step: HumanStep | null;
  onClose: () => void;
  onSave: (seq: number, patch: Partial<HumanStep>) => void;
  triggerFields?: TriggerSampleField[];
}) {
  const [label, setLabel] = useState("");
  const [url, setUrl] = useState("");
  const [selector, setSelector] = useState("");
  const [role, setRole] = useState("");
  const [name, setName] = useState("");
  const [text, setText] = useState("");
  const [value, setValue] = useState("");
  const [variable, setVariable] = useState("");
  const [key, setKey] = useState("");
  const [toolSlug, setToolSlug] = useState("");
  const [argumentsJson, setArgumentsJson] = useState("");
  const [scriptSource, setScriptSource] = useState("");

  useEffect(() => {
    if (!open || !step) return;
    setLabel(step.label ?? "");
    setUrl(step.url ?? "");
    setSelector(step.selector ?? "");
    setRole(step.role ?? "");
    setName(step.name ?? "");
    setText(step.text ?? "");
    setValue(step.value ?? "");
    setVariable(step.variable ?? "");
    setKey(step.key ?? "");
    setToolSlug(metaValue(step, "toolSlug"));
    setArgumentsJson(metaValue(step, "arguments"));
    setScriptSource(step.script?.source ?? "");
  }, [open, step]);

  if (!step) return null;

  const targetIsUrl = step.kind === "navigate";
  function insertField(field: TriggerSampleField) {
    const token = tokenFor(field);
    if (targetIsUrl) setUrl((current) => insertTriggerToken(current, token));
    else setValue((current) => insertTriggerToken(current, token));
  }

  function autoMap() {
    const field = suggestTriggerField(step!, triggerFields);
    if (!field) {
      toast("info", "No event field clearly matches this step. Pick one below.");
      return;
    }
    insertField(field);
    toast("success", `Mapped ${field.label}.`);
  }

  function save() {
    const meta = { ...(step?.meta ?? {}) };
    if (toolSlug.trim()) meta.toolSlug = toolSlug.trim();
    else delete meta.toolSlug;
    if (argumentsJson.trim()) meta.arguments = argumentsJson.trim();
    else delete meta.arguments;
    if (argumentsJson.trim()) {
      try {
        JSON.parse(argumentsJson);
      } catch {
        toast("error", "App arguments must be valid JSON.");
        return;
      }
    }
    onSave(step!.seq, {
      label: label.trim() || null,
      url: url.trim() || null,
      selector: selector.trim() || null,
      role: role.trim() || null,
      name: name.trim() || null,
      text: text.trim() || null,
      value: value || null,
      variable: variable.trim() || null,
      key: key.trim() || null,
      meta,
      ...(step!.kind === "script"
        ? {
            script: step!.script
              ? { ...step!.script, source: scriptSource }
              : {
                  source: scriptSource,
                  version: 1,
                  verifiedOutputHash: null,
                  batch: null,
                },
          }
        : {}),
    });
    onClose();
  }

  return (
    <Modal open={open} onClose={onClose} title={`Edit ${KIND_LABEL[step.kind] ?? step.kind}`} wide>
      <div className="space-y-3">
        <Field label="Label" htmlFor="step-edit-label">
          <Input
            id="step-edit-label"
            value={label}
            onChange={(event) => setLabel(event.target.value)}
          />
        </Field>
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label="URL" htmlFor="step-edit-url">
            <Input
              id="step-edit-url"
              value={url}
              onChange={(event) => setUrl(event.target.value)}
            />
          </Field>
          <Field label="Selector" htmlFor="step-edit-selector">
            <Input
              id="step-edit-selector"
              value={selector}
              onChange={(event) => setSelector(event.target.value)}
            />
          </Field>
          <Field label="Role" htmlFor="step-edit-role">
            <Input
              id="step-edit-role"
              value={role}
              onChange={(event) => setRole(event.target.value)}
            />
          </Field>
          <Field label="Accessible name" htmlFor="step-edit-name">
            <Input
              id="step-edit-name"
              value={name}
              onChange={(event) => setName(event.target.value)}
            />
          </Field>
          <Field label="Visible text" htmlFor="step-edit-text">
            <Input
              id="step-edit-text"
              value={text}
              onChange={(event) => setText(event.target.value)}
            />
          </Field>
          <Field label="Key" htmlFor="step-edit-key">
            <Input
              id="step-edit-key"
              value={key}
              onChange={(event) => setKey(event.target.value)}
            />
          </Field>
          <Field label="Variable" htmlFor="step-edit-variable">
            <Input
              id="step-edit-variable"
              value={variable}
              onChange={(event) => setVariable(event.target.value)}
            />
          </Field>
          <Field label="App action slug" htmlFor="step-edit-tool">
            <Input
              id="step-edit-tool"
              value={toolSlug}
              onChange={(event) => setToolSlug(event.target.value)}
              placeholder="e.g. SLACK_SEND_MESSAGE"
            />
          </Field>
        </div>
        {triggerFields.length > 0 ? (
          <div className="rounded-xl border border-brand-500/25 bg-brand-500/5 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <p className="flex items-center gap-1.5 text-xs font-semibold text-text">
                  <Sparkles size={12} className="text-brand-500" /> Insert event data
                </p>
                <p className="mt-0.5 text-[11px] text-muted">
                  {step.kind === "ai"
                    ? "AI steps automatically receive this event data when the task runs."
                    : step.kind === "script"
                      ? "Scripts can read event data as trigger.field or payload.field at runtime."
                      : `Click a field to use it in the ${targetIsUrl ? "URL" : "value"} of this step.`}
                </p>
              </div>
              <Button size="sm" variant="secondary" onClick={autoMap}>
                <Wand2 size={12} /> Auto-map this step
              </Button>
            </div>
            <div className="mt-2 flex max-h-28 flex-wrap gap-1.5 overflow-auto">
              {triggerFields.map((field) => (
                <button
                  key={field.token}
                  type="button"
                  onClick={() => insertField(field)}
                  title={`${field.value} · ${tokenFor(field)}`}
                  className="rounded-full border border-line bg-surface px-2.5 py-1 text-[11px] text-text hover:border-brand-500/50 hover:bg-surface2"
                >
                  {field.label}
                </button>
              ))}
            </div>
          </div>
        ) : null}
        <Field
          label={step.kind === "ai" ? "AI prompt" : "Value"}
          htmlFor="step-edit-value"
          hint={
            step.kind === "ai"
              ? "This prompt is sent to the model each time this AI step runs."
              : undefined
          }
        >
          <Textarea
            id="step-edit-value"
            rows={step.kind === "ai" ? 6 : 3}
            value={value}
            onChange={(event) => setValue(event.target.value)}
          />
        </Field>
        {step.kind === "app" ? (
          <Field label="App arguments (JSON)" htmlFor="step-edit-args">
            <Textarea
              id="step-edit-args"
              rows={5}
              value={argumentsJson}
              onChange={(event) => setArgumentsJson(event.target.value)}
            />
          </Field>
        ) : null}
        {step.kind === "script" ? (
          <Field label="Rhai source" htmlFor="step-edit-script">
            <Textarea
              id="step-edit-script"
              rows={10}
              className="font-mono"
              value={scriptSource}
              onChange={(event) => setScriptSource(event.target.value)}
            />
          </Field>
        ) : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={save}>Save step</Button>
        </div>
      </div>
    </Modal>
  );
}
