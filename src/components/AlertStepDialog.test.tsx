import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { AlertStepDialog } from "./AlertStepDialog";

const pickElement = vi.hoisted(() => vi.fn());

vi.mock("../services/pagePicker", () => ({ pickElement }));

vi.mock("../stores/integrationStore", () => ({
  useIntegrationStore: (selector: (state: unknown) => unknown) =>
    selector({ accounts: [], load: vi.fn() }),
}));

describe("AlertStepDialog", () => {
  it("adds a Keres alert with the typed message", () => {
    const onAdd = vi.fn();
    render(
      <AlertStepDialog
        open
        onClose={vi.fn()}
        onAdd={onAdd}
        variables={["invoice_id"]}
      />,
    );
    fireEvent.change(screen.getByTestId("alert-step-message"), {
      target: { value: "Invoice {{invoice_id}} processed" },
    });
    fireEvent.click(screen.getByTestId("alert-step-add"));
    expect(onAdd).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: "notify",
        alert: expect.objectContaining({
          message: "Invoice {{invoice_id}} processed",
          remote: true,
          channels: [],
        }),
      }),
    );
  });

  it("reads a picked page value before sending the alert", async () => {
    const onAdd = vi.fn();
    pickElement.mockResolvedValue({
      selector: "#price",
      tag: "span",
      text: "Total price",
      role: null,
      name: null,
      href: null,
    });
    render(
      <AlertStepDialog
        open
        onClose={vi.fn()}
        onAdd={onAdd}
        variables={[]}
        sessionId="session_1"
        pageId="page_1"
      />,
    );
    fireEvent.click(screen.getByTestId("alert-step-pick-value"));
    await waitFor(() => expect(screen.getByText("Total price")).toBeInTheDocument());
    fireEvent.click(screen.getByTestId("alert-step-add"));
    const steps = onAdd.mock.calls[0][0];
    expect(Array.isArray(steps)).toBe(true);
    expect(steps[0]).toEqual(
      expect.objectContaining({
        kind: "extract",
        selector: "#price",
        variable: "total_price",
      }),
    );
    expect(steps[1]).toEqual(expect.objectContaining({ kind: "notify" }));
  });
});
