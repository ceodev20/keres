import { beforeEach, describe, expect, it, vi } from "vitest";

import { adoptReplayFinalPage } from "./humanRecording";
import { listPages } from "./session";

vi.mock("./session", () => ({ listPages: vi.fn() }));

const pages = [
  { pageId: "page_old", url: "https://a.example/", title: "A" },
  { pageId: "page_new", url: "https://b.example/inbox", title: "Inbox" },
];

function draft() {
  return {
    varValues: { keep: "1" },
    tabNames: { page_old: "start" } as Record<string, string>,
    registerTab: vi.fn(),
    setActivePageId: vi.fn(),
    setVarValues: vi.fn(),
  };
}

describe("adoptReplayFinalPage — continue where the run left off", () => {
  beforeEach(() => {
    vi.mocked(listPages).mockReset();
    vi.mocked(listPages).mockResolvedValue(pages as never);
  });

  it("adopts the final tab, registers unknown names, refreshes values", async () => {
    const d = draft();
    const name = await adoptReplayFinalPage({
      sessionId: "sess_1",
      finalPageId: "page_new",
      variables: { email: "a@b.c" },
      varValues: d.varValues,
      tabNames: d.tabNames,
      registerTab: d.registerTab,
      setActivePageId: d.setActivePageId,
      setVarValues: d.setVarValues,
    });
    expect(name).toBe("Inbox");
    expect(d.registerTab).toHaveBeenCalledWith("page_new", "Inbox");
    expect(d.setActivePageId).toHaveBeenCalledWith("page_new");
    expect(d.setVarValues).toHaveBeenCalledWith({ keep: "1", email: "a@b.c" });
  });

  it("keeps known tab names and skips re-registration", async () => {
    const d = draft();
    const name = await adoptReplayFinalPage({
      sessionId: "sess_1",
      finalPageId: "page_old",
      variables: null,
      varValues: d.varValues,
      tabNames: d.tabNames,
      registerTab: d.registerTab,
      setActivePageId: d.setActivePageId,
      setVarValues: d.setVarValues,
    });
    expect(name).toBe("start");
    expect(d.registerTab).not.toHaveBeenCalled();
    expect(d.setActivePageId).toHaveBeenCalledWith("page_old");
  });

  it("returns null when the final tab is gone or unreachable", async () => {
    const d = draft();
    expect(
      await adoptReplayFinalPage({
        sessionId: "sess_1",
        finalPageId: "page_gone",
        variables: null,
        varValues: d.varValues,
        tabNames: d.tabNames,
        registerTab: d.registerTab,
        setActivePageId: d.setActivePageId,
        setVarValues: d.setVarValues,
      }),
    ).toBeNull();
    expect(d.setActivePageId).not.toHaveBeenCalled();

    vi.mocked(listPages).mockRejectedValueOnce(new Error("gone"));
    expect(
      await adoptReplayFinalPage({
        sessionId: "sess_1",
        finalPageId: "page_new",
        variables: null,
        varValues: d.varValues,
        tabNames: d.tabNames,
        registerTab: d.registerTab,
        setActivePageId: d.setActivePageId,
        setVarValues: d.setVarValues,
      }),
    ).toBeNull();
  });

  it("still refreshes values when there is no page to adopt", async () => {
    const d = draft();
    const name = await adoptReplayFinalPage({
      sessionId: null,
      finalPageId: null,
      variables: { email: "a@b.c" },
      varValues: d.varValues,
      tabNames: d.tabNames,
      registerTab: d.registerTab,
      setActivePageId: d.setActivePageId,
      setVarValues: d.setVarValues,
    });
    expect(name).toBeNull();
    expect(d.setVarValues).toHaveBeenCalledWith({ keep: "1", email: "a@b.c" });
    expect(listPages).not.toHaveBeenCalled();
  });
});
