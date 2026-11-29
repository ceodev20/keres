import { describe, expect, it } from "vitest";

import { convertTaskRecording } from "./taskRecordingToWorkflow";
import type { RecordingStep, TaskRecording } from "../types";

function step(
  seq: number,
  tool: string,
  args: Record<string, unknown> = {},
  refSelectors: Array<{ refId: string; selector: string }> = [],
): RecordingStep {
  return {
    seq,
    tool,
    arguments: args,
    result: null,
    status: "completed",
    errorCode: null,
    durationMs: 1,
    pageId: null,
    pageUrl: null,
    refSelectors,
  };
}

function recording(steps: RecordingStep[]): TaskRecording {
  return {
    schemaVersion: 1,
    recordingId: "rec_1",
    sourceExecutionId: "exec_1",
    agentId: "agent_1",
    agentName: "Keres",
    profileId: "profile_1",
    engine: "chromium",
    goal: "Download the invoice",
    status: "completed",
    recordedAtMs: 1,
    startedAtMs: 1,
    finishedAtMs: 2,
    durationMs: 1,
    steps,
  };
}

describe("convertTaskRecording", () => {
  it("maps deterministic browser calls to editable native steps", () => {
    const converted = convertTaskRecording(
      recording([
        step(1, "navigate", { url: "https://example.com" }),
        step(2, "click", { ref: "el_1" }, [{ refId: "el_1", selector: "#invoices" }]),
        step(3, "fill", { selector: "#search", text: "march" }),
        step(4, "press_key", { selector: "#search", key: "Enter" }),
        step(5, "select_option", { selector: "#month", value: "3" }),
        step(6, "scroll", { pixels: 600 }),
        step(7, "get_text", { selector: "#total" }),
      ]),
    );

    expect(converted.skipped).toBe(0);
    expect(converted.steps.map((entry) => entry.kind)).toEqual([
      "navigate",
      "click",
      "fill",
      "press",
      "select",
      "scroll",
      "extract",
    ]);
    expect(converted.steps[1].selector).toBe("#invoices");
    expect(converted.steps[2].value).toBe("march");
    expect(converted.steps[5].value).toBe("600");
    expect(converted.steps[6].variable).toBe("text_7");
  });

  it("skips planning-only and unknown calls instead of guessing", () => {
    const converted = convertTaskRecording(
      recording([
        step(1, "snapshot"),
        step(2, "find", { description: "the invoice" }),
        step(3, "navigate", { url: "https://example.com" }),
        step(4, "finish"),
        {
          ...step(5, "click", { selector: "#x" }),
          status: "failed",
        },
      ]),
    );

    expect(converted.steps).toHaveLength(1);
    expect(converted.steps[0].kind).toBe("navigate");
    expect(converted.skipped).toBe(4);
  });

  it("skips a click with no resolvable selector", () => {
    const converted = convertTaskRecording(recording([step(1, "click", { ref: "el_9" })]));
    expect(converted.steps).toHaveLength(0);
    expect(converted.skipped).toBe(1);
  });
});
