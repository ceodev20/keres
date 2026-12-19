import { describe, expect, it } from "vitest";

import {
  extractPromptUrls,
  workflowExportFromFile,
  workflowExportPayload,
  workflowFromDownloadedFile,
  workflowGuide,
} from "./workflowFile";
import type { WorkflowPlan } from "../types";

function plan(): WorkflowPlan {
  return {
    schemaVersion: 1,
    knowledgeVersion: 1,
    goal: "Create an account",
    rules: ["Use only google.com emails"],
    steps: ["Generate an email", "Submit the form"],
    expectedOutput: "A saved password",
    variables: [{ name: "email", description: "generated address" }],
    workflow: {
      schemaVersion: 1,
      workflowId: "wf_1",
      revision: 1,
      name: "Create account",
      goal: "Create an account",
      source: { kind: "template" },
      steps: [],
      variables: [],
      settings: {},
      requirements: {},
      defaultProfileId: "p1",
      warnings: [],
      createdAtMs: 1,
      updatedAtMs: 1,
    },
    warnings: ["Ground the submit button during the run"],
    model: "test",
    provider: "openai",
    managed: false,
    visionUsed: false,
    target: "browser",
    apps: [],
    recon: [],
  };
}

describe("workflowFile", () => {
  it("never prints a provider or model for managed plans", () => {
    const managed = plan();
    managed.managed = true;
    managed.provider = "";
    managed.model = "";
    const guide = workflowGuide(managed);
    expect(guide).toContain("Managed AI");
    expect(guide).not.toContain("Provider:");
    expect(guide).not.toContain("Model:");
  });

  it("extracts page URLs while skipping email domains", () => {
    const urls = extractPromptUrls(
      "Use emailnator.com, create an account at nairaland.com with @google.com and save it",
    );
    expect(urls).toEqual(["https://emailnator.com", "https://nairaland.com"]);
  });

  it("does not mistake a credentials filename for a website", () => {
    const urls = extractPromptUrls("Save credentials to credentials.json and open example.com");
    expect(urls).toEqual(["https://example.com"]);
  });

  it("renders a human-readable guide", () => {
    const text = workflowGuide(plan());
    expect(text).toContain("Create account");
    expect(text).toContain("Generate an email");
    expect(text).toContain("Ground the submit button");
  });

  it("round-trips the full plan and strips screenshots", () => {
    const source = plan();
    source.target = "apps";
    source.apps = [
      {
        toolkit: "gmail",
        name: "Gmail",
        actions: ["GMAIL_FETCH_EMAILS"],
        connected: false,
        setup: ["Connect Gmail under Settings -> External integrations."],
      },
    ];
    source.recon = [
      {
        url: "https://example.test",
        title: "Example",
        evidence: "text",
        screenshot: { mime: "image/png", base64: "abc" } as never,
      },
    ];
    const payload = workflowExportPayload(source.workflow, workflowGuide(source), {
      plan: source,
    });
    expect(payload.formatVersion).toBe(2);
    expect(JSON.stringify(payload)).not.toContain('"abc"');
    const imported = workflowExportFromFile(JSON.parse(JSON.stringify(payload)));
    expect(imported.plan?.target).toBe("apps");
    expect(imported.plan?.apps[0].name).toBe("Gmail");
    expect(imported.plan?.recon[0].screenshot).toBeUndefined();
    expect(workflowGuide(source)).toContain("Gmail");
  });

  it("accepts both a workflow envelope and a bare definition", () => {
    const workflow = plan().workflow;
    expect(workflowFromDownloadedFile({ format: "keres.workflow", workflow }).workflowId).toBe(
      "wf_1",
    );
    expect(workflowFromDownloadedFile(workflow).workflowId).toBe("wf_1");
    expect(() => workflowFromDownloadedFile({ hello: "world" })).toThrow(/not a Keres workflow/);
  });
});
