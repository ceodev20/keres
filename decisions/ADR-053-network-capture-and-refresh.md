# ADR-053: Network Response Capture and Refresh

**Status:** Accepted
**Date:** November 2026
**Related:** ADR-010 (automation API), ADR-016 (security baseline), `src-tauri/src/automation/model.rs`, `src-tauri/src/engines/protocol/cdp_session.rs`, `src-tauri/src/human/playback.rs`

## Context

Some pages expose their data through a private JSON request rather than stable DOM
markup (Google AI Mode is one example). The existing network surface observed
metadata only. The input request also asked for captured headers/cookies and a
native replay path when tokens expire.

## Decision

1. **Use the browser protocol, not a page monkey-patch.** Chromium captures
   response bodies through CDP (`Network.responseReceived` +
   `Network.loadingFinished` + `Network.getResponseBody`). No extension, native
   messaging bridge, or injected fetch/XHR wrapper is required. BiDi body capture
   is capability-gated and reported unsupported until a live contract exists.
2. **Capture is opt-in and body-only.** `WaitForResponse` matches a URL pattern and
   optional method, waits within a bounded timeout, and returns the response body,
   status, MIME and URL. Response bodies are sensitive: they are returned in
   memory, never logged, and never written to a recording automatically.
3. **No persistent secrets.** Request headers, cookies and authorization values
   are not stored by a capture step. A recording stores only the URL pattern,
   method, timeout and size cap. When a token expires, replay the UI flow or reload
   and capture the fresh response; Keres never persists credentials to make that
   work.
4. **A new permission gates body capture.** `AutomationNetworkBody` is distinct
   from metadata observation (`AutomationNetworkObserve`). Local users get it;
   programmatic owners do not by default. Capability
   `automation.network_body` is Chromium-only.
5. **Existing responses can satisfy a capture when explicitly requested.**
   `include_existing` allows a step immediately after navigation to read an API
   response that already finished. It is opt-in; the default is "only responses
   that start after this step".
6. **Direct HTTP replay is a script primitive, not a token vault.**
   `http_request(method, url, headers, body)` supports public/non-browser calls.
   Authenticated same-origin work should prefer triggering the page's own request
   so live cookies are used without capture.
7. **Bodies are bounded.** Default 2 MB, hard cap 10 MB; truncation is reported.
   Binary bodies are returned as text lossily; callers that need exact bytes need
   a future explicit binary contract.

## Consequences

- A recorded "API response" step can save a JSON body into a variable for Rhai
  (`parse_json` also accepts the `)]}'` XSSI prefix used by Google endpoints).
- Google AI Mode was exercised live: a real `https://www.google.com/async/...`
  JSON response was captured through `WaitForResponse`.
- No cookies or auth headers are written to disk, logs or the model context.
- Gecko/BiDi honestly reports body capture unsupported until validated.
