import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { HighPriorityNotice } from "./HighPriorityNotice";
import { NotificationBell } from "./NotificationBell";
import { resetNotificationStore, useNotificationStore } from "../stores/notificationStore";
import type { BroadcastFeedItem } from "../types";

const service = vi.hoisted(() => ({
  refreshNotifications: vi.fn(async () => [] as BroadcastFeedItem[]),
  markNotificationSeen: vi.fn(async () => undefined),
  markAllNotificationsSeen: vi.fn(async () => undefined),
  dismissNotification: vi.fn(async () => undefined),
  tryOpenExternalUrl: vi.fn(async () => true),
}));

vi.mock("../services/notifications", () => service);
vi.mock("../services/opener", () => ({ tryOpenExternalUrl: service.tryOpenExternalUrl }));

function item(overrides: Partial<BroadcastFeedItem> = {}): BroadcastFeedItem {
  return {
    id: "bc_1",
    title: "Maintenance Sunday",
    body: "The account server pauses for 10 minutes.",
    priority: "normal",
    audiences: [],
    link: null,
    createdAtMs: Date.now() - 3_600_000,
    seen: false,
    dismissed: false,
    ...overrides,
  };
}

describe("NotificationBell", () => {
  beforeEach(() => {
    resetNotificationStore();
    Object.values(service).forEach((fn) => (fn as ReturnType<typeof vi.fn>).mockClear());
  });

  it("shows no badge when everything is read", () => {
    useNotificationStore.setState({
      items: [item({ seen: true })],
      unreadCount: 0,
      pendingHigh: null,
    });
    render(<NotificationBell />);
    expect(screen.getByTestId("notification-bell")).toHaveAttribute("aria-label", "Announcements");
    expect(screen.queryByTestId("notification-badge")).not.toBeInTheDocument();
  });

  it("badges the unread count and opens the feed", async () => {
    useNotificationStore.setState({
      items: [item({ id: "a" }), item({ id: "b", title: "Second" })],
      unreadCount: 2,
      pendingHigh: null,
    });
    render(<NotificationBell />);
    expect(screen.getByTestId("notification-badge")).toHaveTextContent("2");
    fireEvent.click(screen.getByTestId("notification-bell"));
    expect(screen.getByTestId("notification-panel")).toBeInTheDocument();
    expect(screen.getByTestId("notification-item-a")).toHaveTextContent("Maintenance Sunday");
  });

  it("marks one item read on click and all via the button", async () => {
    useNotificationStore.setState({
      items: [item({ id: "a" }), item({ id: "b", title: "Second" })],
      unreadCount: 2,
      pendingHigh: null,
    });
    render(<NotificationBell />);
    fireEvent.click(screen.getByTestId("notification-bell"));
    fireEvent.click(screen.getByTestId("notification-item-a"));
    await waitFor(() => expect(service.markNotificationSeen).toHaveBeenCalledWith("a"));
    fireEvent.click(screen.getByTestId("notification-mark-all"));
    await waitFor(() => expect(service.markAllNotificationsSeen).toHaveBeenCalledWith(["b"]));
  });

  it("shows the caught-up empty state", () => {
    useNotificationStore.setState({ items: [], unreadCount: 0, pendingHigh: null });
    render(<NotificationBell />);
    fireEvent.click(screen.getByTestId("notification-bell"));
    expect(screen.getByText(/all caught up/i)).toBeInTheDocument();
  });
});

describe("HighPriorityNotice", () => {
  beforeEach(() => {
    resetNotificationStore();
    Object.values(service).forEach((fn) => (fn as ReturnType<typeof vi.fn>).mockClear());
  });

  it("stays hidden without a pending high-priority item", () => {
    useNotificationStore.setState({
      items: [item({ priority: "normal" })],
      unreadCount: 1,
      pendingHigh: null,
    });
    render(<HighPriorityNotice />);
    expect(screen.queryByTestId("high-priority-notice")).not.toBeInTheDocument();
  });

  it("pops the modal and dismisses in one click", async () => {
    const high = item({ id: "h", priority: "high", title: "Action needed" });
    useNotificationStore.setState({ items: [high], unreadCount: 1, pendingHigh: high });
    render(<HighPriorityNotice />);
    expect(screen.getByTestId("high-priority-notice")).toHaveTextContent("Action needed");
    fireEvent.click(screen.getByTestId("high-priority-got-it"));
    await waitFor(() => expect(service.dismissNotification).toHaveBeenCalledWith("h"));
  });

  it("opens the follow-up link without dismissing", async () => {
    const high = item({ id: "h", priority: "high", link: "https://example.test/notes" });
    useNotificationStore.setState({ items: [high], unreadCount: 1, pendingHigh: high });
    render(<HighPriorityNotice />);
    fireEvent.click(screen.getByText("Learn more"));
    await waitFor(() =>
      expect(service.tryOpenExternalUrl).toHaveBeenCalledWith("https://example.test/notes"),
    );
    expect(service.dismissNotification).not.toHaveBeenCalled();
  });
});
