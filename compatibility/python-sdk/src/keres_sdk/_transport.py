"""A single connection to the Keres Automation Gateway.

Uses the `websockets` library (framing delegated — the same posture as the
Rust core delegating to tokio-tungstenite). Because this client performs
first-frame authentication, the bearer token is sent as the first message;
the gateway rejects anything else until authentication succeeds. The token
never appears in URLs or logs.
"""

from __future__ import annotations

import asyncio
import json
from typing import Any, Callable, Dict, Optional, Set

import websockets

from ._errors import (
    ConnectionError,
    KeresError,
    PermissionDeniedError,
    TargetClosedError,
    TimeoutError,
    from_gateway_error,
)
from ._protocol import AUTH_CORRELATION_ID, ErrorShape, ServerFrame

EventHandler = Callable[[str, Any], None]

_CONNECT_TIMEOUT_MS = 15_000
_REQUEST_TIMEOUT_MS = 30_000
_CLOSE_GRACE_S = 2.0

# The gateway caps frames at MAX_MESSAGE_BYTES (2 MiB); event bursts (large
# console payloads, snapshot echoes) can approach that. websockets' default
# incoming cap is 1 MiB and an oversized frame makes the library close the
# connection mid-session — so raise ours comfortably above the server's.
_MAX_INCOMING_BYTES = 8 * 1024 * 1024


class GatewayConnection:
    """Async transport: first-frame auth, id-correlated requests, events."""

    def __init__(self, socket: Any) -> None:
        self._socket = socket
        self._pending: Dict[str, asyncio.Future] = {}
        self._handlers: Set[EventHandler] = set()
        self._next_request_id = 1
        self._closed_by_us = False
        self._close_started = False
        self._pump_task: Optional[asyncio.Task] = None
        self._closed_event = asyncio.Event()
        self._pump_task = asyncio.get_running_loop().create_task(self._pump())

    @classmethod
    async def connect(
        cls, url: str, token: str, timeout_ms: float = _CONNECT_TIMEOUT_MS
    ) -> "GatewayConnection":
        timeout_s = timeout_ms / 1000.0
        try:
            socket = await asyncio.wait_for(
                websockets.connect(url, max_size=_MAX_INCOMING_BYTES), timeout_s
            )
        except asyncio.TimeoutError:
            raise TimeoutError(
                ErrorShape(code="CLIENT_CONNECT_TIMEOUT", message=f"timed out connecting to {url}")
            )
        except Exception as exc:  # noqa: BLE001 - normalized below
            raise ConnectionError(f"connection failed: {exc}") from exc
        try:
            await asyncio.wait_for(socket.send(json.dumps({"type": "auth", "token": token})), 5)
            while True:
                raw = await asyncio.wait_for(socket.recv(), max(timeout_s, 5))
                frame = ServerFrame.parse(raw)
                if frame.type == "response" and frame.id == AUTH_CORRELATION_ID:
                    if frame.ok:
                        return cls(socket)
                    raise PermissionDeniedError(
                        frame.error
                        or ErrorShape(
                            code="GATEWAY_PERMISSION_DENIED",
                            message="authentication rejected",
                            category="GATEWAY",
                        )
                    )
        except PermissionDeniedError:
            await _abort(socket)
            raise
        except asyncio.TimeoutError:
            await _abort(socket)
            raise TimeoutError(
                ErrorShape(code="CLIENT_CONNECT_TIMEOUT", message=f"timed out connecting to {url}")
            )
        except Exception as exc:  # noqa: BLE001 - includes ConnectionClosed
            await _abort(socket)
            raise ConnectionError("connection closed before authentication") from exc

    def on_event(self, handler: EventHandler) -> Callable[[], None]:
        """Subscribes to automation/session events; returns an unsubscribe fn."""
        self._handlers.add(handler)

        def unsubscribe() -> None:
            self._handlers.discard(handler)

        return unsubscribe

    async def request(
        self,
        method: str,
        params: Optional[Dict[str, Any]] = None,
        timeout_ms: Optional[float] = None,
    ) -> Any:
        if self._closed_by_us:
            raise TargetClosedError(
                ErrorShape(
                    code="GATEWAY_CONNECTION_CLOSED",
                    message="the gateway connection is not open",
                )
            )
        request_id = f"req_{self._next_request_id}"
        self._next_request_id += 1
        payload = {"type": "request", "id": request_id, "method": method, "params": params or {}}
        future: asyncio.Future = asyncio.get_running_loop().create_future()
        self._pending[request_id] = future
        try:
            await self._socket.send(json.dumps(payload))
        except Exception as exc:  # noqa: BLE001
            self._pending.pop(request_id, None)
            raise TargetClosedError(
                ErrorShape(code="GATEWAY_CONNECTION_CLOSED", message=f"send failed: {exc}")
            ) from exc
        effective_timeout = (timeout_ms / 1000.0) if timeout_ms is not None else _REQUEST_TIMEOUT_MS
        try:
            return await asyncio.wait_for(future, effective_timeout)
        except asyncio.TimeoutError:
            self._pending.pop(request_id, None)
            raise TimeoutError(
                ErrorShape(
                    code="CLIENT_REQUEST_TIMEOUT",
                    message=f"'{method}' timed out after {int(timeout_ms)}ms"
                    if timeout_ms is not None
                    else f"'{method}' timed out",
                )
            )

    def cancel(self, action_id: str) -> None:
        """Best-effort cooperative cancellation of a running action."""
        if self._closed_by_us:
            return

        async def _send() -> None:
            try:
                await self._socket.send(
                    json.dumps({"type": "cancel", "actionId": action_id})
                )
            except Exception:  # noqa: BLE001 - connection already gone
                pass

        asyncio.ensure_future(_send())

    async def close(self) -> None:
        """Closes the connection. Sessions and profiles stay alive server-side."""
        if self._close_started:
            return
        self._close_started = True
        self._closed_by_us = True
        error = TargetClosedError(
            ErrorShape(code="GATEWAY_CONNECTION_CLOSED", message="the gateway connection closed")
        )
        for future in list(self._pending.values()):
            if not future.done():
                future.set_exception(error)
        self._pending.clear()
        try:
            await asyncio.wait_for(self._socket.close(1000, "client disconnect"), _CLOSE_GRACE_S)
        except Exception:  # noqa: BLE001 - already closing
            pass
        self._closed_event.set()

    # --- internals ------------------------------------------------------------

    async def _pump(self) -> None:
        try:
            while True:
                raw = await self._socket.recv()
                self._dispatch(raw)
        except Exception:  # noqa: BLE001 - ConnectionClosed or cancelled
            pass
        finally:
            self._fail_all_pending()
            self._closed_event.set()

    def _dispatch(self, raw: Any) -> None:
        try:
            frame = ServerFrame.parse(raw)
        except (ValueError, KeyError):
            return
        if frame.type == "event":
            for handler in list(self._handlers):
                handler(frame.channel or "automation", frame.payload)
            return
        if frame.type == "response" and isinstance(frame.id, str):
            future = self._pending.pop(frame.id, None)
            if future is None or future.done():
                return
            if frame.ok:
                future.set_result(frame.result)
            else:
                future.set_exception(
                    from_gateway_error(
                        frame.error
                        or ErrorShape(
                            code="GATEWAY_UNKNOWN_ERROR",
                            message="the gateway returned an unstructured error",
                        )
                    )
                )

    def _fail_all_pending(self) -> None:
        error = TargetClosedError(
            ErrorShape(code="GATEWAY_CONNECTION_CLOSED", message="the gateway connection closed")
        )
        for future in list(self._pending.values()):
            if not future.done():
                future.set_exception(error)
        self._pending.clear()


async def _abort(socket: Any) -> None:
    try:
        await socket.close()
    except Exception:  # noqa: BLE001 - already gone
        pass
