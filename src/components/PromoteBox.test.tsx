import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { PromoteBox } from "./HumanRecordingsPanel";
import type { PromotedCandidate } from "../types";

const mock = vi.hoisted(() => ({
  preview: vi.fn(),
  apply: vi.fn(),
  load: vi.fn(),
}));

vi.mock("../services/humanRecording", async (importOriginal) => {
  const original = await importOriginal<typeof import("../services/humanRecording")>();
  return {
    ...original,
    promotePreview: mock.preview,
    promoteApply: mock.apply,
  };
});

vi.mock("../stores/humanRecordingStore", () => ({
  useHumanRecordingStore: Object.assign(vi.fn(), {
    getState: () => ({ load: mock.load }),
  }),
}));

const candidate: PromotedCandidate = {
  stepSeq: 2,
  convertible: true,
  reason: "",
  steps: [
    {
      step: { kind: "click", url: null, selector: "#go", locator: null },
      origin: "Runs free",
    },
    {
      step: { kind: "transform", variable: "__cache_2_1" },
      origin: "Cleans: trim",
      transform: { op: "trim", args: ["{{topics}}"] },
    },
  ],
};

describe("PromoteBox", () => {
  it("previews provenance per step and applies the cached copy", async () => {
    mock.preview.mockResolvedValue([candidate]);
    mock.apply.mockResolvedValue({ recordingId: "hrec_2", name: "task6 (cached)", steps: 4 });
    render(<PromoteBox recordingId="hrec_1" />);

    fireEvent.click(screen.getByTestId("promote-preview-hrec_1"));
    await waitFor(() => {
      expect(screen.getByTestId("promote-preview-box-hrec_1")).toBeTruthy();
    });
    // Provenance is inspectable: constants vs live re-reads vs cleanups.
    expect(screen.getByText("Runs free")).toBeTruthy();
    expect(screen.getByText("Cleans: trim")).toBeTruthy();

    fireEvent.click(screen.getByTestId("promote-apply-hrec_1-2"));
    await waitFor(() => {
      expect(mock.apply).toHaveBeenCalledWith("hrec_1", 2);
      expect(mock.load).toHaveBeenCalled();
    });
  });

  it("skips malformed steps instead of crashing the preview", async () => {
    mock.preview.mockResolvedValue([
      {
        stepSeq: 2,
        convertible: true,
        reason: "",
        steps: [null, { step: null, origin: "x" }, candidate.steps[0]],
      },
    ]);
    render(<PromoteBox recordingId="hrec_1" />);
    fireEvent.click(screen.getByTestId("promote-preview-hrec_1"));
    await waitFor(() => {
      expect(screen.getByTestId("promote-preview-box-hrec_1")).toBeTruthy();
    });
    expect(screen.getByText("Runs free")).toBeTruthy();
  });

  it("explains AI steps that must stay live", async () => {
    mock.preview.mockResolvedValue([
      { stepSeq: 3, convertible: false, reason: "that judgment stays live.", steps: [] },
    ]);
    render(<PromoteBox recordingId="hrec_9" />);
    fireEvent.click(screen.getByTestId("promote-preview-hrec_9"));
    await waitFor(() => {
      expect(screen.getByText(/stays AI-driven/)).toBeTruthy();
    });
  });
});
