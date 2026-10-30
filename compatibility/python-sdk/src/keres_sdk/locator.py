"""A lazy handle to one element-matching rule, resolved at action time by
the Keres engine adapters (never a stale client-side element id).

Locator actions are coroutines in both API flavors, mirroring Playwright's
own semantics for async locators.
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Any, List, Optional, Sequence, Union

from ._errors import KeresError
from ._operations import (
    Css,
    LocatorSpec,
    blur,
    check,
    clear_storage,
    click,
    double_click,
    export_storage_state,
    fill,
    focus,
    get_attribute,
    get_html,
    get_property,
    get_text,
    hover,
    import_storage_state,
    is_checked,
    is_editable,
    is_enabled,
    is_visible,
    press,
    scroll_into_view,
    select_option,
    set_input_files,
    screenshot_element,
    type_text,
    uncheck,
)
if TYPE_CHECKING:
    from .page import Page


class Locator:
    def __init__(
        self, page: "Page", spec: LocatorSpec, frame: Optional[LocatorSpec] = None
    ) -> None:
        self._page = page
        self._spec: LocatorSpec = spec
        self._frame: Optional[LocatorSpec] = frame
        self._ref: Optional[str] = None

    @classmethod
    def from_ref(cls, page: "Page", ref_id: str) -> "Locator":
        """Resolves via an explicit snapshot ref instead of a locator."""
        instance = cls(page, Css(selector="__ref__"))
        instance._ref = ref_id
        return instance

    @property
    def _source(self) -> Union[LocatorSpec, str]:
        if self._ref is not None:
            return self._ref
        if self._frame is not None:
            # FrameTargetSpec composition understood by _target_from.
            return {"frame": self._frame, "locator": self._spec}
        return self._spec

    async def click(self, options: Optional[dict] = None) -> None:
        await self._page.run(click(self._source, (options or {}).get("clickCount")), (options or {}).get("timeoutMs"))

    async def dblclick(self, options: Optional[dict] = None) -> None:
        await self._page.run(double_click(self._source), (options or {}).get("timeoutMs"))

    async def fill(self, value: str, options: Optional[dict] = None) -> None:
        await self._page.run(fill(self._source, value), (options or {}).get("timeoutMs"))

    async def type(self, text: str, options: Optional[dict] = None) -> None:
        """Types like a keyboard (per-key events); use ``fill`` for direct set."""
        await self._page.run(type_text(self._source, text), (options or {}).get("timeoutMs"))

    async def press(self, key: str, options: Optional[dict] = None) -> None:
        await self._page.run(press(self._source, key), (options or {}).get("timeoutMs"))

    async def select_option(
        self, values: Union[str, Sequence[str]], options: Optional[dict] = None
    ) -> None:
        selected: List[str] = [values] if isinstance(values, str) else list(values)
        await self._page.run(select_option(self._source, selected), (options or {}).get("timeoutMs"))

    async def check(self, options: Optional[dict] = None) -> None:
        await self._page.run(check(self._source), (options or {}).get("timeoutMs"))

    async def uncheck(self, options: Optional[dict] = None) -> None:
        await self._page.run(uncheck(self._source), (options or {}).get("timeoutMs"))

    async def hover(self, options: Optional[dict] = None) -> None:
        await self._page.run(hover(self._source), (options or {}).get("timeoutMs"))

    async def focus(self, options: Optional[dict] = None) -> None:
        await self._page.run(focus(self._source), (options or {}).get("timeoutMs"))

    async def text_content(self, options: Optional[dict] = None) -> Optional[str]:
        return await self._page.run_data(get_text(self._source), (options or {}).get("timeoutMs"))

    async def get_attribute(self, name: str, options: Optional[dict] = None) -> Optional[str]:
        return await self._page.run_data(
            get_attribute(self._source, name), (options or {}).get("timeoutMs")
        )

    async def is_visible(self) -> bool:
        # Playwright semantics: a missing element is simply not visible.
        try:
            return (await self._page.run_data(is_visible(self._source))) is True
        except KeresError as error:
            if error.code == "ELEMENT_NOT_FOUND":
                return False
            raise

    async def is_enabled(self) -> bool:
        try:
            return (await self._page.run_data(is_enabled(self._source))) is True
        except KeresError as error:
            if error.code == "ELEMENT_NOT_FOUND":
                return False
            raise

    async def is_checked(self) -> bool:
        try:
            return (await self._page.run_data(is_checked(self._source))) is True
        except KeresError as error:
            if error.code == "ELEMENT_NOT_FOUND":
                return False
            raise

    async def is_editable(self) -> bool:
        try:
            return (await self._page.run_data(is_editable(self._source))) is True
        except KeresError as error:
            if error.code == "ELEMENT_NOT_FOUND":
                return False
            raise

    # --- Stage 12B ---------------------------------------------------------------

    async def blur(self, options: Optional[dict] = None) -> None:
        await self._page.run(blur(self._source), (options or {}).get("timeoutMs"))

    async def scroll_into_view_if_needed(self, options: Optional[dict] = None) -> None:
        await self._page.run(
            scroll_into_view(self._source), (options or {}).get("timeoutMs")
        )

    async def set_input_files(
        self, files: Union[str, Sequence[str]], options: Optional[dict] = None
    ) -> None:
        """Sets the files of an ``<input type="file">``. Paths must be absolute."""
        file_list = [files] if isinstance(files, str) else list(files)
        await self._page.run(set_input_files(self._source, file_list), (options or {}).get("timeoutMs"))

    async def screenshot(self, options: Optional[dict] = None) -> bytes:
        import base64 as _base64

        data = await self._page.run_data(
            screenshot_element(self._source, options), (options or {}).get("timeoutMs")
        )
        return _base64.b64decode(data["base64"])

    async def get_property(self, name: str, options: Optional[dict] = None) -> Any:
        return await self._page.run_data(
            get_property(self._source, name), (options or {}).get("timeoutMs")
        )

    async def inner_html(self, options: Optional[dict] = None) -> Optional[str]:
        return await self._page.run_data(get_html(self._source), (options or {}).get("timeoutMs"))

    async def wait_for(self, options: Optional[dict] = None) -> None:
        """Auto-waiting is delegated to the Keres Automation API wait engine."""
        merged = dict(options or {})
        await self._page.wait_for_selector(self._spec, merged)
