# keres-sdk

Keres SDK for Python: Playwright-style browser automation plus profile, session,
and workflow management for [Keres Browser](https://keres.browser). Connects to
the local Keres Automation Gateway; Keres owns profiles, sessions, and the
browser runtime (Chromium, Gecko, Camoufox).

> Keres is a web browser, profile manager, and automation platform. This client
> drives browsers through a governed local API - it makes no claims about
> bypassing third-party systems.

## Install

```bash
pip install keres-sdk
```

Requires Python 3.10+ and the Keres desktop app running locally. The old
`keres-playwright` package is a deprecated shim that re-exports this one.

## Quickstart

```python
from keres_sdk import keres

browser = keres.connect({"profile": "sales-profile"})
page = browser.new_page()
page.goto("https://example.com")
print(page.title())
page.get_by_role("button", name="Sign in").click()
browser.close()  # disconnects; the profile stays alive in Keres
```

Async flavor:

```python
import asyncio
from keres_sdk.async_api import keres

async def main():
    browser = await keres.connect({"profile": "sales-profile"})
    page = await browser.new_page()
    await page.goto("https://example.com")
    print(await page.title())
    await browser.close()

asyncio.run(main())
```

## Manage profiles and workflows

The same connection helper manages Keres itself, without opening a browser:

```python
from keres_sdk import keres

print(keres.profiles.list())
keres.profiles.create({"name": "Client A", "engine": "automatic"})
keres.profiles.launch("Client A")

print(keres.sessions.list())
print(keres.workflows.list())
keres.workflows.replay({"recordingId": "rec_123", "profile": "Client A"})

keres.profiles.stop("Client A")
```

Async equivalents live on `keres_sdk.async_api` and return coroutines. Every
management call accepts an optional `options` dict with `endpoint`, `token`, and
`timeoutMs`.

## Concepts

- **Profile = Context.** A `Browser` maps onto one Keres session bound to the
  profile chosen at connect time. Persistent identity (cookies, storage,
  network configuration) lives with the Keres profile - not with this handle.
- **`close()` is disconnect-only.** Sessions and profiles remain managed by
  Keres after the client disconnects.
- **Explicit profiles.** `connect` requires `{"profile": ...}`; desktop-user
  sessions are never adopted silently.
- **Auto-waiting is server-side**, delegated to the Keres Automation API wait
  engine. The client builds no second waiting implementation.

## Errors

Error names follow Playwright conventions (`TimeoutError`, ...) while every
error carries the original structured Keres code:

```python
from keres_sdk import TimeoutError, KeresError

try:
    page.goto("https://example.com", timeout_ms=5000)
except TimeoutError as exc:
    print(exc.code)  # e.g. NAVIGATION_TIMEOUT
```

## Endpoint and token resolution

1. Explicit options: `connect({"endpoint": ..., "token": ...})`
2. Environment: `KERES_GATEWAY_ENDPOINT`, `KERES_GATEWAY_TOKEN`
3. Discovery file published by the running app:
   `%APPDATA%\com.keres.browser\gateway\endpoint.json` (Windows),
   `~/Library/Application Support/com.keres.browser/gateway/endpoint.json`
   (macOS), `$XDG_CONFIG_HOME/com.keres.browser/gateway/endpoint.json`
   (Linux). Reveal the token in Keres Settings -> Developer automation.

The token is sent as the first WebSocket frame - never placed in URLs or logs.

## Capability matrix

Engine support per operation is documented in
[`api/PLAYWRIGHT_API.md`](../../api/PLAYWRIGHT_API.md); unsupported operations
raise `UnsupportedCapabilityError` naming the engine.

## License

MIT
