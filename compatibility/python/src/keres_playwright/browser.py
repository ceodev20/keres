"""The Playwright-facing browser handle over one Keres session.

Maps onto ONE Keres session bound to the profile chosen at connect time —
never a new browser process. ``close()`` disconnects the automation client
only; Keres owns the session and profile lifecycle.
"""

from __future__ import annotations

from typing import Any, Dict, List, Optional

from .page import Page


class Context:
    """Playwright BrowserContext view over the same Keres session.

    Profile ≠ Context: the persistent identity stays with the Keres profile.
    """

    def __init__(self, browser: "Browser") -> None:
        self._browser = browser

    def pages(self) -> List[Page]:
        return self._browser.pages_list()

    def new_page(self):
        return self._browser.new_page()

    async def cookies(self, timeout_ms: Optional[float] = None):
        pages = self._browser.pages_list()
        if not pages:
            return []
        return await pages[0].cookies(timeout_ms)


class Browser:
    def __init__(self, connection: Any, result: Dict[str, Any]) -> None:
        self._connection = connection
        self.session_id: str = result["session"]["sessionId"]
        self.engine: str = result["session"]["engine"]
        self.attached: bool = bool(result.get("attached", False))
        self._pages: Dict[str, Page] = {}
        for summary in result.get("pages", []):
            self._track_page(summary)

    def contexts(self) -> List[Context]:
        """The single default context view over this Keres session."""
        return [Context(self)]

    async def new_page(self) -> Page:
        existing = list(self._pages.values())
        if existing:
            # Keres sessions auto-create one page at connect — reuse it exactly once.
            return existing[0]
        summary = await self._connection.request(
            "page.create", {"sessionId": self.session_id}
        )
        return self._track_page(summary)

    def pages_list(self) -> List[Page]:
        return list(self._pages.values())

    async def close_page(self, page_id: str) -> None:
        page = self._pages.get(page_id)
        if page is not None:
            await page.close()
            return
        await self._connection.request(
            "page.close", {"sessionId": self.session_id, "pageId": page_id}
        )

    async def close(self) -> None:
        """Disconnects the client. The Keres session/profile remain running."""
        self._pages.clear()
        await self._connection.close()

    async def capabilities(self) -> List[Dict[str, str]]:
        result = await self._connection.request(
            "automation.capabilities", {"sessionId": self.session_id}
        )
        return result.get("capabilities", []) if isinstance(result, dict) else []

    # --- internal ---------------------------------------------------------------

    def _track_page(self, summary: Dict[str, Any]) -> Page:
        page_id = summary["pageId"]
        if page_id in self._pages:
            return self._pages[page_id]
        connection = self._connection
        pages = self._pages

        def remove(closed_id: str) -> None:
            pages.pop(closed_id, None)

        page = Page(
            connection,
            self.session_id,
            page_id,
            {"url": summary.get("url", "about:blank"), "title": summary.get("title", "")},
            remove,
        )
        self._pages[page_id] = page
        return page

    async def refresh_pages(self) -> List[Page]:
        result = await self._connection.request("pages.list", {"sessionId": self.session_id})
        for summary in result.get("pages", []):
            page_id = summary["pageId"]
            if page_id not in self._pages:
                self._track_page(summary)
            else:
                page = self._pages[page_id]
                page._state = {
                    "url": summary.get("url", page.url()),
                    "title": summary.get("title", ""),
                }
        return self.pages_list()
