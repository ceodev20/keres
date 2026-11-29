# Browser Inspection and HTTP Transport Sniffing

## Purpose

Keres Script steps run locally with zero model calls. Their primary form is a
requests + BeautifulSoup-style recipe: `http_get` fetches, the parser reads.
The connected browser is used only when HTTP needs the profile's real transport
context, or as the final authenticated fetch fallback.

See ADR-055. This document describes the implemented bridge.

## Flow

```text
http_get(url)
      |
      +--> expected HTML? --> parse_html / extract_items / ...
      |
      +--> challenge / wrong page
              |
              v
      browser_refresh_sniff(url)       reload/navigate only to capture context
              |
              v
      http_get_sniffed(url)            raw HTTP with captured cookies+headers
              |
              +--> still challenge? --> browser_fetch(url) final fallback
```

The browser is never clicked, typed into, or used to extract content in this
path.

## Capture operation

`AutomationOperation::InspectRequestContext { page_id, url }`:

- runs through the same AutomationManager permission/capability path;
- finds the newest `Document` request for the target URL (or same host fallback);
- captures request method, request headers, and cookies for that URL;
- returns `PageRequestContext` in memory only.

CDP captures headers from `Network.requestWillBeSent` and merges
`Network.requestWillBeSentExtraInfo`. Public `NetworkRequestSummary` skips the
raw header map during serialization, so MCP/frontend/network-list consumers do
not receive secrets.

## Script primitives

- `browser_refresh_sniff([url])` — reload/navigate as needed, then capture.
  Returns safe names/counts only.
- `browser_sniff([url])` — read an already-observed document request; no
  navigation/reload.
- `http_get_sniffed(url)` — raw HTTP with the captured context. Rebuilds Cookie
  from the internal jar, drops hop-by-hop/client-managed headers, and accepts no
  secret arguments.
- `is_challenge_page(html)` — reuses the existing page-state challenge heuristics.
- `looks_like_html(text)` — distinguishes markup from JSON/plain text.
- `browser_fetch(url)` — approved final fallback; authenticated page fetch with
  no UI interaction.

Existing primitives remain for advanced use: `browser_visit`,
`browser_reload`, `browser_page_source`, `browser_inspect`, `browser_network*`,
`browser_cookies` (metadata only), and automatic `page_source`/`page_html`
fill-in.

## Generation contract

- `http_get` is the default page fetch.
- Browser interaction is sniffing only; `browser_visit` is not the primary
  scraping path.
- Generated source contains no cookie or request-header values.
- If HTTP fails, generated code uses the sniff/retry/final-fallback chain.
- `browser_refresh_sniff` returns `valuesIncluded: false`.

## Limits

- Chromium/CDP implements request-context capture first.
- Gecko/BiDi reports `CAPABILITY_UNSUPPORTED` for request-context inspection
  until its request metadata path is implemented.
- Sniff contexts are per-execution, bounded, and never persisted.
- No cookie values, request headers, or response headers are logged or returned
  by script primitives.

## Browser-optional replay and grounded authoring (ADR-056)

- A recording launches a profile only when `recording_requires_live_page`
  detects a live-page step. Scripts are local unless they reference
  `page_source`, `page_html`, or a `browser_*` primitive; file steps,
  variables, transforms and page-blind AI stay local.
- Browserless playback uses empty session/page ids, creates no BrowserContext,
  and gives AI steps no browser tools.
- Authoring uses an in-scope HTML value, the already-open matching page, or
  plain public HTTP. It never launches/navigates a browser. If a page task has
  no inspectable content, generation fails closed.
- Page evidence includes bounded visible text, headings, table samples,
  repeated-section title/href samples, link shapes and page state.
- ScriptCtx records up to eight fetched HTML documents. HTTP-first proof
  grounds against the last fetched document.
- Every emitted title+URL pair must resolve to the same anchor/item (or a
  matching JSON-LD entry); duplicate canonical URLs are rejected.

## Redirect and async-endpoint sniffing (ADR-056 update, Nov-08)

- Sniff contexts are stored under both the requested and resolved host forms
  (`www`/bare) and slash forms, so a normal redirect does not make
  `http_get_sniffed` lose the context.
- `http_get_sniffed` replays the captured effective URL, including fresh
  dynamic query tokens, with the captured cookie/header jar.
- CDP `InspectRequestContext` matches any observed request, not only
  `Document` resources. For an XHR/async endpoint, use
  `browser_network(pattern)` -> `browser_sniff(url)` -> `http_get_sniffed(url)`;
  do not navigate to an endpoint with `browser_refresh_sniff`.
- The local topic recipe writes the requested CSV using a generic host-derived name (`nairaland_topics.csv` for nairaland.com), so re-running replaces the stale one-row file.
- Listing completeness is structural: all/each/every requests reject a
  one-row answer from a detail-rich page, and outputs dominated by
  section/pager links. Topic/thread/headline link lists require detail-shaped
  URLs and pass pair grounding even when the page contains an unrelated
  repeated table.

## Authoring page reuse (ADR-057)

When script generation needs page evidence, the editor's page is used first.
If it is absent or stale, generation attaches the visible drivable page of an
already-running profile browser (and may self-provision a session on that
running runtime). It never launches a browser or navigates during generation.
Bare domains such as `google.com` are accepted as evidence targets, and
`www`/bare hosts compare equal. If no page can be seen, generation still fails
closed with a clear request to open the page.

Transport cookies are not persisted. Replay still needs a live browser when a
challenge or cookie refresh is required; generated scripts never contain cookie
or header values.
