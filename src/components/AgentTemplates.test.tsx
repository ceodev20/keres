import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { GOAL_TEMPLATES, GoalTemplatePicker } from "./AgentTemplates";

describe("GoalTemplatePicker", () => {
  it("offers the forum-registration template with the emailnator flow", () => {
    const onPick = vi.fn();
    render(<GoalTemplatePicker onPick={onPick} />);
    const button = screen.getByTestId("goal-template-forum-registration");
    expect(button).toBeInTheDocument();
    fireEvent.click(button);
    expect(onPick).toHaveBeenCalledTimes(1);
    const picked = onPick.mock.calls[0][0];
    expect(picked.goal).toMatch(/emailnator/i);
    expect(picked.goal).toMatch(/nairaland/i);
    // googlemail-only, always fresh: never a +gmail alias, never reuse.
    expect(picked.goal).toMatch(/googlemail\.com/);
    expect(picked.goal).toMatch(/generate new/i);
    expect(picked.goal).toMatch(/never reuse/i);
  });

  it("ships three templates", () => {
    expect(GOAL_TEMPLATES).toHaveLength(3);
  });
});
