# Keres Automation Gateway — Playwright Client API

**Version:** 1.0
**Status:** Implemented
**Date:** August 2026
**Package:** `@keres/playwright` (`compatibility/playwright/`)
**Gateway module:** `src-tauri/src/gateway/`
**Decision record:** `decisions/ADR-012-playwright-compatibility.md`

---

## 1. Purpose

This document is the stable contract for driving Keres browsers from
Playwright-style code through the local Automation Gateway (Stage 12).

The architectural rule:

> «Playwright is a compatibility interface. Keres Automation API remains the
> source of truth.»

```text
Your script → @keres/playwright → Automation Gateway (loopback WS)
                                    → Automation API → Session → Runtime → Engine
```

---

## 2. Install & connect

```bash
npm install @keres/playwright
```

```ts
import { keres } from "@keres/playwright";

const browser = await keres.connect({
  profile: "my-profile", // required and explicit — never implicit
  endpoint: "ws://127.0.0.1:9379/gateway", // optional, see resolution below
  token: "<gateway token>", // optional, see resolution below
});

const page = await browser.newPage();
await page.goto("https://example.com");
await page.getByRole("button", { name: "Sign in" }).click();
await browser.close(); // disconnects only; the profile stays alive in Keres
```

### Endpoint resolution order

1. `connect({ endpoint })`
2. Environment variable `KERES_GATEWAY_ENDPOINT`
3. `<app data>/com.keres.browser/gateway/endpoint.json` published by the
   running Keres desktop application (`{"port": …, "pid": …}`, no secrets)

`http(s)://` discovery URLs are accepted and normalized to `ws://…/gateway`.

### Token resolution order

1. `connect({ token })`
2. Environment variable `KERES_GATEWAY_TOKEN`

Reveal/copy/rotate the token in **Keres Settings → Developer automation →
Advanced**. The token travels as the first WebSocket frame — never in URLs,
logs, or config files.

### Python client (`keres-playwright`, Stage 12A)

Identical contract, resolution order, and security model. Until PyPI
publishing lands (tracked in Stage 17), install from the repository:

```bash
pip install -e path/to/keres/compatibility/python
```

Sync flavor (blocking; a private background loop bridges to the async core):

```python
from keres_playwright import keres

browser = keres.connect({"profile": "my-profile"})
page = browser.new_page()
page.goto("https://example.com")
print(page.title())
page.get_by_role("button", name="Sign in").click()
browser.close()  # disconnects only; the profile stays alive in Keres
```

Async flavor:

```python
import asyncio
from keres_playwright.async_api import keres

async def main():
    browser = await keres.connect({"profile": "my-profile"})
    page = await browser.new_page()
    await page.goto("https://example.com")
    await browser.close()

asyncio.run(main())
```

Python naming follows Playwright-Python conventions (`snake_case` methods,
`get_by_role`/`get_by_text`/... , locator actions are coroutines in both
flavors). Errors raise the same hierarchy with `TimeoutError`,
`UnsupportedCapabilityError`, ... and preserve `exc.code`. Environment
variables and discovery-file behavior match §2 exactly.

---

## 2.5 The Playwright protocol endpoint (stock clients)

Keres also speaks **Playwright's own client/server protocol** (Apache-2.0,
`packages/protocol/spec/*.yml`), so a stock Playwright client can drive a
Keres profile with no Keres SDK and no Keres-shaped API. Decision record:
`decisions/ADR-045-playwright-protocol-server.md`.

```ts
import { chromium } from "playwright";

const browser = await chromium.connect(
  "ws://127.0.0.1:9379/playwright?profile=my-profile",
  { headers: { Authorization: `Bearer ${token}` } },
);

const page = await browser.contexts()[0].newPage();
await page.goto("https://example.com");
await page.getByRole("button", { name: "Sign in" }).click();
```

- The endpoint is `/playwright` on the **same loopback port** as the Keres
  gateway (default `9379`).
- The **profile is explicit** and travels in the query string: Playwright's
  protocol has no field for it. A missing profile is refused with the exact
  URL to use.
- Authentication is the **existing gateway bearer token**, sent as an
  `Authorization` header. Header-only on this route: a stock client cannot
  send a frame before `Root.initialize`, so the gateway's first-frame
  fallback does not apply here.
- The **access preset** applies unchanged. Commands that need script
  evaluation or file uploads require the *fully automate* preset, and the
  error says so.
- `browserType.launch*`, `browserType.connectOverCDP`, `browser.newContext()`,
  `browser.close()`, `browserContext.close()` and `playwright.request` are
  **refused with a message that says why** — Keres owns the runtime
  lifecycle, and the profile *is* the context.

The implemented Playwright version is reported by the gateway status
(`playwrightProtocol`) and pinned in
`src-tauri/src/playwright_protocol/mod.rs`.

### Measured coverage

`docs/compatibility/PLAYWRIGHT_API_MATRIX.md` is generated from Playwright's
own type definitions and from the code that serves each method:

```bash
node scripts/playwright-api-inventory.mjs
```

The conformance suite drives Keres with the **stock `playwright-core`
client**:

```bash
KERES_TEST_PLAYWRIGHT_PROTOCOL=1 \
KERES_TEST_PROFILE_ID=<profile> \
KERES_PLAYWRIGHT_ENDPOINT=ws://127.0.0.1:9379/playwright \
KERES_GATEWAY_TOKEN=<token> \
  npx vitest run --project gateway playwright-protocol
```

---

## 3. Security model

- The gateway binds to `127.0.0.1` only; remote exposure does not exist.
- Every connection must present the bearer token (upgrade header or first
  frame). Wrong/missing tokens are rejected before any operation flows.
- Connections receive exactly the permissions of the user-chosen **automation
  access preset** (Settings → AI access): `observe_only`, `browse_and_interact`
  (default), or `fully_automate`. One choice governs both MCP and Playwright;
  clients cannot self-authorize.
- Sessions created through the gateway belong to it. Desktop-user sessions are
  never adopted; connecting to a profile that the desktop UI currently drives
  fails with `GATEWAY_PERMISSION_DENIED`.
- Disconnecting cancels the connection's in-flight operations cooperatively.
  Sessions and profiles stay alive — Keres owns lifecycle.
- Raw CDP/BiDi endpoints (bypassing all of this) are a separate, default-off
  **Developer access disclosure**; see ADR-012 §2 for the honest framing.

---

## 4. API surface

### Browser

| Member           | Notes                                                           |
| ---------------- | --------------------------------------------------------------- |
| `contexts()`     | Single default context view over the session                    |
| `newPage()`      | Returns the tracked first page or creates one via `page.create` |
| `pagesList()`    | Locally tracked pages                                           |
| `refreshPages()` | Re-reads server-side pages into local tracking                  |
| `closePage(id)`  | Closes a page through Keres                                     |
| `close()`        | Disconnects the client; session/profile persist                 |
| `capabilities()` | Typed per-engine capability report                              |

`browser.engine` is `"chromium" | "gecko" | "camoufox"`; `browser.attached`
reports whether an existing API-client session was reused.

### Page

Navigation: `goto(url, { waitUntil?, timeoutMs? })`, `reload()`, `back()`,
`forward()`, `url()`, `title()`.

Locators: `locator(selector)`, `$`, `getByRole(role, { name })`,
`getByText(text, { exact })`, `getByLabel`, `getByPlaceholder`,
`getByTestId`.

Waits: `waitForSelector(spec, { state?, timeoutMs? })`,
`waitForURL(pattern, { timeoutMs? })`, `waitForLoadState(state?)`,
`waitForTimeout(ms)`.

`waitForURL` accepts what Playwright accepts: a URL string, a `RegExp`
(matched as a substring — Keres has no regex URL matcher), or
`{ exact }` / `{ glob }` / `{ contains }`. Anything else is refused
immediately with a clear message.

Inspection: `snapshot(limits?)` (Keres accessibility tree with element refs),
`screenshot({ fullPage?, format?, quality? }) → Buffer`, `evaluate<T>(script)`.

Reading a live field value: `getProperty("value")` is the equivalent of
Playwright's `inputValue()`. `getAttribute("value")` returns the
ATTRIBUTE (Playwright behaves the same way: after `fill()` the attribute
is still absent).

Tier 2: `cookies()`, `addCookie(cookie)`, `clearCookies()`, `storage(kind)`,
`frames()`, `downloads()`, `dialogAccept()`, `dialogDismiss()`,
events via `on(event, handler)` — `console`, `dialog`, `download`,
`pageerror`, `request`, `response`.

### Live compatibility test

`compatibility/playwright/test/live-advanced.test.ts` drives a REAL
browser through the whole surface above — every locator strategy, the
action set, assertions, evaluation, frames, cookies, storage state,
network observation, screenshots, and history — against a local fixture
server (no third-party site involved, so the suite is deterministic).

```bash
keres gateway serve            # one machine, headless
KERES_TEST_PLAYWRIGHT_LIVE=1 \
KERES_TEST_PROFILE_ID=<profile> \
KERES_GATEWAY_ENDPOINT=ws://127.0.0.1:9379/gateway \
KERES_GATEWAY_TOKEN=<token> \
  npx vitest run --project gateway live-advanced
```

`scripts/probe-playwright.mjs` is the same surface as a standalone
script — useful when a live run misbehaves and you want one call at a
time.

### Known differences from vanilla Playwright

| Playwright                    | Keres                                              |
| ----------------------------- | -------------------------------------------------- |
| `browser.newContext()`        | one context per session; the profile is the identity |
| `browser.close()`             | disconnects; the session and profile keep running   |
| `locator.inputValue()`        | `locator.getProperty("value")`                      |
| `page.waitForURL(/re/)`       | matched as a substring (no regex URL matcher)        |
| `page.pdf()`, tracing, video  | not implemented (capability-gated, honest errors)   |

### Locator

`click`, `dblclick`, `fill`, `type`, `press`, `selectOption`, `check`,
`uncheck`, `hover`, `focus`, `textContent`, `getAttribute`, `isVisible`,
`isEnabled`, `isChecked`, `waitFor`. Snapshot refs obtained from
`page.snapshot()` work as targets through `Locator.fromRef(page, refId)`.

Auto-waiting delegates to the Keres Automation API's wait engine — the package
builds no second waiting implementation.

---

## 5. Wire protocol reference (`KERES_GATEWAY_V1`)

JSON frames over a loopback WebSocket at `/gateway`. All field names camelCase.

Client frames:

```json
{ "type": "auth",   "token": "…" }
{ "type": "request", "id": "req_1", "method": "automation.execute",
  "params": { "request": {
      "sessionId": "s1",
      "actionId": null,
      "operation": { "type": "navigate", "pageId": "p1", "url": "https://…" }
  }}}
{ "type": "cancel", "actionId": "action_9" }
```

Server frames:

```json
{ "type": "response", "id": "@auth", "ok": true, "result": { "authenticated": true } }
{ "type": "response", "id": "req_1", "ok": true, "result": {
    "actionId": "action_1", "status": "COMPLETED", "durationMs": 42, "data": { } }}
{ "type": "response", "id": "req_2", "ok": false,
  "error": { "code": "CAPABILITY_UNSUPPORTED", "message": "…",
             "category": "AUTOMATION", "recoverable": true } }
{ "type": "event", "channel": "automation",
  "payload": { "type": "NAVIGATION_COMPLETED", "sessionId": "s1", "pageId": "p1", "url": "…" } }
```

Methods: `connect`, `connection.info`, `sessions.list`, `pages.list`,
`page.create`, `page.close`, `session.close`, `profiles.list`,
`profile.launch`_, `profile.stop`_ (\* privileged tier), `automation.execute`,
`automation.capabilities`, `automation.cancel`.

Operation payloads are exactly the Rust `AutomationOperation` serde shapes
(see `src-tauri/src/automation/model.rs`) — one schema shared by IPC, MCP, and
the gateway.

Caps: 2 MiB max message size; 30 s unauthenticated idle timeout; 16 concurrent
handler tasks per transport; 4 concurrent operations gateway-wide
(`GATEWAY_SERVER_BUSY` beyond).

---

## 6. Error table

Package errors extend `KeresError`; `name` follows Playwright conventions and
`code` preserves the structured Keres code.

| Keres code(s)                                                                                                       | Package error                |
| ------------------------------------------------------------------------------------------------------------------- | ---------------------------- |
| `*_TIMEOUT`                                                                                                         | `TimeoutError`               |
| `CAPABILITY_UNSUPPORTED`, `ENGINE_FEATURE_UNSUPPORTED`, `ENGINE_PROTOCOL_UNSUPPORTED`, `ENGINE_VARIANT_UNAVAILABLE` | `UnsupportedCapabilityError` |
| `GATEWAY_PERMISSION_DENIED`, `SESSION_PERMISSION_DENIED`                                                            | `PermissionDeniedError`      |
| `PROFILE_*`, `INVALID_PROFILE`                                                                                      | `ProfileError`               |
| `SESSION_CLOSED`, `SESSION_INTERRUPTED`, `PAGE_CLOSED`, …                                                           | `TargetClosedError`          |
| `GATEWAY_SERVER_BUSY`                                                                                               | `ServerBusyError`            |
| anything else                                                                                                       | `KeresError`                 |

---

## 7. Capability matrix

Generated by tests wherever practical; `Unsupported` cells fail with
`UnsupportedCapabilityError` naming the engine. Never silently emulated.

| Feature (tier)            | Chromium | Gecko    | Camoufox |
| ------------------------- | -------- | -------- | -------- |
| connect / attach (1)      | ✓        | ✓        | ✓        |
| navigation (1)            | ✓        | ✓        | ✓        |
| locators + input (1)      | ✓        | ✓        | ✓        |
| screenshot (1)            | ✓        | ✓        | ✓        |
| text / attributes (1)     | ✓        | ✓        | ✓        |
| waits (1)                 | ✓        | ✓        | ✓        |
| evaluate (2)              | ✓        | ✓        | ✓        |
| cookies (2)               | ✓        | ✓        | ✓        |
| storage (2)               | ✓        | ✓        | ✓        |
| frames list (2)           | ✓        | ✓        | ✓        |
| dialogs (2)               | ✓        | ✓        | ✓        |
| downloads observe (2)     | ✓        | ✗¹       | ✗¹       |
| network observe (2)       | ✓        | ✗¹       | ✗¹       |
| PDF / tracing / video (3) | deferred | deferred | deferred |

¹ Download observation and network interception were deferred capability-gated
in Stage 10 (`CAPABILITY_UNSUPPORTED`); the matrix rows update when those land.

Camoufox honesty notes: environment masking is C++-layer consistent;
`navigator.webdriver` always reports `false` and the disclosure state is not
representable — surfaced through capabilities, never claimed otherwise.

---

## 8. Version policy

- Protocol version pinned to `KERES_GATEWAY_V1`; `connection.info` reports it.
- The package targets Playwright _API shapes_, not Playwright internals; no
  `playwright-core` dependency exists.
- Breaking envelope changes require a new protocol version and a package major.
- Live conformance rides the engine gates
  (`KERES_TEST_PLAYWRIGHT_CHROMIUM|GECKO|CAMOUFOX=1`); skipped, never
  fake-success.
