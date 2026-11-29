# ADR-056 — Browser-optional replay and grounded page extraction

**Status:** Accepted  
**Date:** November 2026  
**Related:** ADR-055

## Context

Two user-visible failures motivated this decision:

1. Replaying a recording always launched the profile and created a session
   before the first step, even when every step was local (file transforms,
   Rhai scripts over saved data, variable steps, page-blind AI).
2. Page recipes were authored without seeing the page's actual content. The
   model received a structural catalog but not the visible text or sample
   item rows. An HTTP-first extraction could therefore choose category
   descriptions as topics, and the proof could not reject them because the
   fetched HTML was not retained.

The observed `nairaland_topics.csv` contained category descriptions and one
real topic. The file itself is the evidence: this was an extraction/grounding
failure, not a formatting failure.

## Decision

### 1. Browser launch is optional

Add a pure recording classifier. A recording opens a browser only when at
least one step needs a live page:

- navigation, input, tabs, screenshots, uploads, clipboard, restart;
- page/network/selection extraction and page reads;
- If/Loop conditions that read an element, page URL, or page title;
- a Script that references `page_source`, `page_html`, or a `browser_*`
  primitive;
- nested RunRecording flows that need a page;
- AI steps whose prompt asks for browser interaction or a URL.

Local `Read` from a file, `Write`, `Delete`, `SetVariable`, `Transform`, Wait,
plain HTTP scripts, and page-blind AI run without a profile, session, page, or
browser window.

Empty session/page ids are the playback sentinel for local mode. Browserless
playback never constructs a BrowserContext and gives AI steps no browser tools.
Manual, draft, and scheduled replay all use the same classifier.

### 2. Authoring sees real page content

Before generation:

- use an in-scope HTML value;
- otherwise use the already-open recorder page when its URL matches the
  request;
- otherwise use plain public HTTP.

Generation never launches a browser or navigates a tab. If a page task has no
accessible page content, generation fails closed and asks the user to open the
page. The model receives bounded page evidence: visible text, headings, table
samples, repeated-section samples with real title/href pairs, link-shape
history, and page state. It never receives cookies, headers, form values, or
the full HTML document.

### 3. Proof is grounded in fetched content

ScriptCtx retains bounded HTML documents fetched by `http_get`,
`http_post`, `http_request`, `http_get_sniffed`, `browser_fetch`,
`browser_visit`, or `browser_reload`. HTTP-first proofs pass those documents
to the output-grounding gate even when the page was never a run variable.

### 4. Rows must be title/URL pairs from the same item

Grounding validates every emitted title+URL pair against the source document:

- the URL must resolve to an anchor in the source;
- the title must be that anchor's text, or a heading in the same item
  container;
- JSON-LD is accepted only when it contains both values;
- duplicate canonical URLs are rejected;
- category descriptions, snippets, and board labels cannot stand in for a
  topic title.

Candidate scoring also prefers containers with real title anchors and
detail-shaped URLs, and `item_title` prefers a title anchor over the longest
anchor text. Forum/news `name` defaults to `title`; only commerce cards with
price/rating evidence use a seller/owner name.

## Consequences

- Script-only and file-only recordings no longer open a browser.
- Browser recordings behave exactly as before.
- A page recipe without inspectable content fails honestly instead of
  producing a confident wrong CSV.
- Nairaland-like pages produce rows only when the title and URL belong to the
  same real item.
- Nairaland remains a test fixture/live smoke only; no production logic names
  a site or selector.

## Update ? redirects, async request contexts, complete listings (Nov-08)

`browser_refresh_sniff` follows redirects, so contexts are aliased across
`www`/bare and trailing-slash forms; `http_get_sniffed` uses the captured
effective URL so dynamic query tokens stay fresh. Request-context inspection
also matches non-Document requests, allowing a DevTools-style cURL replay for
XHR/async endpoints via `browser_network` -> `browser_sniff` -> `http_get_sniffed`.

For link listings, `content_links` removes blank/numeric pager and dominant
outlier-host links. The local HTTP recipe filters topic/thread/headline URLs to
detail-id shapes and writes the requested CSV. Completeness rejects a single
row for an explicit all/each/every request when the page has many detail links,
and rejects section/pager-dominated output. A title+URL list is allowed as a
flat listing when its URLs are detail-shaped; unrelated repeated tables no
longer block it.
