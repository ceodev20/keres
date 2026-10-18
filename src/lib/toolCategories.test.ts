import { describe, expect, it } from "vitest";

import {
  ADD_PICKER_KINDS,
  ADVANCED_TOOL_KINDS,
  KIND_LABEL,
  LEGACY_HIDDEN_KINDS,
  LOGIC_PICKER_KINDS,
  STANDARD_TOOL_KINDS,
  TOOL_KINDS,
} from "./humanFlow";
import type { HumanStepKind } from "../types";

describe("add-step tools list", () => {
  it("splits cleanly into standard + advanced, legacy file kinds hidden", () => {
    expect(new Set(TOOL_KINDS).size).toBe(TOOL_KINDS.length);
    expect([...STANDARD_TOOL_KINDS, ...ADVANCED_TOOL_KINDS].sort()).toEqual(
      [...TOOL_KINDS].sort(),
    );
    expect(
      STANDARD_TOOL_KINDS.filter((k) => ADVANCED_TOOL_KINDS.includes(k)),
    ).toEqual([]);
    const labeled = Object.keys(KIND_LABEL) as HumanStepKind[];
    const expected = labeled.filter((k) => !LEGACY_HIDDEN_KINDS.includes(k));
    expect([...TOOL_KINDS].sort()).toEqual([...expected].sort());
    // The legacy file kinds stay labeled (old recordings describe fine)
    // but appear in no picker.
    for (const kind of LEGACY_HIDDEN_KINDS) {
      expect(TOOL_KINDS).not.toContain(kind);
      expect(KIND_LABEL[kind]).toBeTruthy();
    }
  });

  it("keeps the smart pair adjacent: AI decides, Script, Run flow", () => {
    for (const kind of ["ai", "script", "runRecording"] as HumanStepKind[]) {
      expect(STANDARD_TOOL_KINDS).toContain(kind);
    }
    expect(TOOL_KINDS.indexOf("script")).toBe(TOOL_KINDS.indexOf("ai") + 1);
    expect(TOOL_KINDS.indexOf("runRecording")).toBe(TOOL_KINDS.indexOf("script") + 1);
  });

  it("orders everyday actions before power tools", () => {
    for (const kind of ["click", "fill", "navigate", "extract"] as HumanStepKind[]) {
      expect(TOOL_KINDS.indexOf(kind)).toBeLessThan(TOOL_KINDS.indexOf("ai"));
    }
    for (const kind of ["if", "loop", "setVariable", "transform", "restart"] as HumanStepKind[]) {
      expect(ADVANCED_TOOL_KINDS).toContain(kind);
      expect(STANDARD_TOOL_KINDS).not.toContain(kind);
    }
  });

  it("pickers only offer buildable tools, never dead ends", () => {
    // Add sheet: Transform is promote-only (created by the promote pass,
    // never by hand). AI decides, Conditions and Extract route to their
    // dedicated editors from the picker — one entry point, no duplicates.
    expect(ADD_PICKER_KINDS).not.toContain("transform");
    for (const kind of ["ai", "if", "extract", "script", "runRecording"] as HumanStepKind[]) {
      expect(ADD_PICKER_KINDS).toContain(kind);
    }
    // Branch actions: repeats steer the top-level loop, nested checks no-op.
    for (const kind of ["if", "loop", "loopEnd", "transform"] as HumanStepKind[]) {
      expect(LOGIC_PICKER_KINDS).not.toContain(kind);
    }
    // Everything new is in conditions: script, run flow, extract, upload.
    for (const kind of ["script", "runRecording", "extract", "upload"] as HumanStepKind[]) {
      expect(LOGIC_PICKER_KINDS).toContain(kind);
    }
    for (const kind of [...ADD_PICKER_KINDS, ...LOGIC_PICKER_KINDS]) {
      expect(TOOL_KINDS).toContain(kind);
    }
  });

  it("groups every picker tool into exactly one of Standard / Advanced", () => {
    for (const kind of [...ADD_PICKER_KINDS, ...LOGIC_PICKER_KINDS]) {
      const inStandard = STANDARD_TOOL_KINDS.includes(kind);
      const inAdvanced = ADVANCED_TOOL_KINDS.includes(kind);
      expect(inStandard !== inAdvanced).toBe(true);
    }
    expect(STANDARD_TOOL_KINDS).toContain("extract");
    expect(ADVANCED_TOOL_KINDS).toContain("if");
  });
});
