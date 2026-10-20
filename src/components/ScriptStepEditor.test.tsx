import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ScriptStepEditor, type ScriptFragment } from "./ScriptStepEditor";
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

  it("verify success marks the exact source verified, with live values in scope", async () => {
    let latest: ScriptFragment | null = null;
    render(
      <ScriptStepEditor
        variables={[]}
        varValues={LIVE_VARS}
        onChange={(frag) => {
          latest = frag;
        }}
      />,
    );
    fireEvent.change(screen.getByPlaceholderText(/script over/i), {
      target: { value: '"hi"' },
    });
    fireEvent.click(screen.getByRole("button", { name: /verify now/i }));
    await waitFor(() => expect(service.verifyScriptSource).toHaveBeenCalled());
    // The variable bridge: earlier steps' live values ride the verify call.
    expect(service.verifyScriptSource).toHaveBeenCalledWith('"hi"', LIVE_VARS);
    expect(latest!.verifiedFor).toBe('"hi"');
    expect(latest!.hash).toBe("abc123");
    expect(await screen.findByText(/Verified —/)).toBeInTheDocument();
  });

  it("editing after verify invalidates the proof", async () => {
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
    fireEvent.change(screen.getByPlaceholderText(/script over/i), {
      target: { value: '"hi"' },
    });
    fireEvent.click(screen.getByRole("button", { name: /verify now/i }));
    await waitFor(() => expect(latest!.verifiedFor).toBe('"hi"'));
    fireEvent.change(screen.getByPlaceholderText(/script over/i), {
      target: { value: '"hi" + "!"' },
    });
    expect(latest!.verifiedFor).toBeNull();
    expect(await screen.findByText(/verify again/i)).toBeInTheDocument();
  });

  it("verify failure surfaces the honest reason", async () => {
    service.verifyScriptSource.mockResolvedValueOnce({
      ok: false,
      error: "Function not found: frobnicate",
      errorCode: "SCRIPT_RUNTIME",
    });
    render(<ScriptStepEditor variables={[]} varValues={{}} onChange={() => {}} />);
    fireEvent.change(screen.getByPlaceholderText(/script over/i), {
      target: { value: "frobnicate()" },
    });
    fireEvent.click(screen.getByRole("button", { name: /verify now/i }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/frobnicate/);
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
    expect(service.generateScriptSource).toHaveBeenCalledWith("Say hi", LIVE_VARS);
    expect(latest!.source).toBe('"gen"');
    expect(latest!.verifiedFor).toBeNull();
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
});
