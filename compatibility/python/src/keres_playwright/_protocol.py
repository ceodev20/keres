"""Wire-protocol types for the Keres Automation Gateway (`KERES_GATEWAY_V1`).

Frames are plain JSON. Client → server: `auth`, `request`, `cancel`.
Server → client: `response`, `event`. This module is the single place that
names the frame fields; everything else composes them.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Literal, Optional

PROTOCOL_VERSION = "KERES_GATEWAY_V1"
AUTH_CORRELATION_ID = "@auth"

EventChannel = Literal["automation", "session"]


@dataclass(frozen=True)
class ErrorShape:
    """Structured error carried in responses and action results."""

    code: str
    message: str
    category: Optional[str] = None
    recoverable: bool = True

    @classmethod
    def from_mapping(cls, data: Any) -> "ErrorShape":
        if not isinstance(data, dict):
            return cls(code="GATEWAY_UNKNOWN_ERROR", message="unstructured gateway error")
        return cls(
            code=str(data.get("code", "GATEWAY_UNKNOWN_ERROR")),
            message=str(data.get("message", "")),
            category=data.get("category"),
            recoverable=bool(data.get("recoverable", True)),
        )


@dataclass
class ActionResult:
    """The structured result every automation action returns."""

    action_id: str
    status: Literal["COMPLETED", "FAILED", "CANCELLED", "TIMEOUT"]
    duration_ms: float
    data: Any = None
    error: Optional[ErrorShape] = None

    @classmethod
    def from_mapping(cls, data: Any) -> "ActionResult":
        if not isinstance(data, dict):
            raise ValueError("malformed ActionResult payload")
        error = data.get("error")
        return cls(
            action_id=str(data.get("actionId", "")),
            status=data.get("status", "FAILED"),
            duration_ms=float(data.get("durationMs", 0)),
            data=data.get("data"),
            error=ErrorShape.from_mapping(error) if error is not None else None,
        )


@dataclass
class ServerFrame:
    type: Literal["response", "event"]
    id: Optional[str] = None
    ok: Optional[bool] = None
    result: Any = None
    error: Optional[ErrorShape] = None
    channel: Optional[str] = None
    payload: Any = None

    @classmethod
    def parse(cls, raw: str | bytes) -> "ServerFrame":
        import json

        body = json.loads(raw)
        error = body.get("error")
        return cls(
            type=body["type"],
            id=body.get("id"),
            ok=body.get("ok"),
            result=body.get("result"),
            error=ErrorShape.from_mapping(error) if error is not None else None,
            channel=body.get("channel"),
            payload=body.get("payload"),
        )


def encode_client_frame(frame: dict) -> str:
    import json

    return json.dumps(frame)
