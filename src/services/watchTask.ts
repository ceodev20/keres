import { newStep } from "../lib/humanFlow";
import { saveWorkflow } from "./workflow";
import { useTaskStore } from "../stores/taskStore";
import { useWatchStore } from "../stores/watchStore";
import type { DeliveryChannel, TaskDefinition, WatchTrigger, WorkflowDefinition } from "../types";
import type { WatchCsvConfig } from "../components/WatchCsvOptions";

const EVENT_VALUES = [
  "event_type",
  "event_text",
  "event_match",
  "event_key",
  "event_href",
  "event_url",
  "event_title",
  "event_time",
  "event_json",
  "clipboard",
  "task_id",
  "task_name",
];

/** Values a watch actually seeds into its replay. Anything else in an alert is
 * a typo or a field that was not saved with the watch. */
export function watchAlertValues(watch: WatchTrigger): Set<string> {
  const values = new Set(EVENT_VALUES);
  for (const field of watch.fields ?? []) {
    const name = field.name.trim();
    if (!name) continue;
    if (field.scope === "page") {
      values.add(name);
      values.add(`page.${name}`);
    } else {
      values.add(`item_${name}`);
      values.add(`item.${name}`);
    }
  }
  return values;
}

export function unresolvedWatchAlertValues(text: string, watch: WatchTrigger): string[] {
  const allowed = watchAlertValues(watch);
  const missing = new Set<string>();
  for (const match of text.matchAll(/\{\{\s*([A-Za-z0-9_.-]+)\s*\}\}/g)) {
    if (!allowed.has(match[1])) missing.add(match[1]);
  }
  return [...missing];
}

function alertWorkflow(
  name: string,
  profileId: string,
  title: string,
  message: string,
  csv?: WatchCsvConfig,
  remote = true,
  channels: DeliveryChannel[] = [],
  stopOnFailure = false,
): WorkflowDefinition {
  const steps = [
    newStep("notify", {
      label: "Send alert",
      alert: {
        title: title.trim() || name,
        message: message.trim() || "New item: {{event_text}}",
        remote,
        channels,
        stopOnFailure,
      },
    }),
  ];
  if (csv?.enabled && csv.columns.some((column) => column.enabled)) {
    const columns = csv.columns.filter((column) => column.enabled);
    const path = [csv.folder.replace(/\/$/, ""), `${csv.fileName.trim() || "watch-new-items"}.csv`]
      .filter(Boolean)
      .join("/");
    steps.push(
      newStep("write", {
        label: "Save new items",
        value: path,
        meta: {
          path,
          writeScope: "workspace",
          format: "csv",
          writeMode: csv.writeMode,
          columnMap: JSON.stringify(
            Object.fromEntries(columns.map((column) => [column.header, column.variable])),
          ),
        },
      }),
    );
  }
  return {
    schemaVersion: 1,
    workflowId: "",
    revision: 1,
    name,
    goal: "Tell me when the watched area changes.",
    source: { kind: "human" },
    steps,
    variables: [],
    settings: { aiFixBudget: null },
    requirements: {},
    defaultProfileId: profileId,
    warnings: [],
    createdAtMs: 0,
    updatedAtMs: 0,
  };
}

/** Creates a normal task with one saved alert step. The user never sees the
 * generated workflow; it keeps the existing watch/task architecture intact. */
export async function createAlertOnlyWatchTask({
  profileId,
  label,
  name: requestedName,
  watch,
  title,
  message,
  csv,
  remote,
  channels,
  stopOnFailure,
  onCreated,
}: {
  profileId: string;
  label: string;
  name?: string;
  watch: WatchTrigger;
  title?: string;
  message?: string;
  csv?: WatchCsvConfig;
  remote?: boolean;
  channels?: DeliveryChannel[];
  stopOnFailure?: boolean;
  onCreated?: (task: TaskDefinition) => void;
}): Promise<TaskDefinition> {
  const name = requestedName?.trim() || `Watch: ${label}`;
  const alertTitle = title ?? name;
  const alertMessage = message ?? "New item: {{event_text}}";
  const unresolved = unresolvedWatchAlertValues(`${alertTitle}\n${alertMessage}`, watch);
  if (unresolved.length > 0) {
    throw new Error(
      `This alert uses ${unresolved.map((value) => `{{${value}}}`).join(", ")}, but the watch does not capture ${unresolved.length === 1 ? "that value" : "those values"}. Add the value again or remove the token.`,
    );
  }
  const workflow = await saveWorkflow(
    alertWorkflow(
      name,
      profileId,
      alertTitle,
      alertMessage,
      csv,
      remote,
      channels,
      stopOnFailure,
    ),
  );
  const task = await useTaskStore.getState().createWorkflowTask({
    name,
    goal: "Tell me when the watched area changes.",
    workflowId: workflow.workflowId,
    workflowRevision: workflow.revision,
    watches: [watch],
  });
  if (!task) {
    throw new Error(useTaskStore.getState().error ?? "Could not create the watch.");
  }
  onCreated?.(task);
  const armed = await useWatchStore.getState().arm(task.id);
  if (!armed) {
    throw new Error(useWatchStore.getState().error ?? "Task created, but watching did not start.");
  }
  return task;
}
