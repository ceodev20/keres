import { useEffect, useState } from "react";

import { Button, Field, Input, Modal, Textarea, toast } from "./ui";
import { KIND_LABEL } from "../lib/humanFlow";
import type { HumanStep } from "../types";

function metaValue(step: HumanStep, key: string): string {
  return step.meta?.[key] ?? "";
}

export function TaskStepEditor({
  open,
  step,
  onClose,
  onSave,
}: {
  open: boolean;
  step: HumanStep | null;
  onClose: () => void;
  onSave: (seq: number, patch: Partial<HumanStep>) => void;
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
          <Input id="step-edit-label" value={label} onChange={(event) => setLabel(event.target.value)} />
        </Field>
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label="URL" htmlFor="step-edit-url">
            <Input id="step-edit-url" value={url} onChange={(event) => setUrl(event.target.value)} />
          </Field>
          <Field label="Selector" htmlFor="step-edit-selector">
            <Input
              id="step-edit-selector"
              value={selector}
              onChange={(event) => setSelector(event.target.value)}
            />
          </Field>
          <Field label="Role" htmlFor="step-edit-role">
            <Input id="step-edit-role" value={role} onChange={(event) => setRole(event.target.value)} />
          </Field>
          <Field label="Accessible name" htmlFor="step-edit-name">
            <Input id="step-edit-name" value={name} onChange={(event) => setName(event.target.value)} />
          </Field>
          <Field label="Visible text" htmlFor="step-edit-text">
            <Input id="step-edit-text" value={text} onChange={(event) => setText(event.target.value)} />
          </Field>
          <Field label="Key" htmlFor="step-edit-key">
            <Input id="step-edit-key" value={key} onChange={(event) => setKey(event.target.value)} />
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
