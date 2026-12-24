import { describe, expect, it } from "vitest";
import { mergeStartMachineEnv } from "../src/cloud/provider.js";

describe("machine launch env merge", () => {
  it("keeps durable machine settings while replacing the latest wake settings", () => {
    const merged = mergeStartMachineEnv(
      {
        KERES_MACHINE_ID: "cm_1",
        KERES_MACHINE_TOKEN: "old-token",
        KERES_CONTROL_URL: "https://api.example.test",
        KERES_MODE: "interactive",
        KERES_PROFILE_ID: "old-profile",
        KERES_CLOUD_TRANSPORT: "novnc",
        KERES_INTERACTIVE_DPR: "3",
        SELKIES_ALLOWED_ORIGINS: "https://old-api.example.test",
        CUSTOM_SETTING: "kept",
      },
      {
        KERES_MACHINE_ID: "cm_1",
        KERES_MACHINE_TOKEN: "new-token",
        KERES_MODE: "interactive",
        KERES_PROFILE_ID: "new-profile",
        KERES_CLOUD_TRANSPORT: "selkies",
        KERES_INTERACTIVE_DPR: "2.75",
        SELKIES_ALLOWED_ORIGINS: "https://api.example.test",
      },
    );

    expect(merged).toEqual({
      KERES_MACHINE_ID: "cm_1",
      KERES_MACHINE_TOKEN: "new-token",
      KERES_CONTROL_URL: "https://api.example.test",
      CUSTOM_SETTING: "kept",
      KERES_MODE: "interactive",
      KERES_PROFILE_ID: "new-profile",
      KERES_CLOUD_TRANSPORT: "selkies",
      KERES_INTERACTIVE_DPR: "2.75",
      SELKIES_ALLOWED_ORIGINS: "https://api.example.test",
    });
  });

  it("drops interactive-only settings when the next wake is scheduled", () => {
    const merged = mergeStartMachineEnv(
      {
        KERES_MACHINE_ID: "cm_1",
        KERES_CLOUD_TRANSPORT: "selkies",
        KERES_INTERACTIVE_DPR: "2.75",
        SELKIES_ALLOWED_ORIGINS: "https://api.example.test",
        KERES_PROFILE_ID: "old-profile",
      },
      {
        KERES_MACHINE_ID: "cm_1",
        KERES_MODE: "scheduled",
      },
    );

    expect(merged.KERES_MODE).toBe("scheduled");
    expect(merged.KERES_CLOUD_TRANSPORT).toBeUndefined();
    expect(merged.KERES_INTERACTIVE_DPR).toBeUndefined();
    expect(merged.SELKIES_ALLOWED_ORIGINS).toBeUndefined();
    expect(merged.KERES_PROFILE_ID).toBeUndefined();
  });
});
