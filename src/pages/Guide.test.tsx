import { existsSync, statSync } from "node:fs";
import { join } from "node:path";
import { fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";

import { GUIDE_ARTICLES, guideShotNames } from "../guide/articles";
import { FIRST_WORKFLOW_TOUR_ID } from "../tour/tours";
import { resetTourStore, useTourStore } from "../tour/tourStore";
import { Guide } from "./Guide";

function renderGuide() {
  return render(
    <MemoryRouter initialEntries={["/guide"]}>
      <Guide />
    </MemoryRouter>,
  );
}

describe("Guide", () => {
  it("renders the default articles with unique ids", () => {
    renderGuide();
    expect(screen.getByTestId("guide-page")).toBeInTheDocument();
    const ids = GUIDE_ARTICLES.map((article) => article.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const article of GUIDE_ARTICLES) {
      if (article.audience === "developer") continue;
      expect(screen.getByTestId(`guide-article-${article.id}`)).toBeInTheDocument();
    }
  });

  it("keeps developer help out of the default path but findable by search", () => {
    renderGuide();
    expect(screen.queryByTestId("guide-article-developers")).not.toBeInTheDocument();
    expect(screen.getByTestId("guide-dev-hint")).toBeInTheDocument();

    fireEvent.change(screen.getByTestId("guide-search"), { target: { value: "playwright" } });
    expect(screen.getByTestId("guide-article-developers")).toBeInTheDocument();
  });

  it("search narrows the article list", () => {
    renderGuide();
    fireEvent.change(screen.getByTestId("guide-search"), { target: { value: "quota" } });
    expect(screen.getByTestId("guide-article-sync")).toBeInTheDocument();
    expect(screen.queryByTestId("guide-article-profiles")).not.toBeInTheDocument();
  });

  it("developer guide covers SDK, Playwright, MCP, and CLI", () => {
    renderGuide();
    fireEvent.change(screen.getByTestId("guide-search"), { target: { value: "mcp" } });
    const article = screen.getByTestId("guide-article-developers");
    expect(article).toBeInTheDocument();
    const text = article.textContent ?? "";
    expect(text).toContain("@keres/sdk");
    expect(text).toContain("keres-sdk");
    expect(text).toContain("/playwright?profile=");
    expect(text).toContain("keres --mcp-stdio");
    expect(text).toContain("keres profile open");
  });

  it("take-the-tour starts the first-workflow tour", () => {
    resetTourStore();
    renderGuide();
    fireEvent.click(screen.getByTestId("guide-start-tour"));
    expect(useTourStore.getState().activeTourId).toBe(FIRST_WORKFLOW_TOUR_ID);
    expect(useTourStore.getState().stepIndex).toBe(0);
  });

  it("every referenced screenshot exists and is non-blank", () => {
    for (const name of guideShotNames()) {
      const path = join(process.cwd(), "src", "assets", "guide", name);
      expect(existsSync(path), `missing guide image: ${name}`).toBe(true);
      expect(statSync(path).size, `blank guide image: ${name}`).toBeGreaterThan(15_000);
    }
  });
});
