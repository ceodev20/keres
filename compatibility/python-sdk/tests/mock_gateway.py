"""A minimal in-process Automation Gateway used by wire-level tests.

Speaks exactly the gateway protocol: first-frame auth, correlated responses,
event frames. Built on `websockets.serve` — framing is delegated to the same
battle-tested library the production client uses.
"""

from __future__ import annotations

import asyncio
import json
from typing import Any, Callable, Dict, List, Optional, Set

import websockets

RequestHandler = Callable[[Dict[str, Any], "MockGateway"], Any]


class MockGateway:
    """Validates the auth frame's token; defaults to accepting ``secret``."""

    def __init__(self, on_request: Optional[RequestHandler] = None) -> None:
        self.expected_token = "secret"
        self.reject_auth = False
        # Ordered log of what crossed the wire: "auth" / "request:<method>".
        self.seen_order: List[str] = []
        self._on_request = on_request or (lambda message, gateway: None)
        self._clients: Set[Any] = set()
        self._server: Any = None

    async def start(self) -> int:
        self._server = await websockets.serve(self._handler, "127.0.0.1", 0)
        assert self._server.sockets is not None
        return self._server.sockets[0].getsockname()[1]

    async def send(self, frame: Dict[str, Any]) -> None:
        raw = json.dumps(frame)
        for socket in list(self._clients):
            await socket.send(raw)

    async def close(self) -> None:
        for socket in list(self._clients):
            try:
                await socket.close()
            except Exception:  # noqa: BLE001 - already gone
                pass
        if self._server is not None:
            self._server.close()
            await self._server.wait_closed()

    # --- threaded mode ----------------------------------------------------------
    # Keeps the server's event loop alive on a daemon thread, for tests whose
    # client runs on a different loop (e.g. the sync facade).

    def start_threaded(self) -> int:
        import threading

        self._thread_loop = asyncio.new_event_loop()
        self._thread = threading.Thread(target=self._thread_loop.run_forever, daemon=True)
        self._thread.start()
        return asyncio.run_coroutine_threadsafe(self.start(), self._thread_loop).result()

    def send_sync(self, frame) -> None:
        asyncio.run_coroutine_threadsafe(self.send(frame), self._thread_loop).result(timeout=5)

    def close_sync(self) -> None:
        try:
            asyncio.run_coroutine_threadsafe(self.close(), self._thread_loop).result(timeout=5)
        finally:
            self._thread_loop.call_soon_threadsafe(self._thread_loop.stop)
            self._thread.join(timeout=5)
            self._thread_loop.close()

    async def _handler(self, socket: Any) -> None:
        self._clients.add(socket)
        try:
            async for raw in socket:
                message = json.loads(raw)
                kind = message.get("type")
                if kind == "auth":
                    self.seen_order.append("auth")
                    ok = not self.reject_auth and message.get("token") == self.expected_token
                    frame: Dict[str, Any] = {"type": "response", "id": "@auth", "ok": ok}
                    if ok:
                        frame["result"] = {"authenticated": True}
                    else:
                        frame["error"] = {
                            "code": "GATEWAY_PERMISSION_DENIED",
                            "message": "invalid token",
                            "category": "GATEWAY",
                        }
                    await socket.send(json.dumps(frame))
                elif kind == "cancel":
                    pass
                elif kind == "request":
                    self.seen_order.append(f"request:{message.get('method')}")
                    outcome = self._on_request(message, self)
                    if asyncio.iscoroutine(outcome):
                        await outcome
        finally:
            self._clients.discard(socket)


def completed(data: Any = None) -> Dict[str, Any]:
    result: Dict[str, Any] = {
        "actionId": "action_1",
        "status": "COMPLETED",
        "durationMs": 5,
    }
    if data is not None:
        result["data"] = data
    return result
