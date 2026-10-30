"""Typed errors for the keres-playwright client.

Error names follow Playwright conventions (TimeoutError, ...) so existing
`try/except` code keeps working, while every error carries the original
structured Keres code under ``code`` for precise handling.
"""

from __future__ import annotations

from typing import Optional

from ._protocol import ErrorShape

_CAPABILITY_CODES = frozenset(
    {
        "CAPABILITY_UNSUPPORTED",
        "ENGINE_FEATURE_UNSUPPORTED",
        "ENGINE_PROTOCOL_UNSUPPORTED",
        "ENGINE_VARIANT_UNAVAILABLE",
    }
)

_PROFILE_CODES = frozenset(
    {
        "PROFILE_NOT_FOUND",
        "PROFILE_ACTIVE",
        "PROFILE_LOCKED",
        "PROFILE_DATA_MISSING",
        "PROFILE_DATA_CORRUPTED",
        "INVALID_PROFILE",
    }
)

_TARGET_CLOSED_CODES = frozenset(
    {
        "SESSION_CLOSED",
        "SESSION_NOT_READY",
        "SESSION_INTERRUPTED",
        "PAGE_CLOSED",
        "PAGE_NOT_FOUND",
    }
)


class KeresError(Exception):
    """Base class for every error raised by this client."""

    def __init__(self, shape: ErrorShape) -> None:
        super().__init__(shape.message)
        self.name = "KeresError"
        self.code = shape.code
        self.category = shape.category
        self.recoverable = shape.recoverable


class ConnectionError(KeresError):
    def __init__(self, message: str) -> None:
        super().__init__(
            ErrorShape(code="GATEWAY_CONNECTION_FAILED", message=message, category="GATEWAY")
        )
        self.name = "ConnectionError"


class TimeoutError(KeresError):
    def __init__(self, shape: ErrorShape) -> None:
        super().__init__(shape)
        self.name = "TimeoutError"


class UnsupportedCapabilityError(KeresError):
    def __init__(self, shape: ErrorShape) -> None:
        super().__init__(shape)
        self.name = "UnsupportedCapabilityError"


class PermissionDeniedError(KeresError):
    def __init__(self, shape: ErrorShape) -> None:
        super().__init__(shape)
        self.name = "PermissionDeniedError"


class TargetClosedError(KeresError):
    def __init__(self, shape: ErrorShape) -> None:
        super().__init__(shape)
        self.name = "TargetClosedError"


class ProfileError(KeresError):
    def __init__(self, shape: ErrorShape) -> None:
        super().__init__(shape)
        self.name = "ProfileError"


class ServerBusyError(KeresError):
    def __init__(self, shape: ErrorShape) -> None:
        super().__init__(shape)
        self.name = "ServerBusyError"


def from_gateway_error(error: ErrorShape) -> KeresError:
    """Maps a structured gateway error onto the typed surface above."""
    code = error.code
    if code.endswith("_TIMEOUT"):
        return TimeoutError(error)
    if code in _CAPABILITY_CODES:
        return UnsupportedCapabilityError(error)
    if code in ("GATEWAY_PERMISSION_DENIED", "SESSION_PERMISSION_DENIED"):
        return PermissionDeniedError(error)
    if code == "GATEWAY_SERVER_BUSY":
        return ServerBusyError(error)
    if code in _PROFILE_CODES:
        return ProfileError(error)
    if code in _TARGET_CLOSED_CODES:
        return TargetClosedError(error)
    return KeresError(error)
