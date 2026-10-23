"""Live gate: http://uitestingplayground.com driven by keres_playwright.

Opt-in only — never runs in the standard suite:

    KERES_TEST_PLAYWRIGHT_UITEST=1 \
    KERES_TEST_PROFILE_ID=<profile> \
    KERES_GATEWAY_ENDPOINT=ws://127.0.0.1:9379/gateway \
    KERES_GATEWAY_TOKEN=<token> \
      python -m pytest tests/test_live_uitest.py -s

Same flow as test/live-uitest.test.ts in the TS package — one script,
two languages, proving the compatibility client works from both worlds.
"""

import os
import time

import pytest

from keres_playwright import keres

ENABLED = os.environ.get("KERES_TEST_PLAYWRIGHT_UITEST") == "1"
PROFILE_ID = os.environ.get("KERES_TEST_PROFILE_ID", "")
BASE = "https://uitestingplayground.com"

pytestmark = [
    pytest.mark.skipif(
        not ENABLED, reason="set KERES_TEST_PLAYWRIGHT_UITEST=1 to run against a live gateway"
    ),
    pytest.mark.timeout(300),
]


def _settle(page, url, timeout_ms=30_000):
    """Navigates and waits for the page to fully load."""
    page.goto(url, {"waitUntil": "domContentLoaded", "timeoutMs": timeout_ms})
    page.wait_for_load_state("load")


def _wait_until(fn, timeout_ms, poll_ms=200):
    deadline = time.time() + timeout_ms / 1000
    last_error = None
    while time.time() < deadline:
        try:
            value = fn()
            if value:
                return value
        except Exception as error:  # noqa: BLE001 - retry probe
            last_error = error
        time.sleep(poll_ms / 1000)
    suffix = f"; last: {last_error}" if last_error else ""
    raise AssertionError(f"condition not met within {timeout_ms}ms{suffix}")


def test_live_uitestingplayground_flow():
    if not PROFILE_ID:
        pytest.fail("KERES_TEST_PROFILE_ID must name a real profile")

    browser = keres.connect({"profile": PROFILE_ID})
    try:
        print(f"UITEST_PY session={browser.session_id} engine={browser.engine}")
        page = browser.new_page()

        # --- home ---------------------------------------------------------------
        _settle(page, f"{BASE}/")
        assert page.title() == "UITestingPlayground"
        assert BASE in page.url()

        # --- 1. Dynamic ID: locator by text, the click actually landed ----------
        _settle(page, f"{BASE}/dynamic-id")
        page.evaluate(
            "document.addEventListener('click', () => { window.__keresClicked = true; })",
            10_000,
        )
        page.get_by_text("Button with Dynamic ID").click()
        assert page.evaluate("window.__keresClicked === true", 10_000) is True

        # --- 2. Text Input: fill + the button took the typed label --------------
        _settle(page, f"{BASE}/textinput")
        typed = "Hello Keres (Python)"
        page.get_by_label("Enter new button name").fill(typed)
        page.get_by_role("button", {"name": "Updating My Button"}).click()
        page.wait_for_url(lambda url: "textinput" in url, {"timeoutMs": 15_000})
        assert page.get_by_text(typed).text_content() is not None

        # --- 3. Visibility: hide, then the "gone" button must vanish ------------
        _settle(page, f"{BASE}/visibility")
        gone = page.get_by_text("gone")
        assert gone.is_visible() is True
        page.get_by_role("button", {"name": "Hide"}).click()
        assert _wait_until(lambda: gone.is_visible() is False, 10_000)

        # --- 4. Select: pick the second option, assert the value ----------------
        _settle(page, f"{BASE}/select")
        page.wait_for_selector(
            {"type": "css", "selector": "#select"}, {"timeoutMs": 15_000}
        )
        chosen = page.evaluate(
            "document.querySelectorAll('#select option')[1]?.value", 10_000
        )
        assert chosen, "expected a non-empty option value on the select page"
        page.locator("#select").select_option({"value": chosen})
        assert page.locator("#select").get_property("value") == chosen

        # --- 5. Progress bar: stop near 75 with Playwright's auto-wait ----------
        _settle(page, f"{BASE}/progressbar")
        page.locator("#startButton").click()
        # This click must WAIT: stopButton stays disabled until the bar hits 75.
        page.locator("#stopButton").click()
        percent = int(
            page.evaluate("document.querySelector('#progressBar').ariaValueNow", 10_000)
        )
        assert 68 <= percent <= 82

        # --- 6. Dynamic Table: find the row via its WHAT badge text -------------
        _settle(page, f"{BASE}/dynamic-table")
        badge_text = page.get_by_text("Chrome DevTools").text_content()
        assert badge_text is not None
        rows = page.evaluate(
            "Array.from(document.querySelectorAll('.example-table tr'))"
            ".map(tr => tr.textContent)",
            10_000,
        )
        target = [row for row in rows if "Chrome DevTools" in row]
        assert len(target) == 1
        # The row's number is the current DevTools version — it changes over
        # time. What must hold: a badge row exists and has a NUMBER.
        import re

        assert re.search(r"\d+", target[0])

        # --- artifact: a screenshot through the whole stack ---------------------
        shot = page.screenshot({"format": "png"})
        assert len(shot) > 100

        print(f"UITEST_PY_OK shot={len(shot)}B url={page.url()}")
    finally:
        browser.close()  # disconnects; the Keres session/profile stay alive
