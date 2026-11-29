# ADR-055 — HTTP-first recipes with browser transport sniffing

**Status:** Accepted  
**Date:** November 2026  
**Supersedes:** the browser-first generation contract in ADR-054

## Context

ADR-054 made the connected browser the primary page source. In practice that
produced recipes shaped like `browser_visit(...).html` instead of the intended
requests + BeautifulSoup pattern. It also encouraged the model to treat browser
automation as the scraping path.

The desired behavior is:

1. Fetch with `http_get` first.
2. Parse with the existing BS4-style primitives.
3. If the response is a challenge or the expected content is missing, capture
   the real browser request's cookies and headers.
4. Replay that transport context through the HTTP client.
5. Fall back to an authenticated browser fetch only if raw HTTP still cannot
   retrieve the page.

The browser is an inspector/transport source, not an interaction tool. It must
not be clicked, typed into, or used to extract content in the normal path.

## Decision

- `http_get` is the primary page-fetch primitive.
- Add `browser_refresh_sniff(url)`:
  - may reload the current tab, or navigate it to `url` when needed;
  - captures the document request URL, method, headers, and cookies;
  - performs no clicking, typing, snapshot, or content extraction;
  - returns only safe metadata: URL/method, header names, cookie names/counts,
    `valuesIncluded: false`.
- Add `browser_sniff([url])` for reading an already-observed request without
  navigation/reload.
- Add `http_get_sniffed(url)`:
  - uses the latest captured context for that URL;
  - merges browser request headers with a Cookie header rebuilt from the
    internal cookie jar;
  - accepts no cookie/header arguments;
  - returns only status/body.
- Add `is_challenge_page(html)` and `looks_like_html(text)` so generated code
  can branch on the real response.
- If sniffed HTTP still gets a challenge, use the approved `browser_fetch(url)`
  fallback. This uses the browser as an authenticated HTTP transport, still
  without UI interaction.
- Sniffed cookie/header values stay in Rust. They are never returned to Rhai,
  never placed in generated source, and never logged or persisted.
- Capture request headers in CDP `Network.requestWillBeSent` and merge
  `Network.requestWillBeSentExtraInfo`. Public network summaries deliberately
  omit raw headers.
- BiDi/Gecko remains honest: request-context inspection reports
  `CAPABILITY_UNSUPPORTED` until its request metadata path is implemented.

## Security

- `InspectRequestContext` is an internal automation operation. It requires the
  session cookies permission and network-observation capability, and its result
  is consumed only by the Script bridge.
- Raw headers are `skip_serializing` on public network summaries.
- The authoring guard rejects hard-coded Cookie/Authorization values in source.
- Sniff contexts are per-execution, bounded, and in memory only.

## Consequences

- Recipes are portable HTTP+parser code and contain no credentials.
- Replay can refresh stale cookies/headers by calling the sniff primitive again.
- Nairaland-style challenge pages work through raw HTTP when the replay is
  sufficient; if TLS/bot fingerprinting still blocks it, the approved browser
  fetch fallback keeps the script working.
- Existing browser inspection primitives remain available for explicitly
  interactive or network-discovery tasks.
