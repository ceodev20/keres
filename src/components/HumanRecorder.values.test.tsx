import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { AgentStepSheet, ValueAssist, VariableSelect } from "./HumanRecorder";

vi.mock("../services/humanRecording", () => ({}));
vi.mock("../services/agent", () => ({
  providerStatus: vi.fn(async () => [
    { providerId: "test", displayName: "TestAI", configured: true, models: [] },
  ]),
}));

describe("AgentStepSheet", () => {
  it("offers a simple condition, a Smart step, and a live AI step", async () => {
    const onAi = vi.fn();
    const onCondition = vi.fn();
    render(
      <AgentStepSheet
        onAdd={() => undefined}
        onClose={() => undefined}
        variables={[]}
        varValues={{}}
        onAi={onAi}
        onCondition={onCondition}
      />,
    );
    expect(await screen.findByTestId("agent-provider-line")).toHaveTextContent("Connected: TestAI");
    expect(screen.getByTestId("agent-choose-script")).toHaveTextContent("replays it free");
    expect(screen.getByTestId("agent-choose-ai")).toHaveTextContent("thinks every run");
    fireEvent.click(screen.getByTestId("agent-choose-condition"));
    expect(onCondition).toHaveBeenCalled();
    fireEvent.click(screen.getByTestId("agent-choose-ai"));
    expect(onAi).toHaveBeenCalled();
  });
});

describe("VariableSelect", () => {
  it("shows a freshly created name even before it exists in any step", () => {
    // The reported bug: creating "password" for a second column looked like
    // the field never updated, because the name was not in the options.
    render(<VariableSelect value="password" onChange={() => undefined} variables={["username"]} />);
    const select = screen.getByRole("combobox") as HTMLSelectElement;
    expect(select.value).toBe("password");
    expect(screen.getByRole("option", { name: "password" })).toBeTruthy();
  });

  it("creates a new name through the + Create flow", () => {
    const onChange = vi.fn();
    render(<VariableSelect value="" onChange={onChange} variables={["username"]} />);
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "__new__" } });
    fireEvent.change(screen.getByPlaceholderText("New variable name"), {
      target: { value: "password" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Use" }));
    expect(onChange).toHaveBeenCalledWith("password");
  });
});

describe("ValueAssist", () => {
  it("inserts a saved value as a token", () => {
    const onInsertVar = vi.fn();
    render(<ValueAssist variables={["username"]} onInsertVar={onInsertVar} />);
    fireEvent.change(screen.getByLabelText("Insert a saved value"), {
      target: { value: "username" },
    });
    expect(onInsertVar).toHaveBeenCalledWith("username");
  });

  it("offers the live clipboard token", () => {
    const onInsertVar = vi.fn();
    render(<ValueAssist variables={["username"]} onInsertVar={onInsertVar} />);
    fireEvent.change(screen.getByLabelText("Insert a saved value"), {
      target: { value: "clipboard" },
    });
    expect(onInsertVar).toHaveBeenCalledWith("clipboard");
  });

  it("always shows — the clipboard token needs no saved values", () => {
    const onInsertVar = vi.fn();
    render(<ValueAssist variables={[]} onInsertVar={onInsertVar} />);
    fireEvent.change(screen.getByLabelText("Insert a saved value"), {
      target: { value: "clipboard" },
    });
    expect(onInsertVar).toHaveBeenCalledWith("clipboard");
  });
});
