import { useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { BookOpen, Compass, Search } from "lucide-react";

import { Badge, Card, CardBody, Button, Input, SectionHeader } from "../components/ui";
import { GUIDE_ARTICLES } from "../guide/articles";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { FIRST_WORKFLOW_TOUR_ID } from "../tour/tours";
import { useTourStore } from "../tour/tourStore";

/**
 * Embedded user guide (Help → Guide). Works offline, always matches the
 * build it ships in. Articles live in `src/guide/articles.ts`; screenshots
 * are captured with `npm run guide:shots`.
 *
 * Developer articles are tagged and kept out of the default first-run path
 * unless Developer Mode is on or the user searches for them (ADR-070).
 */
export function Guide() {
  const [query, setQuery] = useState("");
  const developerMode = useDeveloperMode();
  const startTour = useTourStore((state) => state.start);

  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const matched = !needle
      ? GUIDE_ARTICLES
      : GUIDE_ARTICLES.filter((article) =>
          [article.title, article.blurb]
            .concat(article.sections.flatMap((section) => [section.heading, ...section.steps]))
            .join("\n")
            .toLowerCase()
            .includes(needle),
        );
    return matched.filter(
      (article) => article.audience !== "developer" || developerMode || needle.length > 0,
    );
  }, [query, developerMode]);

  return (
    <div className="space-y-5" data-testid="guide-page">
      <SectionHeader
        title="Guide"
        description="Plain-language help for everything Keres does. Works offline — it ships with the app."
        actions={
          <div className="flex items-center gap-2">
            <Button
              size="sm"
              variant="secondary"
              onClick={() => startTour(FIRST_WORKFLOW_TOUR_ID)}
              data-testid="guide-start-tour"
            >
              <Compass size={13} aria-hidden="true" /> Take the tour
            </Button>
            <div className="relative">
              <Search
                size={13}
                aria-hidden="true"
                className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-faint"
              />
              <Input
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder="Search the guide…"
                aria-label="Search the guide"
                className="max-w-56 pl-8"
                data-testid="guide-search"
              />
            </div>
          </div>
        }
      />

      <div className="grid gap-5 lg:grid-cols-[220px_1fr]">
        <nav aria-label="Guide contents" className="lg:sticky lg:top-4 lg:self-start">
          <Card>
            <CardBody className="p-2">
              <ul className="space-y-0.5">
                {visible.map((article) => (
                  <li key={article.id}>
                    <a
                      href={`#guide-article-${article.id}`}
                      className="flex items-center gap-2 rounded-lg px-3 py-2 text-sm text-muted transition-colors hover:bg-surface2 hover:text-text"
                    >
                      <span className="flex-1">{article.title}</span>
                      {article.audience === "developer" ? <Badge tone="info">Dev</Badge> : null}
                    </a>
                  </li>
                ))}
              </ul>
              {visible.length === 0 ? (
                <p className="px-3 py-2 text-sm text-muted">No articles match “{query}”.</p>
              ) : null}
              {!developerMode ? (
                <p
                  className="px-3 py-2 text-xs leading-relaxed text-faint"
                  data-testid="guide-dev-hint"
                >
                  Building scripts or agents? Developer help is hidden until Developer Mode is on in{" "}
                  <Link
                    to="/settings"
                    className="font-medium text-brand-600 hover:underline dark:text-brand-300"
                  >
                    Settings → Advanced
                  </Link>
                  . Searching finds it too.
                </p>
              ) : null}
            </CardBody>
          </Card>
        </nav>

        <div className="space-y-5">
          {visible.map((article, index) => (
            <Card key={article.id} data-testid={`guide-article-${article.id}`}>
              <CardBody className="space-y-4">
                <div id={`guide-article-${article.id}`} className="scroll-mt-4">
                  <p className="text-xs font-semibold tracking-wide text-faint uppercase">
                    {String(index + 1).padStart(2, "0")}
                  </p>
                  <h2 className="mt-0.5 flex items-center gap-2 text-base font-semibold text-text">
                    <BookOpen size={15} className="text-brand-500" aria-hidden="true" />
                    {article.title}
                    {article.audience === "developer" ? (
                      <Badge tone="info">For developers</Badge>
                    ) : null}
                  </h2>
                  <p className="mt-1 text-sm text-muted">{article.blurb}</p>
                </div>
                {article.sections.map((section) => (
                  <section key={section.heading} className="space-y-2">
                    <h3 className="text-sm font-semibold text-text">{section.heading}</h3>
                    <ol className="list-decimal space-y-1.5 pl-5 text-sm leading-relaxed text-muted marker:text-faint">
                      {section.steps.map((step) => (
                        <li key={step}>{step}</li>
                      ))}
                    </ol>
                    {section.shot ? (
                      <figure className="overflow-hidden rounded-xl border border-line">
                        <img
                          src={section.shot.src}
                          alt={section.shot.alt}
                          loading="lazy"
                          className="w-full"
                        />
                        <figcaption className="border-t border-line bg-surface2 px-3 py-2 text-xs text-muted">
                          {section.shot.caption}
                        </figcaption>
                      </figure>
                    ) : null}
                  </section>
                ))}
              </CardBody>
            </Card>
          ))}
        </div>
      </div>
    </div>
  );
}
