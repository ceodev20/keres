"""Client behavior over a scripted transport (no real socket)."""

import base64

from conftest import run

from keres_playwright._errors import TimeoutError, UnsupportedCapabilityError
from keres_playwright.browser import Browser
from keres_playwright.locator import Locator
from mock_gateway import completed


class FakeTransport:
    """Records every request and answers with scripted results."""

    def __init__(self):
        self.requests = []
        self.scripted = {}
        self.handler = None

    async def request(self, method, params=None, timeout_ms=None):
        self.requests.append({"method": method, "params": params or {}})
        return dict(self.scripted.get(method) or {})

    def on_event(self, handler):
        self.handler = handler
        return lambda: None

    async def close(self):
        pass

    def emit(self, channel, payload):
        if self.handler is not None:
            self.handler(channel, payload)


def make_browser():
    transport = FakeTransport()
    result = {
        "attached": False,
        "session": {"sessionId": "s1", "engine": "chromium"},
        "pages": [{"pageId": "p1", "url": "about:blank", "title": ""}],
    }
    return transport, Browser(transport, result)


def last_operation(transport):
    return transport.requests[-1]["params"]["request"]["operation"]


def test_tracks_pages_delivered_at_connect_and_reuses_the_first_one():
    async def scenario():
        transport, browser = make_browser()
        page = await browser.new_page()
        assert page.id == "p1"
        # newPage again returns the same tracked page (session auto-created one).
        again = await browser.new_page()
        assert again.id == "p1"
        assert not any(r["method"] == "page.create" for r in transport.requests)
        await browser.close()

    run(scenario())


def test_capabilities_surface_through_the_connection():
    async def scenario():
        transport, browser = make_browser()
        transport.scripted["automation.capabilities"] = {
            "capabilities": [
                {"name": "navigation", "support": "Supported"},
                {"name": "network.observe", "support": "Unsupported", "note": "chromium only"},
            ]
        }
        capabilities = await browser.capabilities()
        assert len(capabilities) == 2
        assert any(r["method"] == "automation.capabilities" for r in transport.requests)

    run(scenario())


def test_goto_sends_the_navigate_operation_with_session_and_page_ids():
    async def scenario():
        transport, browser = make_browser()
        transport.scripted["automation.execute"] = completed(
            {"url": "https://example.com/", "title": "Example", "status": "COMPLETED"}
        )
        page = await browser.new_page()
        outcome = await page.goto("https://example.com/")
        assert outcome["url"] == "https://example.com/"
        request = transport.requests[-1]
        assert request["method"] == "automation.execute"
        assert request["params"]["request"] == {
            "sessionId": "s1",
            "operation": {
                "type": "navigate",
                "pageId": "p1",
                "url": "https://example.com/",
            },
        }
        assert page.url() == "https://example.com/"

    run(scenario())


def test_locator_actions_resolve_through_typed_targets():
    async def scenario():
        transport, browser = make_browser()
        transport.scripted["automation.execute"] = completed({"value": "Signed in"})
        page = await browser.new_page()
        await page.get_by_role("button", name="Sign in").click({"clickCount": 1})
        assert last_operation(transport) == {
            "type": "click",
            "pageId": "p1",
            "target": {
                "type": "locator",
                "locator": {"type": "role", "role": "button", "name": "Sign in"},
            },
            "clickCount": 1,
        }
        await page.locator("#email").fill("a@b.dev")
        assert last_operation(transport) == {
            "type": "fill",
            "pageId": "p1",
            "target": {
                "type": "locator",
                "locator": {"type": "css", "selector": "#email"},
            },
            "value": "a@b.dev",
        }

    run(scenario())


def test_snapshot_refs_work_as_targets_via_locator_from_ref():
    async def scenario():
        transport, browser = make_browser()
        transport.scripted["automation.execute"] = completed()
        page = await browser.new_page()
        ref_locator = Locator.from_ref(page, "el_42")
        await ref_locator.click()
        assert last_operation(transport) == {
            "type": "click",
            "pageId": "p1",
            "target": {"type": "ref", "refId": "el_42"},
        }

    run(scenario())


def test_screenshots_decode_base64_payloads_into_bytes():
    async def scenario():
        transport, browser = make_browser()
        png_base64 = base64.b64encode(b"png-bytes").decode("ascii")
        transport.scripted["automation.execute"] = completed(
            {"format": "PNG", "mime": "image/png", "base64": png_base64, "width": 4, "height": 4}
        )
        page = await browser.new_page()
        shot = await page.screenshot()
        assert shot == b"png-bytes"
        assert last_operation(transport) == {
            "type": "screenshot",
            "pageId": "p1",
            "options": {"mode": "VIEWPORT", "format": "PNG", "fullPage": False},
        }

    run(scenario())


def test_failed_actions_throw_the_mapped_error_type():
    async def scenario():
        transport, browser = make_browser()
        transport.scripted["automation.execute"] = {
            "actionId": "action_9",
            "status": "FAILED",
            "durationMs": 3,
            "error": {
                "code": "CAPABILITY_UNSUPPORTED",
                "message": "network observation is chromium-only",
                "category": "AUTOMATION",
            },
        }
        page = await browser.new_page()
        try:
            await page.evaluate("1")
            raise AssertionError("expected UnsupportedCapabilityError")
        except UnsupportedCapabilityError as error:
            assert error.code == "CAPABILITY_UNSUPPORTED"

    run(scenario())


def test_timed_out_actions_surface_as_timeout_error():
    async def scenario():
        transport, browser = make_browser()
        transport.scripted["automation.execute"] = {
            "actionId": "action_10",
            "status": "TIMEOUT",
            "durationMs": 30000,
        }
        page = await browser.new_page()
        try:
            await page.reload()
            raise AssertionError("expected TimeoutError")
        except TimeoutError:
            pass

    run(scenario())


def test_automation_events_for_this_page_reach_page_on_handlers():
    async def scenario():
        transport, browser = make_browser()
        page = await browser.new_page()
        seen = []
        page.on("console", lambda payload: seen.append(payload["text"]))
        transport.emit(
            "automation",
            {"type": "CONSOLE_MESSAGE", "pageId": "p1", "level": "warn", "text": "careful"},
        )
        transport.emit(
            "automation",
            {"type": "CONSOLE_MESSAGE", "pageId": "other-page", "level": "error", "text": "not mine"},
        )
        assert seen == ["careful"]

    run(scenario())


def test_navigation_events_keep_page_url_fresh():
    async def scenario():
        transport, browser = make_browser()
        page = await browser.new_page()
        transport.emit(
            "automation",
            {
                "type": "NAVIGATION_COMPLETED",
                "pageId": "p1",
                "url": "https://example.com/pricing",
            },
        )
        assert page.url() == "https://example.com/pricing"

    run(scenario())
