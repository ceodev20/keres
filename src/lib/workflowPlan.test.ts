import { describe, expect, it } from "vitest";

import { renderWorkflowPlan } from "./workflowPlan";
import type { HumanRecording } from "../types";

const recording = {
  schemaVersion: 2,
  recordingId: "hrec_1",
  name: "Invoice run",
  profileId: "profile_1",
  engine: "chromium",
  status: "completed",
  createdAtMs: 0,
  updatedAtMs: 0,
  durationMs: 1,
  steps: [
    {
      seq: 1,
      kind: "navigate",
      url: "https://example.com",
      meta: {},
    },
    {
      seq: 2,
      kind: "script",
      label: "If price < $50",
      script: { source: 'if parse_number(browser_page_source("#p")) < 50 { log("ok") }' },
      meta: {},
    },
    {
      seq: 3,
      kind: "ai",
      value: "Summarize the page",
      meta: {},
    },
  ],
} as unknown as HumanRecording;

describe("renderWorkflowPlan", () => {
  it("shows native actions, Smart Rhai and AI steps with telemetry hooks", () => {
    const plan = renderWorkflowPlan(recording);

    expect(plan).toContain("Keres execution plan");
    expect(plan).toContain('__step_start("1")');
    expect(plan).toContain("Navigate https://example.com");
    expect(plan).toContain("Smart step: If price < $50");
    expect(plan).toContain("parse_number");
    expect(plan).toContain("AI step: Summarize the page");
    expect(plan).toContain('__step_end("3")');
    expect(plan).toContain("not a standalone script");
  });
});
