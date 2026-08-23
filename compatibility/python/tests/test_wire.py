"""Wire protocol against a real loopback WebSocket server."""

import asyncio

from conftest import run

from keres_playwright._errors import PermissionDeniedError, TimeoutError
from keres_playwright._transport import GatewayConnection
from mock_gateway import MockGateway


async def _connect(gateway: MockGateway, token: str = "secret") -> GatewayConnection:
    port = await gateway.start()
    return await GatewayConnection.connect(f"ws://127.0.0.1:{port}/gateway", token)


def test_authenticates_via_first_frame_and_correlates_requests():
    async def scenario():
        async def answer_info(message, gateway):
            await gateway.send(
                {
                    "type": "response",
                    "id": message["id"],
                    "ok": True,
                    "result": {"serverName": "keres-gateway", "preset": "browse_and_interact"},
                }
            )

        gateway = MockGateway(lambda message, gw: answer_info(message, gw))
        connection = await _connect(gateway)
        result = await connection.request("connection.info", {})
        assert result["serverName"] == "keres-gateway"
        # The auth frame crossed before the first request.
        assert gateway.seen_order == ["auth", "request:connection.info"]
        await connection.close()
        await gateway.close()

    run(scenario())


def test_pushes_event_frames_to_subscribers():
    async def scenario():
        gateway = MockGateway()
        connection = await _connect(gateway)

        events = []
        unsubscribe = connection.on_event(
            lambda channel, payload: events.append((channel, payload))
        )
        await gateway.send(
            {
                "type": "event",
                "channel": "automation",
                "payload": {"type": "NAVIGATION_COMPLETED", "pageId": "p1"},
            }
        )
        await asyncio.sleep(0.1)
        unsubscribe()
        await gateway.send(
            {"type": "event", "channel": "automation", "payload": {"type": "AFTER_UNSUBSCRIBE"}}
        )
        await asyncio.sleep(0.1)

        assert events == [("automation", {"type": "NAVIGATION_COMPLETED", "pageId": "p1"})]
        await connection.close()
        await gateway.close()

    run(scenario())


def test_rejects_wrong_tokens_with_permission_denied():
    async def scenario():
        gateway = MockGateway()
        gateway.reject_auth = True
        try:
            port = await gateway.start()
            try:
                await GatewayConnection.connect(f"ws://127.0.0.1:{port}/gateway", "wrong")
                raise AssertionError("expected PermissionDeniedError")
            except PermissionDeniedError as error:
                assert error.code == "GATEWAY_PERMISSION_DENIED"
        finally:
            await gateway.close()

    run(scenario())


def test_times_out_when_the_server_never_answers():
    async def scenario():
        gateway = MockGateway()
        connection = await _connect(gateway)
        try:
            await connection.request("never.answered", {}, 150)
            raise AssertionError("expected TimeoutError")
        except TimeoutError as error:
            assert error.code == "CLIENT_REQUEST_TIMEOUT"
        await connection.close()
        await gateway.close()

    run(scenario())
