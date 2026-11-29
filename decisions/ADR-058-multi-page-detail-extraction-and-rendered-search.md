# ADR-058 — Multi-page detail extraction and rendered search results

**Status:** Accepted  
**Date:** November 2026

## Context

Two live requests exposed the same weakness: the authoring layer understood
listing pages, but not a job that visits each item and reads its detail page.

1. “Visit Nairaland, take the first 10 topics, visit each topic URL, and save
   title/url/content as JSON.” A five-call HTTP budget made the job impossible;
   the first provider hit the ceiling. A provider that returned the 10 listing
   rows was rejected for not returning all 68 page links, even though the user
   explicitly asked for the first 10.
2. “Read `nairaland_topics.csv`, visit each URL for the first 10 topics, and
   save title/content/date/author/url as JSON.” Generation produced a listing
   parser over an unrelated page variable. Detail content was never fetched.

A Google search/AI-mode recipe had a separate failure mode: it treated a 200
HTTP shell as the result page and always wrote the same empty/old text, because
the rendered answer was never read from the browser DOM.

## Decision

1. **Raise the per-execution HTTP ceiling to 64.** Ten detail pages plus listing
   and fallback calls are a legitimate job. The ceiling remains a bounded abuse
   control; every response is still size-capped and every call still times out.
2. **Explicit count beats “all”.** `first/top/latest/last N` is parsed before the
   all/every heuristic. “All the 10 topics” means those 10, not all 68 links.
3. **Add a generic detail reader.** `extract_article(html[, url])` returns
   `{title, content, author, date, url}`. It reads semantic containers first
   (`articleBody`, `article`, `main`), then stable generic post/article class
   patterns; navigation, comments, sharing and other chrome are skipped. Author
   and date come from meta/time/itemprop with a conservative text fallback.
4. **Add a deterministic multi-page recipe.** It collects URLs from either a
   saved file (`read_document(...).rows`, any cell passing `is_url`) or a listing
   page (`content_links` + `join_url`), applies the explicit limit, fetches each
   detail URL through the HTTP/sniff/browser-fetch chain, and writes JSON/CSV.
   No site name, class, or column schema is hard-coded.
5. **Add a rendered-search recipe.** Search/answer pages are fetched HTTP-first,
   then read from `browser_visit(url).html`. Both the readable answer and the
   content links are written; a page title alone is not a result.
6. **Reject an empty rendered-search shell.** A text result with `Total results: 0`, "No results found", or only a short header is rejected, forcing `browser_visit`/rendered extraction.
7. **Reject title-as-content.** For “visit each and scrape content” requests, an
   output whose `content` is empty, shorter than 20 characters, or equal to the
   title is rejected in the authoring gate.
8. **Ground detail jobs across all captured pages.** Multi-page grounding uses
   the union of fetched documents, while structural listing checks use the
   relevant page. A 10-page output is no longer grounded against only the last
   page.

## Consequences

- The two reported Nairaland jobs are solvable by a deterministic local recipe
  when providers fail, and the generated source is verified against real pages.
- A 200 shell no longer passes for a rendered search answer; Google AI Mode is
  read from the live browser DOM.
- Nairaland still requires a browser when its challenge/cookies are needed. The
  browser is the transport, not a scrape; cookie values remain Rust-only.

## Non-goals

- No site-specific selector table. The recipe is driven by URL shape, semantic
  HTML, and the request’s explicit limit.
- No cookie persistence to make Nairaland browserless; that needs a separate
  security decision.
