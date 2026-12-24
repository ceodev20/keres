import { describe, expect, it } from "vitest";

import { chromiumBrowserLabel, profileBrowserLabel } from "./engines";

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
});
