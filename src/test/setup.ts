import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

// jsdom does not implement element scrollTo; the app scrolls the live-activity
// list on updates, which must not crash the test environment.
if (typeof Element !== "undefined" && !Element.prototype.scrollTo) {
  Element.prototype.scrollTo = () => undefined;
}

afterEach(() => {
  cleanup();
});
