"""Playwright-style Page over one Keres page id."""

from __future__ import annotations

import base64
from typing import Any, Callable, Dict, List, Optional

from ._errors import from_gateway_error
from ._operations import (
    ActionResult,
    LocatorSpec,
    add_route,
    back,
    batch,
    clear_cookies,
    clear_routes,
    clear_storage,
    dialog_accept,
    dialog_dismiss,
    dialog_input,
    evaluate,
    execute,
    execute_data,
    export_storage_state,
    forward,
    get_cookies,
    get_storage,
    import_storage_state,
    insert_text,
    key_down,
    key_up,
    list_downloads,
    list_frames,
    list_network_requests,
    mouse_click,
    mouse_down,
    mouse_move,
    mouse_up,
    navigate,
    reload,
    screenshot,
    set_cookie,
    set_storage,
    snapshot as snapshot_op,
    wait_for_function,
    wait_for_load_state,
    wait_for_selector,
    wait_for_url,
    wheel,
)
from ._protocol import ErrorShape
from ._operations import Css, Text as _TextSpec, XPath
from .locator import Locator

PageEventHandler = Callable[[Any], None]


def _css_like(selector: str) -> LocatorSpec:
    """Accepts CSS selectors directly; falls back to `xpath=` / `text=` forms."""
    if selector.startswith("xpath="):
        return XPath(expression=selector[len("xpath=") :])
    if selector.startswith("text="):
        return _TextSpec(text=selector[len("text=") :])
    return Css(selector=selector)


class Page:
    """Keres page handle — stable id used by every operation."""

    def __init__(
        self,
        connection: Any,
        session_id: str,
        page_id: str,
        state: Optional[Dict[str, str]] = None,
        on_close: Optional[Callable[[str], None]] = None,
    ) -> None:
        self.id = page_id
        self._connection = connection
        self._session_id = session_id
        self._state = state or {"url": "about:blank", "title": ""}
        self._on_close = on_close
        self._closed = False
        self._listeners: Dict[str, set] = {}
        self._unsubscribe_events = connection.on_event(self._on_transport_event)

    # --- events ------------------------------------------------------------------

    def on(self, event: str, handler: PageEventHandler) -> Callable[[], None]:
        """Subscribes to a page event ('console' | 'dialog' | 'download' | ...)."""
        listeners = self._listeners.setdefault(event, set())
        listeners.add(handler)

        def unsubscribe() -> None:
            listeners.discard(handler)

        return unsubscribe

    def _emit(self, event: str, payload: Any) -> None:
        for handler in list(self._listeners.get(event, ())):
            handler(payload)

    def _on_transport_event(self, channel: str, payload: Any) -> None:
        if channel != "automation" or not isinstance(payload, dict):
            return
        if payload.get("pageId") is not None and payload["pageId"] != self.id:
            return
        kind = payload.get("type")
        if kind in ("NAVIGATION_COMPLETED", "NAVIGATION_STARTED"):
            url = payload.get("url")
            if isinstance(url, str):
                self._state["url"] = url
        elif kind == "CONSOLE_MESSAGE":
            self._emit(
                "console",
                {"level": str(payload.get("level", "log")), "text": str(payload.get("text", ""))},
            )
        elif kind == "DIALOG_OPENED":
            self._emit(
                "dialog",
                {
                    "kind": str(payload.get("kind", "alert")),
                    "message": str(payload.get("message", "")),
                },
            )
        elif kind == "DOWNLOAD_STARTED":
            self._emit(
                "download",
                {
                    "url": str(payload.get("url", "")),
                    "filename": str(payload.get("filename", "")),
                },
            )
        elif kind == "PAGE_ERROR":
            self._emit("pageerror", {"text": str(payload.get("text", ""))})
        elif kind == "NETWORK_REQUEST":
            self._emit(
                "request",
                {
                    "url": str(payload.get("url", "")),
                    "method": str(payload.get("method", "GET")),
                },
            )
        elif kind == "NETWORK_RESPONSE":
            status = payload.get("status")
            self._emit(
                "response",
                {
                    "url": str(payload.get("url", "")),
                    "status": status if isinstance(status, (int, float)) else None,
                },
            )

    # --- execution core -------------------------------------------------------

    async def run(
        self, operation: Dict[str, Any], timeout_ms: Optional[float] = None
    ) -> ActionResult:
        """Runs one operation against this page and unwraps results."""
        self._assert_open()
        return await execute(self._connection, self._session_id, self.id, operation, timeout_ms)

    async def run_data(
        self, operation: Dict[str, Any], timeout_ms: Optional[float] = None
    ) -> Any:
        """Runs one operation and unwraps ``ActionResult.data``."""
        self._assert_open()
        return await execute_data(
            self._connection, self._session_id, self.id, operation, timeout_ms
        )

    def _assert_open(self) -> None:
        if self._closed:
            raise from_gateway_error(
                ErrorShape(code="PAGE_CLOSED", message="the page has been closed", category="SESSION")
            )

    # --- navigation -------------------------------------------------------------

    async def goto(self, url: str, options: Optional[dict] = None) -> Dict[str, Any]:
        options = options or {}
        result = await self.run_data(navigate(url, options), options.get("timeoutMs"))
        self._state["url"] = result.get("url", self._state["url"])
        title = result.get("title")
        if title:
            self._state["title"] = title
        return {"url": result.get("url"), "status": result.get("status")}

    async def reload(self, options: Optional[dict] = None) -> None:
        await self.run(reload(), (options or {}).get("timeoutMs"))

    async def back(self, options: Optional[dict] = None) -> None:
        await self.run(back(), (options or {}).get("timeoutMs"))

    async def forward(self, options: Optional[dict] = None) -> None:
        await self.run(forward(), (options or {}).get("timeoutMs"))

    def url(self) -> str:
        """Last known URL (updated by navigation operations and events)."""
        return self._state["url"]

    async def title(self, options: Optional[dict] = None) -> str:
        snap = await self.snapshot({"maxElements": 0}, (options or {}).get("timeoutMs"))
        self._state["title"] = snap["title"]
        return snap["title"]

    # --- locators ------------------------------------------------------------------

    def locator(self, selector: str) -> Locator:
        return Locator(self, _css_like(selector))

    def frame_locator(self, selector: str) -> "FrameLocator":
        return FrameLocator(self, _css_like(selector))

    def get_by_role(self, role: str, name: Optional[str] = None) -> Locator:
        spec: Dict[str, Any] = {"type": "role", "role": role}
        if name is not None:
            spec["name"] = name
        return Locator(self, _spec_from_dict(spec))

    def get_by_text(self, text: str, exact: bool = False) -> Locator:
        return Locator(self, _spec_from_dict({"type": "text", "text": text, "exact": exact}))

    def get_by_label(self, text: str) -> Locator:
        return Locator(self, _spec_from_dict({"type": "label", "text": text}))

    def get_by_placeholder(self, text: str) -> Locator:
        return Locator(self, _spec_from_dict({"type": "placeholder", "text": text}))

    def get_by_test_id(self, test_id: str) -> Locator:
        return Locator(self, _spec_from_dict({"type": "testId", "id": test_id}))

    # --- waits -------------------------------------------------------------------------

    async def wait_for_selector(
        self, spec: LocatorSpec, options: Optional[dict] = None
    ) -> None:
        options = options or {}
        state = options.get("state", "visible")
        await self.run(
            wait_for_selector(spec, state, options.get("timeoutMs")), options.get("timeoutMs")
        )

    async def wait_for_url(self, pattern: Dict[str, Any], options: Optional[dict] = None) -> None:
        options = options or {}
        await self.run(wait_for_url(pattern, options.get("timeoutMs")), options.get("timeoutMs"))

    async def wait_for_load_state(
        self, state: str = "load", options: Optional[dict] = None
    ) -> None:
        options = options or {}
        await self.run(
            wait_for_load_state(state, options.get("timeoutMs")), options.get("timeoutMs")
        )

    async def wait_for_timeout(self, ms: float) -> None:
        await self.run({"type": "waitForTimeout", "ms": ms})

    async def wait_for_function(self, script: str, timeout_ms: Optional[float] = None) -> None:
        await self.run(wait_for_function(script, timeout_ms), timeout_ms)

    @property
    def keyboard(self) -> "_Keyboard":
        return _Keyboard(self)

    @property
    def mouse(self) -> "_Mouse":
        return _Mouse(self)

    # --- inspection -----------------------------------------------------------------------

    async def snapshot(
        self,
        limits: Optional[Dict[str, Any]] = None,
        timeout_ms: Optional[float] = None,
    ) -> Dict[str, Any]:
        result = await self.run_data(snapshot_op(limits), timeout_ms)
        self._state["url"] = result.get("url", self._state["url"])
        self._state["title"] = result.get("title", self._state["title"])
        return result

    async def screenshot(self, options: Optional[dict] = None) -> bytes:
        options = options or {}
        mode = "fullPage" if options.get("fullPage") is True else "viewport"
        data = await self.run_data(
            screenshot(
                {
                    "mode": mode,
                    "format": options.get("format"),
                    "quality": options.get("quality"),
                }
            ),
            options.get("timeoutMs"),
        )
        return base64.b64decode(data["base64"])

    async def evaluate(self, script: str, timeout_ms: Optional[float] = None) -> Any:
        return await self.run_data(evaluate(script), timeout_ms)

    # --- cookies & storage (Tier 2) ---------------------------------------------------------

    async def cookies(self, timeout_ms: Optional[float] = None) -> List[Dict[str, Any]]:
        return await self.run_data(get_cookies(), timeout_ms)

    async def add_cookie(self, cookie: Dict[str, Any], timeout_ms: Optional[float] = None) -> None:
        await self.run(set_cookie(cookie), timeout_ms)

    async def clear_cookies(self, timeout_ms: Optional[float] = None) -> None:
        await self.run(clear_cookies(), timeout_ms)

    async def storage(
        self, kind: str, timeout_ms: Optional[float] = None
    ) -> List[Dict[str, str]]:
        return await self.run_data(get_storage(kind), timeout_ms)

    async def frames(self, timeout_ms: Optional[float] = None) -> List[Dict[str, Any]]:
        return await self.run_data(list_frames(), timeout_ms)

    async def downloads(self, timeout_ms: Optional[float] = None) -> List[Dict[str, Any]]:
        return await self.run_data(list_downloads(), timeout_ms)

    # --- dialogs -----------------------------------------------------------------------------

    async def dialog_accept(self, timeout_ms: Optional[float] = None) -> None:
        await self.run(dialog_accept(), timeout_ms)

    async def dialog_dismiss(self, timeout_ms: Optional[float] = None) -> None:
        await self.run(dialog_dismiss(), timeout_ms)

    async def dialog_input(self, text: str, timeout_ms: Optional[float] = None) -> None:
        await self.run(dialog_input(text), timeout_ms)

    # --- Stage 12B -----------------------------------------------------------------

    async def storage(
        self, kind: str, timeout_ms: Optional[float] = None
    ) -> List[Dict[str, str]]:
        return await self.run_data(get_storage(kind), timeout_ms)

    async def clear_storage(self, kind: str, timeout_ms: Optional[float] = None) -> None:
        await self.run(clear_storage(kind), timeout_ms)

    async def storage_state(self, timeout_ms: Optional[float] = None) -> Dict[str, Any]:
        return await self.run_data(export_storage_state(), timeout_ms)

    async def set_state(
        self, state: Dict[str, Any], timeout_ms: Optional[float] = None
    ) -> Dict[str, Any]:
        return await self.run_data(import_storage_state(state), timeout_ms)

    async def list_network_requests(self, timeout_ms: Optional[float] = None) -> List[Dict[str, Any]]:
        return await self.run_data(list_network_requests(), timeout_ms)

    async def route(
        self,
        pattern: Any,
        action: Dict[str, Any],
        timeout_ms: Optional[float] = None,
    ) -> None:
        """Registers a declarative route. ``pattern`` is a glob dict or plain glob string."""
        pattern_dict = {"glob": pattern} if isinstance(pattern, str) else pattern
        await self.run(add_route(pattern_dict, action), timeout_ms)

    async def unroute(
        self,
        pattern: Any = None,
        timeout_ms: Optional[float] = None,
    ) -> None:
        pattern_dict = (
            None
            if pattern is None
            else ({"glob": pattern} if isinstance(pattern, str) else pattern)
        )
        await self.run(clear_routes(pattern_dict), timeout_ms)

    async def run_batch(
        self, actions: List[Dict[str, Any]], timeout_ms: Optional[float] = None
    ) -> Dict[str, Any]:
        return await self.run_data(batch(actions), timeout_ms)

    # --- lifecycle --------------------------------------------------------------------------

    async def close(self) -> None:
        """Closes this page through Keres. The session and profile stay alive."""
        self._closed = True
        self._unsubscribe_events()
        try:
            await self._connection.request(
                "page.close", {"sessionId": self._session_id, "pageId": self.id}
            )
        finally:
            if self._on_close is not None:
                self._on_close(self.id)


def _spec_from_dict(spec: Dict[str, Any]) -> LocatorSpec:
    from ._operations import normalize_spec

    return normalize_spec(spec)


class _Keyboard:
    """Playwright-shaped keyboard namespace over governed key operations."""

    def __init__(self, page: Page) -> None:
        self._page = page

    async def down(self, key: str) -> None:
        await self._page.run(key_down(key))

    async def up(self, key: str) -> None:
        await self._page.run(key_up(key))

    async def insert_text(self, text: str) -> None:
        await self._page.run(insert_text(text))

    async def press(self, key: str, timeout_ms: Optional[float] = None) -> None:
        await self._page.run_batch(
            [{"operation": key_down(key)}, {"operation": key_up(key)}], timeout_ms
        )


class _Mouse:
    """Playwright-shaped mouse namespace over governed mouse operations."""

    def __init__(self, page: Page) -> None:
        self._page = page

    async def move(self, x: float, y: float) -> None:
        await self._page.run(mouse_move(x, y))

    async def click(
        self, x: float, y: float, options: Optional[dict] = None
    ) -> None:
        await self._page.run(mouse_click(x, y, (options or {}).get("clickCount")))

    async def down(self) -> None:
        await self._page.run(mouse_down())

    async def up(self) -> None:
        await self._page.run(mouse_up())

    async def wheel(self, delta_x: float, delta_y: float) -> None:
        await self._page.run(wheel(delta_x, delta_y))


class FrameLocator:
    """A locator factory scoped to an ``<iframe>`` selected by CSS."""

    def __init__(self, page: Page, frame: LocatorSpec) -> None:
        self._page = page
        self._frame = frame

    def locator(self, selector: str) -> Locator:
        return Locator(self._page, _css_like(selector), frame=self._frame)

    def get_by_text(self, text: str, exact: bool = False) -> Locator:
        return Locator(
            self._page,
            _spec_from_dict({"type": "text", "text": text, "exact": exact}),
            frame=self._frame,
        )
