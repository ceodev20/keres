# ADR-054 — Connected-browser inspection and automatic page source

**Status:** Superseded by ADR-055 for the generation/page-fetch contract; browser inspection primitives remain accepted.  
**Date:** November 2026

## Context

Authoring a Script step from a plain request such as "visit nairaland.com and
save the page source" failed in two ways:

1. The request had no run variable for page HTML, so generation refused or used
   a placeholder name.
2. When it did produce code, the model used `http_get`. That request has no
   profile cookies or Cloudflare clearance, so the result was a verification
   page or an HTTP status map, not the page the user saw in the browser.

Scripts also had no way to use the connected page's authenticated context for
API/JSON scraping, or to refresh an endpoint whose response shape changed.

## Decision

A Script step may carry a narrow [`BrowserContext`] when it runs inside a
recording (and during authoring when the recorder has a live page). It is still
the same AutomationManager path: owner, permissions, engine capabilities, and
audit rules apply.

- `page_source` / `page_html` are filled automatically from the live document
  when the recipe references them. No Extract step is required. The HTML comes
  from the browser DOM, including login state, challenge clearance, and
  client-rendered content.
- Authoring attaches the live page when the caller supplies `sessionId` /
  `pageId`, so Generate/Verify can prove browser recipes instead of refusing.
- New primitives:
  - `browser_visit(url)` — navigate, wait, return `{url,title,html}`.
  - `browser_reload()` — refresh the current page.
  - `browser_page_source([selector])` — whole document or one CSS region.
  - `browser_inspect()` — URL/title, HTML, text, network metadata, cookie
    metadata.
  - `browser_network([pattern])` — observed request metadata.
  - `browser_network_body(pattern, method?, maxBytes?, includeExisting?)` —
    a known response body.
  - `browser_network_json(pattern, method?, maxBytes?)` — newest observed JSON
    response; avoids JS/CSS async modules and validates the body before
    returning it.
  - `browser_cookies()` — cookie METADATA only; values are omitted.
  - `browser_fetch(url, method?, headers?, body?)` — page-context fetch with
    the browser's authenticated context (credentials include), without
    exposing cookie values. Non-GET is disabled during proof.
- The generation guide and a static authoring guard reject `http_get` for a
  website visit; `http_get` remains for standalone public APIs.
- MCP gains `browser_inspect`, a read-only Advanced-tier tool that returns the
  same page/network/cookie-metadata/response-body view with schema and
  permission enforcement.

## Security

- Cookie values are never returned by the new script/MCP inspection surfaces.
  `browser_fetch` and `browser_network_json` use the browser's authenticated
  context without copying secrets into script output or logs.
- `browser_inspect`/`browser_cookies` still require the session's cookies
  permission; network bodies require the network-body permission.
- Non-GET `browser_fetch` is refused during the proof run, preventing duplicate
  side effects between proof and replay.
- `page_source` and network bodies are capped; no headers or cookies are
  persisted by these primitives.

## Consequences

- The "visit a site" path is frictionless and works with challenge-protected
  pages through the profile's real browser.
- Scripts are no longer limited to pre-fetched page variables or plain HTTP.
- Gecko/BiDi remains honest: operations without network-body support report
  `CAPABILITY_UNSUPPORTED` rather than faking data.
