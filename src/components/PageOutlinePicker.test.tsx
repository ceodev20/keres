import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

const watchOutline = vi.fn();
const pickWatchArea = vi.fn();
const releaseWatchPreview = vi.fn();

vi.mock("../services/watch", () => ({
  watchOutline: (...args: unknown[]) => watchOutline(...args),
  pickWatchArea: (...args: unknown[]) => pickWatchArea(...args),
  releaseWatchPreview: (...args: unknown[]) => releaseWatchPreview(...args),
}));

import { PageOutlinePicker } from "./PageOutlinePicker";

describe("PageOutlinePicker", () => {
  it("shows suggested areas and chooses one", async () => {
    watchOutline.mockResolvedValue({
      pageUrl: "https://example.test/inbox",
      pageTitle: "Inbox",
      suggestions: ["outline_1"],
      nodes: [
        {
          id: "outline_1",
          label: "Chats list",
          description: "24 items",
          selector: "#chats",
          itemSelector: ":scope > li",
          itemCount: 24,
          stability: "stable",
          role: "list",
          tag: "ul",
          sample: "Latest message",
          depth: 1,
          suggested: true,
        },
      ],
    });
    const onChoose = vi.fn();
    render(
      <PageOutlinePicker
        open
        onClose={vi.fn()}
        profileId="profile_1"
        pageUrl="https://example.test/inbox"
        onChoose={onChoose}
      />,
    );

    expect(await screen.findByText("Chats list")).toBeInTheDocument();
    expect(screen.getByText("24 items")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("outline-choose-outline_1"));
    await waitFor(() => expect(onChoose).toHaveBeenCalled());
  });

  it("lets the user pick the exact area in the browser and carries item metadata", async () => {
    watchOutline.mockResolvedValue({
      pageUrl: "https://example.test/inbox",
      pageTitle: "Inbox",
      suggestions: [],
      nodes: [],
    });
    pickWatchArea.mockResolvedValue({
      selector: "#feed",
      tag: "div",
      text: "Feed",
      pageUrl: "https://example.test/inbox",
      itemCount: 12,
      itemSelector: ":scope > article",
      keyAttribute: "href",
      samples: ["First item", "Second item"],
    });
    const onChoose = vi.fn();
    render(
      <PageOutlinePicker
        open
        onClose={vi.fn()}
        profileId="profile_1"
        pageUrl="https://example.test/inbox"
        onChoose={onChoose}
      />,
    );

    fireEvent.click(await screen.findByTestId("outline-pick-on-page"));
    await waitFor(() =>
      expect(onChoose).toHaveBeenCalledWith(
        expect.objectContaining({
          selector: "#feed",
          itemSelector: ":scope > article",
          itemCount: 12,
        }),
        "static",
      ),
    );
  });
});
