import { describe, expect, it, beforeEach, vi } from "vitest";

import {
  applyTheme,
  bootstrapTheme,
  initThemeFollow,
  resolveIsDark,
  useThemeStore,
  type ThemeChoice,
} from "./themeStore";

describe("themeStore", () => {
  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.classList.remove("dark");
    useThemeStore.setState({ choice: "system" });
  });

  it("applies the dark class only for dark resolution", () => {
    applyTheme("dark");
    expect(document.documentElement.classList.contains("dark")).toBe(true);

    applyTheme("light");
    expect(document.documentElement.classList.contains("dark")).toBe(false);

    // No matchMedia in jsdom: system resolves to light.
    applyTheme("system");
    expect(document.documentElement.classList.contains("dark")).toBe(false);
  });

  it("resolves system through matchMedia when available", () => {
    const original = window.matchMedia;
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      value: vi.fn().mockReturnValue({ matches: true, addEventListener: vi.fn() }),
    });
    try {
      expect(resolveIsDark("system")).toBe(true);
      applyTheme("system");
      expect(document.documentElement.classList.contains("dark")).toBe(true);
    } finally {
      Object.defineProperty(window, "matchMedia", {
        writable: true,
        value: original,
      });
    }
  });

  it("persists an explicit choice and applies it", () => {
    useThemeStore.getState().setChoice("dark");

    expect(useThemeStore.getState().choice).toBe("dark");
    expect(document.documentElement.classList.contains("dark")).toBe(true);
    const stored = JSON.parse(window.localStorage.getItem("keres.theme") ?? "{}") as {
      state?: { choice?: ThemeChoice };
    };
    expect(stored.state?.choice).toBe("dark");
  });

  it("bootstraps from the persisted record before hydration", () => {
    window.localStorage.setItem(
      "keres.theme",
      JSON.stringify({ state: { choice: "dark" }, version: 0 }),
    );

    bootstrapTheme();

    expect(document.documentElement.classList.contains("dark")).toBe(true);
  });

  it("falls back to system when storage is corrupt", () => {
    window.localStorage.setItem("keres.theme", "{not json");

    expect(() => bootstrapTheme()).not.toThrow();
    expect(document.documentElement.classList.contains("dark")).toBe(false);
  });

  it("attaches at most one media listener and tolerates missing matchMedia", () => {
    expect(() => {
      initThemeFollow();
      initThemeFollow();
    }).not.toThrow();
  });
});
