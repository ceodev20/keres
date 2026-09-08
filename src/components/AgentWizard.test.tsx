import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { ModelPicker } from "./AgentWizard";

const MODELS = [
  { id: "gemma4:31b" },
  { id: "deepseek-v4-flash" },
  { id: "claude-sonnet-4-5" },
  { id: "gpt-oss-120b" },
  { id: "llama-3.3-70b" },
  { id: "qwen3-32b" },
  { id: "mistral-large-3" },
  { id: "grok-4" },
];

describe("ModelPicker", () => {
  it("shows a disabled hint when the provider has no models yet", () => {
    render(<ModelPicker idPrefix="agent-model" models={[]} value="" onChange={() => undefined} />);
    const toggle = screen.getByTestId("agent-model-select");
    expect(toggle).toBeDisabled();
    expect(toggle).toHaveTextContent(/No models yet/);
  });

  it("opens the list, searches a large pool, and selects", () => {
    const onChange = vi.fn();
    render(<ModelPicker idPrefix="agent-model" models={MODELS} value="" onChange={onChange} />);
    fireEvent.click(screen.getByTestId("agent-model-select"));
    expect(screen.getByTestId("agent-model-search")).toBeInTheDocument();
    expect(screen.getByTestId("agent-model-list").children).toHaveLength(MODELS.length);

    fireEvent.change(screen.getByTestId("agent-model-search"), { target: { value: "deep" } });
    expect(screen.getByTestId("agent-model-option-deepseek-v4-flash")).toBeInTheDocument();
    expect(screen.queryByTestId("agent-model-option-grok-4")).not.toBeInTheDocument();

    fireEvent.click(screen.getByTestId("agent-model-option-deepseek-v4-flash"));
    expect(onChange).toHaveBeenCalledWith("deepseek-v4-flash");
    // The list closes after picking.
    expect(screen.queryByTestId("agent-model-list")).not.toBeInTheDocument();
  });

  it("says so honestly when nothing matches", () => {
    render(
      <ModelPicker idPrefix="agent-model" models={MODELS} value="" onChange={() => undefined} />,
    );
    fireEvent.click(screen.getByTestId("agent-model-select"));
    fireEvent.change(screen.getByTestId("agent-model-search"), { target: { value: "zzz" } });
    expect(screen.getByText(/No models match/)).toBeInTheDocument();
  });

  it("marks the current value and skips the search box for tiny lists", () => {
    render(
      <ModelPicker
        idPrefix="agent-model"
        models={MODELS.slice(0, 2)}
        value="gemma4:31b"
        onChange={() => undefined}
      />,
    );
    expect(screen.getByTestId("agent-model-select")).toHaveTextContent("gemma4:31b");
    fireEvent.click(screen.getByTestId("agent-model-select"));
    expect(screen.queryByTestId("agent-model-search")).not.toBeInTheDocument();
    expect(screen.getByTestId("agent-model-option-gemma4:31b")).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });

  it("offers an explicit Auto row that resolves to no preference", () => {
    const onChange = vi.fn();
    render(
      <ModelPicker
        idPrefix="human-model"
        allowAuto
        models={MODELS.slice(0, 2)}
        value=""
        onChange={onChange}
      />,
    );
    expect(screen.getByTestId("human-model-select")).toHaveTextContent(/Auto/);
    fireEvent.click(screen.getByTestId("human-model-select"));
    fireEvent.click(screen.getByTestId("human-model-option-auto"));
    expect(onChange).toHaveBeenCalledWith("");
  });

  it("offers Auto even when the provider reports no models", () => {
    render(
      <ModelPicker
        idPrefix="human-model"
        allowAuto
        models={[]}
        value=""
        onChange={() => undefined}
      />,
    );
    fireEvent.click(screen.getByTestId("human-model-select"));
    expect(screen.getByTestId("human-model-option-auto")).toBeInTheDocument();
  });
});
