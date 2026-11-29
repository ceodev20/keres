import { beforeEach, describe, expect, it, vi } from "vitest";

import { aiRun, generateScriptSource, verifyScriptSource } from "./humanRecording";
import { authorPlan, authorStep, previewVariables, refineStep } from "./stepAuthoring";
import type { AuthoringPreview } from "./stepAuthoring";

vi.mock("./humanRecording", () => ({
  generateScriptSource: vi.fn(),
  aiRun: vi.fn(),
  verifyScriptSource: vi.fn(),
}));

const target = {
  selector: "main h3",
  tag: "h3",
  text: "Welcome to the Nigerian Forum",
  role: null,
  name: null,
  href: null,
  html: "<h3>Welcome to the Nigerian Forum</h3>",
};

const base = {
  prompt: "give me the text of this",
  profileId: "profile_1",
  sessionId: "session_1",
  pageId: "page_1",
  variables: {},
  scope: "element" as const,
  target,
};

describe("stepAuthoring target grounding", () => {
  beforeEach(() => {
    vi.mocked(generateScriptSource).mockReset();
    vi.mocked(aiRun).mockReset();
    vi.mocked(verifyScriptSource).mockReset();
  });

  it("keeps a picked element on the verified Smart path", async () => {
    vi.mocked(generateScriptSource).mockResolvedValue({
      source: 'browser_get_text("main h3")',
      hash: "proof_hash",
      verified: true,
      syntaxOk: true,
      output: "Welcome to the Nigerian Forum",
    });

    const preview = await authorStep(base);

    expect(preview.kind).toBe("smart");
    expect(vi.mocked(aiRun)).not.toHaveBeenCalled();
    expect(vi.mocked(generateScriptSource)).toHaveBeenCalledWith(
      base.prompt,
      {},
      "session_1",
      "page_1",
      "profile_1",
      expect.objectContaining({
        targetSelector: "main h3",
        targetScope: "element",
        targetSnapshot: target,
        liveBrowser: true,
      }),
    );
  });

  it("does not silently fall back to page-blind AI when the picked element fails", async () => {
    vi.mocked(generateScriptSource).mockResolvedValue({
      source: "",
      hash: null,
      syntaxOk: false,
      error: "source text did not match the picked element",
    });

    await expect(authorStep(base)).rejects.toThrow(/did not match/);
    expect(vi.mocked(aiRun)).not.toHaveBeenCalled();
  });

  it("plans creative AI plus deterministic save from one prompt", async () => {
    vi.mocked(aiRun).mockResolvedValue({
      output: '{"romance_message":"You are my favorite place."}',
      vars: { romance_message: "You are my favorite place." },
      materializedSteps: [],
      connectorCalls: [],
      pageAttached: false,
    });
    vi.mocked(verifyScriptSource).mockResolvedValue({
      ok: true,
      output: "dry-run: would write JSON to romance.json",
      hash: "save_hash",
    });

    const preview = await authorPlan({
      ...base,
      prompt: "generate a short romance message and save it as romance.json",
      scope: "none",
      target: null,
    });

    expect(preview.kind).toBe("plan");
    if (preview.kind !== "plan") return;
    expect(preview.parts).toHaveLength(2);
    expect(preview.parts[0].kind).toBe("judgment");
    expect(preview.parts[1].kind).toBe("smart");
    expect(vi.mocked(verifyScriptSource)).toHaveBeenCalledWith(
      expect.stringContaining('write_json("romance.json"'),
      { romance_message: "sample value" },
      undefined,
      "session_1",
      "page_1",
    );
  });

  it("links the save step to the exact Smart variable the draft will use", async () => {
    vi.mocked(generateScriptSource).mockResolvedValue({
      source: 'browser_get_text("main h3")',
      hash: "smart_hash",
      verified: true,
      syntaxOk: true,
      output: "Top topics",
    });
    vi.mocked(verifyScriptSource).mockResolvedValue({
      ok: true,
      output: "dry-run: would write JSON to front_topics.json",
      hash: "save_hash",
    });

    const preview = await authorPlan({
      ...base,
      prompt: "get all topics titles and urls and save them as front_topics.json",
      nextSeq: 2,
    });

    expect(preview.kind).toBe("plan");
    if (preview.kind !== "plan") return;
    expect(preview.parts[0]).toMatchObject({ kind: "smart", variable: "topics" });
    expect(vi.mocked(verifyScriptSource)).toHaveBeenCalledWith(
      expect.stringContaining("topics"),
      { topics: "sample value" },
      undefined,
      "session_1",
      "page_1",
    );
  });

  it("auto-names a captured email and exposes its live value for later tabs", async () => {
    vi.mocked(generateScriptSource).mockResolvedValue({
      source: 'browser_get_text("input[name=email]")',
      hash: "email_hash",
      verified: true,
      syntaxOk: true,
      output: "person@example.com",
    });

    const preview = await authorStep({
      ...base,
      prompt: "get the email address from this page",
      nextSeq: 2,
    });

    expect(preview).toMatchObject({ kind: "smart", variable: "email" });
    expect(previewVariables(preview)).toEqual({ email: "person@example.com" });
  });

  it("does not create a result variable for fill actions", async () => {
    vi.mocked(generateScriptSource).mockResolvedValue({
      source: 'browser_fill("input[name=email]", email); "filled"',
      hash: "fill_hash",
      verified: true,
      syntaxOk: true,
      output: "filled",
    });

    const preview = await authorStep({
      ...base,
      prompt: "put the email address in this field",
      variables: { email: "person@example.com" },
      nextSeq: 2,
    });

    expect(preview.kind).toBe("smart");
    if (preview.kind !== "smart") return;
    expect(preview.variable).toBeUndefined();
  });

  it("retries when the model echoes the example placeholder", async () => {
    vi.mocked(generateScriptSource).mockResolvedValue({
      source: "",
      hash: null,
      syntaxOk: false,
      error: "not a browser step",
    });
    vi.mocked(aiRun)
      .mockResolvedValueOnce({
        output: "the final value",
        vars: {},
        materializedSteps: [],
        connectorCalls: [],
        pageAttached: false,
      })
      .mockResolvedValueOnce({
        output: "The real generated summary.",
        vars: { summary: "The real generated summary." },
        materializedSteps: [],
        connectorCalls: [],
        pageAttached: false,
      });

    const preview = await authorStep({
      ...base,
      prompt: "summarize this page",
      target: null,
      scope: "none",
    });

    expect(preview.kind).toBe("judgment");
    if (preview.kind !== "judgment") return;
    expect(preview.output).toBe("The real generated summary.");
    expect(vi.mocked(aiRun)).toHaveBeenCalledTimes(2);
  });

  it("forces an AI judgment when the user checks AI every run", async () => {
    vi.mocked(generateScriptSource).mockResolvedValue({
      source: 'browser_get_text("main h3")',
      hash: "unused",
      verified: true,
      syntaxOk: true,
      output: "ignored",
    });
    vi.mocked(aiRun).mockResolvedValue({
      output: "Live AI answer",
      vars: { answer: "Live AI answer" },
      materializedSteps: [],
      connectorCalls: [],
      pageAttached: false,
    });

    const preview = await authorStep({ ...base, forceJudgment: true });

    expect(preview.kind).toBe("judgment");
    expect(vi.mocked(generateScriptSource)).not.toHaveBeenCalled();
    expect(vi.mocked(aiRun)).toHaveBeenCalled();
  });

  it("retries the target recipe when refining a prior AI judgment", async () => {
    const previous: AuthoringPreview = {
      kind: "judgment",
      output: '{"text": "Nairaland Forum"}',
      vars: {},
      materialized: [],
      connectorCalls: [],
    };
    vi.mocked(generateScriptSource).mockResolvedValue({
      source: 'browser_get_text("main h3")',
      hash: "picked_hash",
      verified: true,
      syntaxOk: true,
      output: "Welcome to the Nigerian Forum",
    });

    const preview = await refineStep(base, previous, "use the Rhai script");

    expect(preview.kind).toBe("smart");
    expect(vi.mocked(aiRun)).not.toHaveBeenCalled();
    expect(vi.mocked(generateScriptSource)).toHaveBeenCalledWith(
      `${base.prompt}\nuse the Rhai script`,
      {},
      "session_1",
      "page_1",
      "profile_1",
      expect.objectContaining({ mode: "create", targetSnapshot: target }),
    );
  });
});
