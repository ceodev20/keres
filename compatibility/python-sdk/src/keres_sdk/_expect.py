"""Web-first auto-retrying assertions (Playwright ``expect`` shape).

Polling is client-side over governed read operations — no new wire semantics.
Works from both API flavors: probes transparently await async locator/page
methods when driven through :mod:`keres_playwright.async_api`, and run
synchronously through the sync facade.
"""

from __future__ import annotations

import asyncio
import fnmatch
import inspect
import time
from typing import Any, Callable, Optional

DEFAULT_TIMEOUT_MS = 5_000
DEFAULT_INTERVAL_MS = 100


class KeresExpectationError(AssertionError):
    """Raised when an assertion does not pass within its deadline."""

    def __init__(self, assertion: str, expected: str, received: str) -> None:
        super().__init__(
            f"expect({assertion}) failed\n\nExpected: {expected}\nReceived: {received}"
        )
        self.assertion = assertion
        self.expected = expected
        self.received = received


async def _poll_until(
    assertion: str,
    expected_description: str,
    deadline_ms: float,
    interval_ms: float,
    probe: Callable[[], Any],
) -> None:
    """``probe`` returns an ``(ok, received)`` tuple or an awaitable of one."""
    started_ms = time.monotonic() * 1000
    received = "unknown"
    while time.monotonic() * 1000 - started_ms < deadline_ms:
        result = probe()
        if inspect.isawaitable(result):
            result = await result
        ok, received = result
        if ok:
            return
        await asyncio.sleep(interval_ms / 1000)
    raise KeresExpectationError(assertion, expected_description, received)


def _bool_probe(value: Any) -> Any:
    """Adapts a sync-or-async boolean into an ``(ok, received)`` tuple."""
    if inspect.isawaitable(value):

        async def runner() -> tuple:
            got = bool(await value)
            return got, str(got)

        return runner()
    got = bool(value)
    return got, str(got)


def _text_probe(value: Any, predicate: Callable[[str], bool]) -> Any:
    """Adapts a sync-or-async text into a predicate-checked tuple."""
    if inspect.isawaitable(value):

        async def runner() -> tuple:
            text = (await value) or ""
            return predicate(text), text

        return runner()
    text = value or ""
    return predicate(text), text


def _opts(options: Optional[dict]) -> dict:
    return options or {}


def expect(target: Any) -> Any:
    """Playwright-style entry point. Returns an assertion object."""
    if target.__class__.__name__ in ("Page", "SyncPage"):
        return PageAssertions(target)
    return LocatorAssertions(target)


class LocatorAssertions:
    def __init__(self, locator: Any) -> None:
        self._locator = locator

    def to_be_visible(self, options: Optional[dict] = None) -> Any:
        o = _opts(options)
        return _poll_until(
            "locator.to_be_visible",
            "visible",
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            lambda: _bool_probe(self._locator.is_visible()),
        )

    def to_be_hidden(self, options: Optional[dict] = None) -> Any:
        o = _opts(options)

        def probe() -> Any:
            value = self._locator.is_visible()
            if inspect.isawaitable(value):

                async def runner() -> tuple:
                    visible = bool(await value)
                    return not visible, "hidden" if not visible else "visible"

                return runner()
            return not value, "hidden" if not value else "visible"

        return _poll_until(
            "locator.to_be_hidden",
            "hidden",
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            probe,
        )

    def to_be_enabled(self, options: Optional[dict] = None) -> Any:
        o = _opts(options)
        return _poll_until(
            "locator.to_be_enabled",
            "enabled",
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            lambda: _bool_probe(self._locator.is_enabled()),
        )

    def to_be_checked(self, expected: bool = True, options: Optional[dict] = None) -> Any:
        o = _opts(options)
        return _poll_until(
            "locator.to_be_checked",
            str(expected),
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            lambda: _bool_probe(self._locator.is_checked() == expected),
        )

    def to_be_editable(self, options: Optional[dict] = None) -> Any:
        o = _opts(options)
        return _poll_until(
            "locator.to_be_editable",
            "editable",
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            lambda: _bool_probe(self._locator.is_editable()),
        )

    def to_have_text(self, text: str, options: Optional[dict] = None) -> Any:
        o = _opts(options)
        exact = o.get("exact", True)
        return _poll_until(
            "locator.to_have_text",
            text,
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            lambda: _text_probe(
                self._locator.text_content(options=o),
                (lambda actual: actual == text) if exact else (lambda actual: text in actual),
            ),
        )

    def to_contain_text(self, text: str, options: Optional[dict] = None) -> Any:
        merged = dict(_opts(options))
        merged["exact"] = False
        return self.to_have_text(text, merged)

    def to_have_value(self, value: str, options: Optional[dict] = None) -> Any:
        o = _opts(options)
        return _poll_until(
            "locator.to_have_value",
            value,
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            lambda: _text_probe(
                self._locator.get_property("value", options=o),
                lambda actual: str(actual) == value,
            ),
        )

    def to_have_attribute(self, name: str, value: str, options: Optional[dict] = None) -> Any:
        o = _opts(options)
        return _poll_until(
            "locator.to_have_attribute",
            f'{name}="{value}"',
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            lambda: _text_probe(
                self._locator.get_attribute(name, options=o),
                lambda actual: str(actual) == value,
            ),
        )


class PageAssertions:
    def __init__(self, page: Any) -> None:
        self._page = page

    def to_have_title(self, title: str, options: Optional[dict] = None) -> Any:
        o = _opts(options)
        exact = o.get("exact", True)
        return _poll_until(
            "page.to_have_title",
            title,
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            lambda: _text_probe(
                self._page.title(options=o),
                (lambda actual: actual == title) if exact else (lambda actual: title in actual),
            ),
        )

    def to_have_url(self, pattern: str, options: Optional[dict] = None) -> Any:
        o = _opts(options)
        use_glob = o.get("glob", "*" in pattern)

        def matcher(candidate: str) -> bool:
            if use_glob:
                return fnmatch.fnmatchcase(candidate, pattern)
            return candidate == pattern

        return _poll_until(
            "page.to_have_url",
            pattern,
            o.get("timeoutMs", DEFAULT_TIMEOUT_MS),
            o.get("intervalMs", DEFAULT_INTERVAL_MS),
            lambda: (matcher(self._page.url()), self._page.url()),
        )
