import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  ScriptStepEditor,
  type ScriptFragment,
  type ScriptStepEditorHandle,
} from "./ScriptStepEditor";
import type { ScriptGenerateResult, ScriptVerifyResult } from "../types";

const service = vi.hoisted(() => ({
  verifyScriptSource: vi.fn(async (): Promise<ScriptVerifyResult> => ({
    ok: true,
    output: "done",
    hash: "abc123",
  })),
  generateScriptSource: vi.fn(async (): Promise<ScriptGenerateResult> => ({
    source: '"gen"',
    syntaxOk: true,
  })),
}));

vi.mock("../services/humanRecording", () => service);
vi.mock("../services/agent", () => ({
  providerStatus: vi.fn(async () => [
    { providerId: "test", displayName: "TestAI", configured: true, models: [] },
  ]),
}));

const LIVE_VARS = { pageHtml: "<html>hi</html>" };

describe("ScriptStepEditor", () => {
  beforeEach(() => {
    service.verifyScriptSource.mockClear();
    service.generateScriptSource.mockClear();
    service.verifyScriptSource.mockResolvedValue({ ok: true, output: "done", hash: "abc123" });
    service.generateScriptSource.mockResolvedValue({ source: '"gen"', syntaxOk: true });
  });

  it("reports invalid until the script verifies", () => {
    let latest: ScriptFragment | null = null;
    render(
      <ScriptStepEditor
        variables={["pageHtml"]}
        varValues={LIVE_VARS}
        onChange={(frag) => {
          latest = frag;
        }}
      />,
    );
    fireEvent.change(screen.getByPlaceholderText(/script over/i), {
      target: { value: '"hi"' },
    });
    expect(latest).not.toBeNull();
    expect(latest!.verifiedFor).toBeNull();
  });

  it("has no separate verify button — the proof rides the parent's save", () => {
    render(<ScriptStepEditor variables={[]} varValues={{}} onChange={() => {}} />);
    expect(screen.queryByRole("button", { name: /verify/i })).toBeNull();
    expect(screen.queryByRole("button", { name: /verifying/i })).toBeNull();
    // Generate is the only action in the panel.
    expect(screen.getByRole("button", { name: /generate/i })).toBeInTheDocument();
  });

  it("the parent can prove the script through the ref", async () => {
    const ref = createRef<ScriptStepEditorHandle>();
    render(<ScriptStepEditor ref={ref} variables={[]} varValues={LIVE_VARS} onChange={() => {}} />);
    fireEvent.change(screen.getByPlaceholderText(/script over/i), {
      target: { value: '"hi"' },
    });
    const proof = await ref.current!.verify();
    expect(proof.ok).toBe(true);
    expect(proof.hash).toBe("abc123");
    // The variable bridge: earlier steps' live values ride the proof call.
    expect(service.verifyScriptSource).toHaveBeenCalledWith(
      '"hi"',
      LIVE_VARS,
      undefined,
      undefined,
      undefined,
    );
    expect(await screen.findByText(/Verified —/)).toBeInTheDocument();
  });

  it("a failed proof names the honest reason", async () => {
    service.verifyScriptSource.mockResolvedValueOnce({
      ok: false,
      error: "Function not found: frobnicate",
      errorCode: "SCRIPT_RUNTIME",
    });
    const ref = createRef<ScriptStepEditorHandle>();
    render(<ScriptStepEditor ref={ref} variables={[]} varValues={{}} onChange={() => {}} />);
    fireEvent.change(screen.getByPlaceholderText(/script over/i), {
      target: { value: "frobnicate()" },
    });
    const proof = await ref.current!.verify();
    expect(proof.ok).toBe(false);
    expect(proof.error).toMatch(/frobnicate/);
    expect(await screen.findByRole("alert")).toHaveTextContent(/frobnicate/);
  });

  it("editing after a proof invalidates it", async () => {
    let latest: ScriptFragment | null = null;
    const ref = createRef<ScriptStepEditorHandle>();
    render(
      <ScriptStepEditor
        ref={ref}
        variables={[]}
        varValues={{}}
        onChange={(frag) => {
          latest = frag;
        }}
      />,
    );
    fireEvent.change(screen.getByPlaceholderText(/script over/i), {
      target: { value: '"hi"' },
    });
    await ref.current!.verify();
    await waitFor(() => expect(latest!.verifiedFor).toBe('"hi"'));
    fireEvent.change(screen.getByPlaceholderText(/script over/i), {
      target: { value: '"hi" + "!"' },
    });
    expect(latest!.verifiedFor).toBeNull();
    expect(await screen.findByText(/edited since it was proved/i)).toBeInTheDocument();
  });

  it("generating loads the AI draft unverified, with the variable catalog", async () => {
    let latest: ScriptFragment | null = null;
    render(
      <ScriptStepEditor
        variables={["pageHtml"]}
        varValues={LIVE_VARS}
        onChange={(frag) => {
          latest = frag;
        }}
      />,
    );
    fireEvent.change(screen.getByPlaceholderText(/plain english/i), {
      target: { value: "Say hi" },
    });
    fireEvent.click(screen.getByRole("button", { name: /generate/i }));
    await waitFor(() => expect(service.generateScriptSource).toHaveBeenCalled());
    // Real variable names AND their full live values reach the model — the
    // Rust side builds the structural catalog (a 120-char slice here is what
    // made models call the page "truncated").
    expect(service.generateScriptSource).toHaveBeenCalledWith(
      "Say hi",
      LIVE_VARS,
      undefined,
      undefined,
      undefined,
      {
        currentSource: undefined,
        mode: "create",
        history: [],
        lastError: undefined,
        batchMode: false,
      },
    );
    expect(latest!.source).toBe('"gen"');
    expect(latest!.verifiedFor).toBeNull();
  });

  it("enables per-row batch mode without touching old scripts", () => {
    let latest: ScriptFragment | null = null;
    render(
      <ScriptStepEditor
        variables={[]}
        varValues={{}}
        onChange={(frag) => {
          latest = frag;
        }}
      />,
    );
    fireEvent.click(screen.getByLabelText(/run this recipe once for each row/i));
    expect(screen.getByRole("button", { name: /choose rows file/i })).toBeInTheDocument();
    expect(latest!.batch).toMatchObject({ filePath: "", rowVar: "row" });
  });

  it("refines the current draft without making the user paste it", async () => {
    let latest: ScriptFragment | null = null;
    service.generateScriptSource.mockResolvedValueOnce({
      source: '"refined"',
      syntaxOk: true,
      verified: true,
      output: "refined",
      hash: "hash-refined",
    });
    render(
      <ScriptStepEditor
        initialSource={'"first"'}
        variables={[]}
        varValues={{}}
        onChange={(frag) => {
          latest = frag;
        }}
      />,
    );
    fireEvent.change(screen.getByLabelText(/describe the script change/i), {
      target: { value: "now do all rows" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^refine$/i }));
    await waitFor(() => expect(service.generateScriptSource).toHaveBeenCalled());
    expect(service.generateScriptSource).toHaveBeenLastCalledWith(
      "now do all rows",
      {},
      undefined,
      undefined,
      undefined,
      {
        currentSource: '"first"',
        mode: "refine",
        history: [],
        lastError: undefined,
        batchMode: false,
      },
    );
    await waitFor(() => expect(latest!.source).toBe('"refined"'));
    expect(await screen.findByTestId("script-history")).toHaveTextContent(/now do all rows/);
  });

  it("a verified generation marks the draft verified immediately", async () => {
    let latest: ScriptFragment | null = null;
    service.generateScriptSource.mockResolvedValueOnce({
      source: '"proven"',
      syntaxOk: true,
      verified: true,
      output: "proven-out",
      hash: "hash999",
      attempts: 2,
    });
    render(
      <ScriptStepEditor
        variables={[]}
        varValues={{}}
        onChange={(frag) => {
          latest = frag;
        }}
      />,
    );
    fireEvent.change(screen.getByPlaceholderText(/plain english/i), {
      target: { value: "Say hi" },
    });
    fireEvent.click(screen.getByRole("button", { name: /generate/i }));
    await waitFor(() => expect(latest!.verifiedFor).toBe('"proven"'));
    expect(latest!.hash).toBe("hash999");
    expect(await screen.findByText(/Verified —/)).toBeInTheDocument();
  });

  it("shows one field for a new variable, never the same name twice", () => {
    render(<ScriptStepEditor variables={["existing"]} varValues={{}} onChange={() => {}} />);
    expect(screen.getByPlaceholderText("New variable name")).toBeInTheDocument();
    expect(screen.queryByPlaceholderText("or new name")).toBeNull();
    // Selecting an existing variable hides the new-name input; the name is
    // shown only once, in the select.
    fireEvent.change(screen.getByLabelText("Save result into variable"), {
      target: { value: "existing" },
    });
    expect(screen.queryByPlaceholderText("New variable name")).toBeNull();
    expect(screen.getByDisplayValue("existing")).toBeInTheDocument();
  });

  it("discloses AI use and the no-provider state", async () => {
    render(<ScriptStepEditor variables={[]} varValues={{}} onChange={() => {}} />);
    expect(await screen.findByTestId("script-ai-note")).toHaveTextContent(/Generate uses AI/);
    expect(await screen.findByTestId("script-ai-note")).toHaveTextContent(/always free/);
  });

  it("shows in-scope variables with sizes, flagging empty ones", () => {
    render(
      <ScriptStepEditor
        variables={["page_source", "missing"]}
        varValues={{ page_source: "<html>hi</html>" }}
        onChange={() => {}}
      />,
    );
    const scope = screen.getByTestId("script-scope");
    expect(scope).toHaveTextContent(/page_source \(15 chars\)/);
    expect(scope).toHaveTextContent(/missing \(empty — run the extract first\)/);
  });

  it("explains that no variables is fine for saved-file cleaning", () => {
    render(<ScriptStepEditor variables={[]} varValues={{}} onChange={() => {}} />);
    const note = screen.getByTestId("script-no-scope");
    expect(note).toHaveTextContent(/No run variables/);
    expect(note).toHaveTextContent(/parse_csv/);
  });
});
