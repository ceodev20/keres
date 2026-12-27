import { describe, expect, it } from "vitest";

import {
  chromiumBrowserLabel,
  cloudBrowserLabel,
  cloudUsesManagedChromium,
  profileBrowserLabel,
} from "./engines";

describe("browser labels", () => {
  it("names the selected Chromium browser", () => {
    expect(chromiumBrowserLabel("edge")).toBe("Microsoft Edge");
    expect(chromiumBrowserLabel("chrome")).toBe("Google Chrome");
    expect(chromiumBrowserLabel("managed")).toBe("Keres Chromium");
    expect(chromiumBrowserLabel("")).toBe("Chromium (Automatic)");
  });

  it("combines engine and Chromium browser choice for profile lists", () => {
    expect(profileBrowserLabel({ engine: "chromium", chromiumBrowser: "edge" })).toBe(
      "Microsoft Edge",
    );
    expect(profileBrowserLabel({ engine: "chromium", chromiumBrowser: "brave" })).toBe("Brave");
    expect(profileBrowserLabel({ engine: "gecko", chromiumBrowser: "" })).toBe("Firefox");
    expect(profileBrowserLabel({ engine: "camoufox", chromiumBrowser: "" })).toBe("Camoufox");
  });

  it("explains when Cloud will substitute Keres Chromium for a desktop browser", () => {
    const edge = { engine: "chromium" as const, chromiumBrowser: "edge" };
    expect(cloudUsesManagedChromium(edge)).toBe(true);
    expect(cloudUsesManagedChromium({ engine: "chromium", chromiumBrowser: "managed" })).toBe(
      false,
    );
    expect(cloudUsesManagedChromium({ engine: "gecko", chromiumBrowser: "edge" })).toBe(false);
    expect(cloudBrowserLabel(edge)).toBe("Microsoft Edge → Keres Chromium in Cloud");
  });
});
