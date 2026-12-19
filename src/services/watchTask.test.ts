import { describe, expect, it } from "vitest";

import type { WatchTrigger } from "../types";
import { unresolvedWatchAlertValues, watchAlertValues } from "./watchTask";

function watch(fields: WatchTrigger["fields"] = []): WatchTrigger {
  return {
    watcherId: "watch_1",
    profileId: "profile_1",
    pageUrl: "https://example.test/",
    target: { selector: "#feed" },
    event: "child_added",
    cooldownMs: 1500,
    alertIncludeText: true,
    health: {},
    attribute: "class",
    itemKeyAttribute: "href",
    fields,
  };
}

describe("watch alert values", () => {
  it("accepts event values and both item and page captured names", () => {
    const values = watchAlertValues(
      watch([
        { name: "author", selector: ".author", scope: "item" },
        { name: "front_badge", selector: ".badge", scope: "page" },
      ]),
    );
    expect(values.has("event_text")).toBe(true);
    expect(values.has("item_author")).toBe(true);
    expect(values.has("item.author")).toBe(true);
    expect(values.has("front_badge")).toBe(true);
    expect(values.has("page.front_badge")).toBe(true);
  });

  it("names the exact token that the watch does not capture", () => {
    expect(
      unresolvedWatchAlertValues("New item: {{event_text}} {{stats_3_members}}", watch()),
    ).toEqual(["stats_3_members"]);
    expect(
      unresolvedWatchAlertValues(
        "{{event_text}} {{author}}",
        watch([{ name: "author", selector: ".author", scope: "item" }]),
      ),
    ).toEqual(["author"]);
  });

  it("accepts a fully captured alert", () => {
    expect(
      unresolvedWatchAlertValues(
        "{{event_text}} by {{item_author}} on {{front_badge}}",
        watch([
          { name: "author", selector: ".author", scope: "item" },
          { name: "front_badge", selector: ".badge", scope: "page" },
        ]),
      ),
    ).toEqual([]);
  });
});
