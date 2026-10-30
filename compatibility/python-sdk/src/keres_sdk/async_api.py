"""Async API â€” the native shape of this client.

```python
import asyncio
from keres_sdk.async_api import keres

async def main():
    browser = await keres.connect({"profile": "sales-profile"})
    page = await browser.new_page()
    await page.goto("https://example.com")
    print(await page.title())
    await browser.close()  # disconnects; the profile stays alive in Keres

asyncio.run(main())
```
"""

from __future__ import annotations

from typing import Any, Dict, Optional

from ._errors import ConnectionError
from ._resolution import resolve_endpoint, resolve_token
from ._transport import GatewayConnection
from .browser import Browser
from .page import Page
from .locator import Locator
from ._expect import expect, KeresExpectationError


class ConnectOptions(dict):
    """`{"profile": str, "endpoint"?: str, "token"?: str, "timeoutMs"?: float}`"""


async def connect(options: ConnectOptions) -> Browser:
    """Connects to the local Keres gateway and attaches to (or launches) the
    requested profile's session. Profile selection is explicit and required;
    desktop-user sessions are never adopted."""
    profile = options.get("profile")
    if not profile:
        raise ConnectionError("connect({'profile': ...}) is required")
    endpoint = resolve_endpoint(options.get("endpoint"))
    token = resolve_token(options.get("token"))
    timeout_ms = options.get("timeoutMs")
    connection = await GatewayConnection.connect(
        endpoint, token, timeout_ms if timeout_ms is not None else 15_000
    )
    try:
        result = await connection.request("connect", {"profileId": profile}, timeout_ms)
        return Browser(connection, result)
    except Exception:
        try:
            await connection.close()
        except Exception:  # noqa: BLE001 - best effort teardown
            pass
        raise


class _KeresAsync:
    """Namespace shaped like Playwright's browser-type entry points."""

    connect = staticmethod(connect)


keres = _KeresAsync()

__all__ = ["keres", "Browser", "Page", "Locator", "ConnectOptions", "expect", "KeresExpectationError"]

async def _gateway_request(method: str, params: dict | None = None, options: dict | None = None) -> Any:
    opts = options or {}
    endpoint = resolve_endpoint(opts.get("endpoint"))
    token = resolve_token(opts.get("token"))
    timeout_ms = opts.get("timeoutMs", 15_000)
    connection = await GatewayConnection.connect(endpoint, token, timeout_ms)
    try:
        return await connection.request(method, params or {}, timeout_ms)
    finally:
        try:
            await connection.close()
        except Exception:  # noqa: BLE001
            pass


class _ProfilesAsync:
    list = staticmethod(lambda options=None: _gateway_request("profiles.list", {}, options))
    get = staticmethod(lambda profile_id, options=None: _gateway_request("profile.get", {"profileId": profile_id}, options))
    create = staticmethod(lambda request, options=None: _gateway_request("profile.create", request or {}, options))
    update = staticmethod(lambda profile_id, request=None, options=None: _gateway_request("profile.update", {"profileId": profile_id, **(request or {})}, options))
    delete = staticmethod(lambda profile_id, force=False, options=None: _gateway_request("profile.delete", {"profileId": profile_id, "force": force}, options))
    launch = staticmethod(lambda profile_id, options=None: _gateway_request("profile.launch", {"profileId": profile_id}, options))
    stop = staticmethod(lambda profile_id, options=None: _gateway_request("profile.stop", {"profileId": profile_id}, options))


class _SessionsAsync:
    list = staticmethod(lambda options=None: _gateway_request("sessions.list", {}, options))
    close = staticmethod(lambda session_id, options=None: _gateway_request("session.close", {"sessionId": session_id}, options))


class _WorkflowsAsync:
    list = staticmethod(lambda options=None: _gateway_request("workflows.list", {}, options))
    get = staticmethod(lambda recording_id, options=None: _gateway_request("workflow.get", {"recordingId": recording_id}, options))
    replay = staticmethod(lambda request, options=None: _gateway_request("workflow.replay", request or {}, options))


class _KeresAsync:
    connect = staticmethod(connect)
    profiles = _ProfilesAsync
    sessions = _SessionsAsync
    workflows = _WorkflowsAsync
    info = staticmethod(lambda options=None: _gateway_request("connection.info", {}, options))


keres = _KeresAsync()
