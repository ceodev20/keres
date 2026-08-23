"""End-to-end sync facade against the real mock gateway."""

from conftest import run

from keres_playwright import keres
from mock_gateway import MockGateway, completed


def test_sync_connect_page_and_disconnect():
    async def answer(message, gateway):
        method = message.get("method")
        if method == "connect":
            await gateway.send(
                {
                    "type": "response",
                    "id": message["id"],
                    "ok": True,
                    "result": {
                        "attached": False,
                        "session": {"sessionId": "s1", "engine": "chromium"},
                        "pages": [{"pageId": "p1", "url": "about:blank", "title": ""}],
                    },
                }
            )
        elif method == "automation.execute":
            await gateway.send(
                {
                    "type": "response",
                    "id": message["id"],
                    "ok": True,
                    "result": completed(
                        {"url": "https://example.com/", "title": "Example", "status": "COMPLETED"}
                    ),
                }
            )

    def scenario():
        gateway = MockGateway(lambda message, gw: answer(message, gw))
        port = gateway.start_threaded()
        try:
            browser = keres.connect(
                {
                    "profile": "sales-profile",
                    "endpoint": f"ws://127.0.0.1:{port}/gateway",
                    "token": "secret",
                }
            )
            page = browser.new_page()
            assert page.id == "p1"
            # The auth frame crossed before the connect request.
            assert gateway.seen_order == ["auth", "request:connect"]
            outcome = page.goto("https://example.com/")
            assert outcome["url"] == "https://example.com/"
            assert page.url() == "https://example.com/"
            assert browser.session_id == "s1"
            browser.close()
        finally:
            gateway.close_sync()

    scenario()


def test_connect_requires_profile():
    from keres_playwright._errors import ConnectionError

    try:
        keres.connect({})
        raise AssertionError("expected ConnectionError")
    except ConnectionError as error:
        assert "profile" in str(error)
