import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

const createAlertOnlyWatchTask = vi.fn();

vi.mock("../services/watchTask", () => ({
  createAlertOnlyWatchTask: (...args: unknown[]) => createAlertOnlyWatchTask(...args),
}));

vi.mock("../hooks/useDeveloperMode", () => ({
  useDeveloperMode: () => false,
}));

import { WatchAreaDialog } from "./WatchAreaDialog";

const area = {
  selector: "#feed",
  text: "Latest updates",
  itemCount: 12,
  itemTag: "article",
  keyAttribute: "href",
  sampleKey: "/one",
  pageUrl: "https://example.test/inbox",
  itemSelector: ":scope > article",
  samples: ["First item", "Second item"],
};

describe("WatchAreaDialog", () => {
  it("starts a custom alert without asking for browser or page again", async () => {
    createAlertOnlyWatchTask.mockResolvedValue({ id: "task_1", name: "Watch: Latest updates" });
    const onStarted = vi.fn();
    render(
      <WatchAreaDialog
        open
        profileId="profile_1"
        pageUrl="https://example.test/inbox"
        area={area}
        onClose={vi.fn()}
        onStarted={onStarted}
      />,
    );

    expect(screen.queryByLabelText("Browser")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Page")).not.toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "New listing: {{event_text}}" },
    });
    fireEvent.click(screen.getByRole("button", { name: /start watching/i }));

    await waitFor(() => expect(createAlertOnlyWatchTask).toHaveBeenCalled());
    const args = createAlertOnlyWatchTask.mock.calls[0][0];
    expect(args.message).toBe("New listing: {{event_text}}");
    expect(args.watch.itemSelector).toBe(":scope > article");
    expect(args.watch.health.reloadAfterMinutes).toBe(5);
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
  });
});
