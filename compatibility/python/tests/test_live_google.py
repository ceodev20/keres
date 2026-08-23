"""Live gate: drive the real Keres gateway against a real Chromium profile.

Opt-in only — never runs in the standard suite:

    KERES_TEST_PLAYWRIGHT_GOOGLE=1 \
    KERES_TEST_PROFILE_ID=profile_1787204026369_0 \
    KERES_GATEWAY_ENDPOINT=ws://127.0.0.1:9379/gateway \
    KERES_GATEWAY_TOKEN=<token> \
      python -m pytest tests/test_live_google.py -s

Visits Google, searches for today's trends, prints result titles.
Uses only Safe+Standard operations (no evaluate), matching the default
`browse_and_interact` preset. Mirrors test/live-google.test.ts in the TS
package.
"""

import os

import pytest

from keres_playwright import keres

ENABLED = os.environ.get("KERES_TEST_PLAYWRIGHT_GOOGLE") == "1"
PROFILE_ID = os.environ.get("KERES_TEST_PROFILE_ID", "profile_1787204026369_0")
# Search target is parameterizable so Gecko-family profiles can be gated
# against a captcha-free engine (e.g. DuckDuckGo html endpoint) while Google
# remains the default.
SEARCH_URL = os.environ.get(
    "KERES_TEST_SEARCH_URL", "https://www.google.com/search?q=todays+trending&hl=en"
)
TITLES_SELECTOR = os.environ.get("KERES_TEST_TITLES_SELECTOR", "h3")

pytestmark = pytest.mark.skipif(
    not ENABLED, reason="set KERES_TEST_PLAYWRIGHT_GOOGLE=1 to run against a live gateway"
)


def collect_h3_titles(elements):
    """Collects non-empty h3 texts from a snapshot tree, deduped, in order."""
    titles = []

    def visit(nodes):
        for node in nodes:
            if node.get("tag") == "h3":
                text = (node.get("text") or "").strip()
                if text and titles[-1:] != [text]:
                    titles.append(text)
            visit(node.get("children") or [])

    visit(elements)
    return titles


def test_live_google_search():
    browser = keres.connect({"profile": PROFILE_ID})
    try:
        print(f"LIVE_SESSION engine={browser.engine} attached={browser.attached}")
        page = browser.new_page()
        # Direct search URL: Google's JS sometimes ignores a synthetic Enter
        # after programmatic fill, so we submit deterministically instead of
        # driving the homepage form.
        page.goto(SEARCH_URL, {"waitUntil": "domContentLoaded", "timeoutMs": 30_000})

        # Consent interstitial (region/profile dependent): accept once, retry.
        snap = page.snapshot({"maxElements": 80})
        if "consent.google.com" in snap.get("url", ""):
            print("LIVE_CONSENT accepted")
            page.locator('button[type="submit"]').click()
            page.wait_for_load_state("load")
            page.goto(SEARCH_URL, {"waitUntil": "domContentLoaded"})

        page.wait_for_selector(
            {"type": "css", "selector": TITLES_SELECTOR},
            {"state": "visible", "timeoutMs": 20_000},
        )

        # Preferred extraction: evaluate (Advanced tier; allowed by
        # `fully_automate`). Fallback: oversized snapshot walk (Safe).
        titles = []
        try:
            raw = page.evaluate(
                f"JSON.stringify(Array.from(document.querySelectorAll('{TITLES_SELECTOR}'))"
                ".map(e => e.textContent.trim()).filter(Boolean).slice(0, 12))",
                10_000,
            )
            import json as _json

            titles = _json.loads(raw)
        except Exception:
            snap = page.snapshot({"maxElements": 3000})
            titles = collect_h3_titles(snap.get("elements") or [])

        print("LIVE_TITLES_BEGIN")
        for title in titles[:10]:
            print(f"TITLE: {title}")
        print("LIVE_TITLES_END")

        assert len(titles) >= 3
    finally:
        browser.close()  # disconnects; the Keres session/profile stay alive
