import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { Button } from "./Button";
import { Badge, StatusDot } from "./Badge";
import { ConfirmDialog } from "./ConfirmDialog";
import { Modal, Drawer } from "./Overlay";
import { Tabs } from "./Tabs";
import { Toaster } from "./Toast";
import { Switch } from "./Input";

describe("ui primitives", () => {
  it("renders button variants with accessible focus", () => {
    render(
      <div>
        <Button>Primary</Button>
        <Button variant="secondary">Secondary</Button>
        <Button variant="danger" disabled>
          Danger
        </Button>
      </div>,
    );

    expect(screen.getByRole("button", { name: "Primary" }).className).toContain(
      "bg-brand-gradient",
    );
    expect(screen.getByRole("button", { name: "Secondary" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Danger" })).toBeDisabled();
  });

  it("renders badges and status dots", () => {
    render(
      <div>
        <Badge tone="success">Ready</Badge>
        <StatusDot state="ok" label="Running" />
      </div>,
    );

    expect(screen.getByText("Ready")).toBeInTheDocument();
    expect(screen.getByText("Running")).toBeInTheDocument();
  });

  it("traps focus in modals and ignores accidental backdrop clicks", () => {
    const onClose = vi.fn();
    render(
      <Modal open onClose={onClose} title="Confirm">
        <button type="button">Inside</button>
      </Modal>,
    );

    expect(screen.getByTestId("modal")).toBeInTheDocument();
    // Focus lands on the first focusable control (the header close button).
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();

    fireEvent.click(screen.getByTestId("modal-backdrop"));
    expect(onClose).not.toHaveBeenCalled();

    fireEvent.keyDown(document, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("does not render a closed modal", () => {
    render(
      <Modal open={false} onClose={() => undefined} title="Hidden">
        Nothing
      </Modal>,
    );
    expect(screen.queryByTestId("modal")).not.toBeInTheDocument();
  });

  it("keeps focus in inputs across parent re-renders while typing", () => {
    function Wrapper() {
      const [value, setValue] = useState("");
      const [unrelated, setUnrelated] = useState(0);
      return (
        <div>
          <button type="button" onClick={() => setUnrelated((n) => n + 1)}>
            Bump {unrelated}
          </button>
          <Modal open onClose={() => undefined} title="Type here" footer={null}>
            <input
              aria-label="Profile name"
              value={value}
              onChange={(event) => setValue(event.target.value)}
            />
          </Modal>
        </div>
      );
    }
    render(<Wrapper />);

    const input = screen.getByLabelText("Profile name");
    input.focus();
    expect(input).toHaveFocus();

    // Each keystroke re-renders the wrapper with a fresh inline onClose;
    // the trap must stay armed without yanking focus back to the header.
    fireEvent.change(input, { target: { value: "C" } });
    expect(input).toHaveFocus();
    fireEvent.change(input, { target: { value: "Cl" } });
    expect(input).toHaveFocus();
    expect(input).toHaveValue("Cl");

    // Unrelated parent state changes must not steal focus either.
    fireEvent.click(screen.getByRole("button", { name: /Bump/ }));
    expect(input).toHaveFocus();
  });

  it("renders drawers with a close affordance", () => {
    const onClose = vi.fn();
    render(
      <Drawer open onClose={onClose} title="Edit">
        Content
      </Drawer>,
    );

    expect(screen.getByTestId("drawer")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("drawer-backdrop"));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("switches tab content", () => {
    render(
      <Tabs
        testId="tabs"
        items={[
          { id: "a", label: "First", content: <p>Alpha</p> },
          { id: "b", label: "Second", content: <p>Beta</p> },
        ]}
      />,
    );

    expect(screen.getByText("Alpha")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("tab", { name: "Second" }));
    expect(screen.getByText("Beta")).toBeInTheDocument();
    expect(screen.queryByText("Alpha")).not.toBeInTheDocument();
  });

  it("fires toasts with role semantics and dismisses them", async () => {
    const { useToastStore } = await import("./toastStore");
    render(<Toaster />);

    act(() => {
      useToastStore.getState().push("success", "Profile created");
      useToastStore.getState().push("error", "Launch failed");
    });

    expect(screen.getAllByTestId("toast")).toHaveLength(2);
    expect(screen.getByRole("alert")).toHaveTextContent("Launch failed");
    expect(screen.getByRole("status")).toHaveTextContent("Profile created");

    fireEvent.click(screen.getAllByRole("button", { name: "Dismiss notification" })[0]);
    await waitFor(() => expect(screen.getAllByTestId("toast")).toHaveLength(1));
    expect(screen.getByTestId("toast")).toHaveTextContent("Launch failed");
  });

  it("confirm dialog wires cancel and confirm", () => {
    const onConfirm = vi.fn();
    const onClose = vi.fn();
    render(
      <ConfirmDialog
        open
        onClose={onClose}
        onConfirm={onConfirm}
        title="Delete profile?"
        message="This cannot be undone."
        confirmLabel="Delete permanently"
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Delete permanently" }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("switch toggles through clicks with aria state", () => {
    let checked = false;
    const onChange = (next: boolean) => {
      checked = next;
    };
    render(<Switch checked={checked} onChange={onChange} label="Headless" />);

    const control = screen.getByRole("switch", { name: "Headless" });
    expect(control).toHaveAttribute("aria-checked", "false");
    fireEvent.click(control);
    expect(checked).toBe(true);
  });
});
