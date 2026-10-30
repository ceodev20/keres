"""Sync API — blocking facade over the async core.

Runs one private event loop on a background thread and marshals calls with
`run_coroutine_threadsafe`, the same architectural shape Playwright-Python
uses for its sync surface. Locator actions stay coroutines in both flavors,
mirroring Playwright's own semantics.

```python
from keres_playwright import keres

browser = keres.connect({"profile": "sales-profile"})
page = browser.new_page()
page.goto("https://example.com")
print(page.title())
browser.close()  # disconnects; the profile stays alive in Keres
```
"""

from __future__ import annotations

import asyncio
import threading
from typing import Any, Callable, Coroutine, Dict, List, Optional

from ._errors import ConnectionError
from .async_api import ConnectOptions, connect as _connect_async
from .browser import Browser as _BrowserCore
from .locator import Locator as _Locator
from .page import Page as _Page


class _LoopRunner:
    """Owns a private event loop on a daemon thread."""

    def __init__(self) -> None:
        self._loop = asyncio.new_event_loop()
        self._thread = threading.Thread(
            target=self._loop.run_forever, name="keres-playwright", daemon=True
        )
        self._thread.start()

    def run(self, coro: Coroutine) -> Any:
        return asyncio.run_coroutine_threadsafe(coro, self._loop).result()

    def stop(self) -> None:
        try:
            self._loop.call_soon_threadsafe(self._loop.stop)
            self._thread.join(timeout=5)
        finally:
            self._loop.close()


class _SyncBase:
    def __init__(self, core: Any, runner: Optional[_LoopRunner]) -> None:
        self._core = core
        self._runner = runner

    def _call(self, coro_factory: Callable[[], Coroutine]) -> Any:
        assert self._runner is not None
        return self._runner.run(coro_factory())


class SyncLocator(_SyncBase):
    """Blocking view over :class:`keres_playwright.locator.Locator`."""

    def click(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.click(options))

    def dblclick(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.dblclick(options))

    def fill(self, value: str, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.fill(value, options))

    def type(self, text: str, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.type(text, options))

    def press(self, key: str, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.press(key, options))

    def select_option(self, values: Any, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.select_option(values, options))

    def check(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.check(options))

    def uncheck(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.uncheck(options))

    def hover(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.hover(options))

    def focus(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.focus(options))

    def text_content(self, options: Optional[dict] = None) -> Any:
        return self._call(lambda: self._core.text_content(options))

    def get_attribute(self, name: str, options: Optional[dict] = None) -> Any:
        return self._call(lambda: self._core.get_attribute(name, options))

    def is_visible(self) -> bool:
        return self._call(self._core.is_visible)

    def is_enabled(self) -> bool:
        return self._call(self._core.is_enabled)

    def is_checked(self) -> bool:
        return self._call(self._core.is_checked)

    def is_editable(self) -> bool:
        return self._call(self._core.is_editable)

    def wait_for(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.wait_for(options))

    # --- Stage 12B ---------------------------------------------------------------

    def blur(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.blur(options))

    def scroll_into_view_if_needed(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.scroll_into_view_if_needed(options))

    def set_input_files(self, files: Any, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.set_input_files(files, options))

    def screenshot(self, options: Optional[dict] = None) -> bytes:
        return self._call(lambda: self._core.screenshot(options))

    def get_property(self, name: str, options: Optional[dict] = None) -> Any:
        return self._call(lambda: self._core.get_property(name, options))

    def inner_html(self, options: Optional[dict] = None) -> Any:
        return self._call(lambda: self._core.inner_html(options))


class SyncPage(_SyncBase):
    """Blocking view over :class:`keres_playwright.page.Page`."""

    @property
    def id(self) -> str:
        """Keres page id — stable identifier used by every operation."""
        return self._core.id

    def goto(self, url: str, options: Optional[dict] = None) -> Dict[str, Any]:
        return self._call(lambda: self._core.goto(url, options))

    def reload(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.reload(options))

    def back(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.back(options))

    def forward(self, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.forward(options))

    def url(self) -> str:
        return self._core.url()

    def title(self, options: Optional[dict] = None) -> str:
        return self._call(lambda: self._core.title(options))

    def locator(self, selector: str) -> SyncLocator:
        return SyncLocator(self._core.locator(selector), self._runner)

    def get_by_role(self, role: str, name: Optional[str] = None) -> SyncLocator:
        return SyncLocator(self._core.get_by_role(role, name), self._runner)

    def get_by_text(self, text: str, exact: bool = False) -> SyncLocator:
        return SyncLocator(self._core.get_by_text(text, exact), self._runner)

    def get_by_label(self, text: str) -> SyncLocator:
        return SyncLocator(self._core.get_by_label(text), self._runner)

    def get_by_placeholder(self, text: str) -> SyncLocator:
        return SyncLocator(self._core.get_by_placeholder(text), self._runner)

    def get_by_test_id(self, test_id: str) -> SyncLocator:
        return SyncLocator(self._core.get_by_test_id(test_id), self._runner)

    def wait_for_selector(self, spec: Any, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.wait_for_selector(spec, options))

    def wait_for_url(self, pattern: Any, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.wait_for_url(pattern, options))

    def wait_for_load_state(self, state: str = "load", options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.wait_for_load_state(state, options))

    def wait_for_timeout(self, ms: float) -> None:
        self._call(lambda: self._core.wait_for_timeout(ms))

    def snapshot(
        self, limits: Optional[Dict[str, Any]] = None, timeout_ms: Optional[float] = None
    ) -> Dict[str, Any]:
        return self._call(lambda: self._core.snapshot(limits, timeout_ms))

    def screenshot(self, options: Optional[dict] = None) -> bytes:
        return self._call(lambda: self._core.screenshot(options))

    def evaluate(self, script: str, timeout_ms: Optional[float] = None) -> Any:
        return self._call(lambda: self._core.evaluate(script, timeout_ms))

    def cookies(self, timeout_ms: Optional[float] = None) -> List[Dict[str, Any]]:
        return self._call(lambda: self._core.cookies(timeout_ms))

    def add_cookie(self, cookie: Dict[str, Any], timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.add_cookie(cookie, timeout_ms))

    def clear_cookies(self, timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.clear_cookies(timeout_ms))

    def storage(self, kind: str, timeout_ms: Optional[float] = None) -> List[Dict[str, str]]:
        return self._call(lambda: self._core.storage(kind, timeout_ms))

    def frames(self, timeout_ms: Optional[float] = None) -> List[Dict[str, Any]]:
        return self._call(lambda: self._core.frames(timeout_ms))

    def downloads(self, timeout_ms: Optional[float] = None) -> List[Dict[str, Any]]:
        return self._call(lambda: self._core.downloads(timeout_ms))

    def dialog_accept(self, timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.dialog_accept(timeout_ms))

    def dialog_dismiss(self, timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.dialog_dismiss(timeout_ms))

    # --- Stage 12B ---------------------------------------------------------------

    @property
    def keyboard(self) -> Any:
        return _SyncKeyboard(self._core, self._runner)

    @property
    def mouse(self) -> Any:
        return _SyncMouse(self._core, self._runner)

    def frame_locator(self, selector: str) -> SyncLocator:
        core_frame = self._core.frame_locator(selector)
        return _SyncFrameLocator(core_frame, self._runner)

    def wait_for_function(self, script: str, timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.wait_for_function(script, timeout_ms))

    def clear_storage(self, kind: str, timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.clear_storage(kind, timeout_ms))

    def storage_state(self, timeout_ms: Optional[float] = None) -> Dict[str, Any]:
        return self._call(lambda: self._core.storage_state(timeout_ms))

    def set_state(self, state: Dict[str, Any], timeout_ms: Optional[float] = None) -> Dict[str, Any]:
        return self._call(lambda: self._core.set_state(state, timeout_ms))

    def list_network_requests(self, timeout_ms: Optional[float] = None) -> List[Dict[str, Any]]:
        return self._call(lambda: self._core.list_network_requests(timeout_ms))

    def route(self, pattern: Any, action: Dict[str, Any], timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.route(pattern, action, timeout_ms))

    def unroute(self, pattern: Any = None, timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.unroute(pattern, timeout_ms))

    def run_batch(
        self, actions: List[Dict[str, Any]], timeout_ms: Optional[float] = None
    ) -> Dict[str, Any]:
        return self._call(lambda: self._core.run_batch(actions, timeout_ms))

    def dialog_input(self, text: str, timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.dialog_input(text, timeout_ms))

    def on(self, event: str, handler: Callable[[Any], None]) -> Callable[[], None]:
        """Subscribes to page events. Handlers run on the client loop thread;
        keep them quick or dispatch to your own threads."""
        return self._core.on(event, handler)

    def close(self) -> None:
        self._call(self._core.close)


class SyncContext(_SyncBase):
    """Playwright BrowserContext view over the same Keres session."""

    def pages(self) -> List[SyncPage]:
        return [SyncPage(page, self._runner) for page in self._core.pages()]

    def new_page(self) -> SyncPage:
        core_page = self._call(self._core.new_page)
        return SyncPage(core_page, self._runner)

    def cookies(self, timeout_ms: Optional[float] = None) -> List[Dict[str, Any]]:
        return self._call(lambda: self._core.cookies(timeout_ms))


class SyncBrowser(_SyncBase):
    """The Playwright-facing browser handle (blocking flavor).

    Maps onto ONE Keres session bound to the profile chosen at connect time.
    ``close()`` disconnects the automation client only; Keres owns the session
    and profile lifecycle.
    """

    @property
    def session_id(self) -> str:
        return self._core.session_id

    @property
    def engine(self) -> str:
        return self._core.engine

    @property
    def attached(self) -> bool:
        return self._core.attached

    def contexts(self) -> List[SyncContext]:
        return [SyncContext(context, self._runner) for context in self._core.contexts()]

    def new_page(self) -> SyncPage:
        core_page = self._call(self._core.new_page)
        return SyncPage(core_page, self._runner)

    def pages_list(self) -> List[SyncPage]:
        return [SyncPage(page, self._runner) for page in self._core.pages_list()]

    def close_page(self, page_id: str) -> None:
        self._call(lambda: self._core.close_page(page_id))

    def capabilities(self) -> List[Dict[str, str]]:
        return self._call(self._core.capabilities)

    def refresh_pages(self) -> List[SyncPage]:
        cores = self._call(self._core.refresh_pages)
        return [SyncPage(page, self._runner) for page in cores]

    def close(self) -> None:
        try:
            self._call(self._core.close)
        finally:
            if self._runner is not None:
                self._runner.stop()


def connect(options: ConnectOptions) -> SyncBrowser:
    """Connects synchronously; see :mod:`keres_playwright.async_api`."""
    profile = options.get("profile")
    if not profile:
        raise ConnectionError("connect({'profile': ...}) is required")
    runner = _LoopRunner()
    try:
        core: _BrowserCore = runner.run(_connect_async(options))
        return SyncBrowser(core, runner)
    except Exception:
        runner.stop()
        raise


from .async_api import _gateway_request as _gw_async


class _ProfilesSync:
    @staticmethod
    def list(options=None):
        return asyncio.run(_gw_async("profiles.list", {}, options))

    @staticmethod
    def get(profile_id, options=None):
        return asyncio.run(_gw_async("profile.get", {"profileId": profile_id}, options))

    @staticmethod
    def create(request=None, options=None):
        return asyncio.run(_gw_async("profile.create", request or {}, options))

    @staticmethod
    def update(profile_id, request=None, options=None):
        return asyncio.run(_gw_async("profile.update", {"profileId": profile_id, **(request or {})}, options))

    @staticmethod
    def delete(profile_id, force=False, options=None):
        return asyncio.run(_gw_async("profile.delete", {"profileId": profile_id, "force": force}, options))

    @staticmethod
    def launch(profile_id, options=None):
        return asyncio.run(_gw_async("profile.launch", {"profileId": profile_id}, options))

    @staticmethod
    def stop(profile_id, options=None):
        return asyncio.run(_gw_async("profile.stop", {"profileId": profile_id}, options))


class _SessionsSync:
    @staticmethod
    def list(options=None):
        return asyncio.run(_gw_async("sessions.list", {}, options))

    @staticmethod
    def close(session_id, options=None):
        return asyncio.run(_gw_async("session.close", {"sessionId": session_id}, options))


class _WorkflowsSync:
    @staticmethod
    def list(options=None):
        return asyncio.run(_gw_async("workflows.list", {}, options))

    @staticmethod
    def get(recording_id, options=None):
        return asyncio.run(_gw_async("workflow.get", {"recordingId": recording_id}, options))

    @staticmethod
    def replay(request=None, options=None):
        return asyncio.run(_gw_async("workflow.replay", request or {}, options))


class _KeresSync:
    connect = staticmethod(connect)
    profiles = _ProfilesSync
    sessions = _SessionsSync
    workflows = _WorkflowsSync

    @staticmethod
    def info(options=None):
        return asyncio.run(_gw_async("connection.info", {}, options))


keres = _KeresSync()

__all__ = [
    "keres",
    "SyncBrowser",
    "SyncContext",
    "SyncPage",
    "SyncLocator",
]


class _SyncKeyboard:
    """Blocking keyboard namespace over the async core."""

    def __init__(self, core: Any, runner: Optional[_LoopRunner]) -> None:
        self._core = core.keyboard
        self._runner = runner

    def _call(self, coro_factory: Callable[[], Coroutine]) -> Any:
        assert self._runner is not None, "sync API requires a loop runner"
        return self._runner.run(coro_factory())

    def down(self, key: str) -> None:
        self._call(lambda: self._core.down(key))

    def up(self, key: str) -> None:
        self._call(lambda: self._core.up(key))

    def insert_text(self, text: str) -> None:
        self._call(lambda: self._core.insert_text(text))

    def press(self, key: str, timeout_ms: Optional[float] = None) -> None:
        self._call(lambda: self._core.press(key, timeout_ms))


class _SyncMouse:
    """Blocking mouse namespace over the async core."""

    def __init__(self, core: Any, runner: Optional[_LoopRunner]) -> None:
        self._core = core.mouse
        self._runner = runner

    def _call(self, coro_factory: Callable[[], Coroutine]) -> Any:
        assert self._runner is not None, "sync API requires a loop runner"
        return self._runner.run(coro_factory())

    def move(self, x: float, y: float) -> None:
        self._call(lambda: self._core.move(x, y))

    def click(self, x: float, y: float, options: Optional[dict] = None) -> None:
        self._call(lambda: self._core.click(x, y, options))

    def down(self) -> None:
        self._call(self._core.down)

    def up(self) -> None:
        self._call(self._core.up)

    def wheel(self, delta_x: float, delta_y: float) -> None:
        self._call(lambda: self._core.wheel(delta_x, delta_y))


class _SyncFrameLocator:
    """Blocking view over :class:`keres_playwright.page.FrameLocator`."""

    def __init__(self, core: Any, runner: Optional[_LoopRunner]) -> None:
        self._core = core
        self._runner = runner

    def locator(self, selector: str) -> SyncLocator:
        return SyncLocator(self._core.locator(selector), self._runner)

    def get_by_text(self, text: str, exact: bool = False) -> SyncLocator:
        return SyncLocator(self._core.get_by_text(text, exact), self._runner)
