"""keres-sdk — Playwright-compatible automation client for Keres Browser.

Connects to the local Keres Automation Gateway; Keres owns profiles, sessions,
and the browser runtime. See ``sync_api`` / ``async_api`` for entry points.
"""

from ._errors import (
    ConnectionError,
    KeresError,
    PermissionDeniedError,
    ProfileError,
    ServerBusyError,
    TargetClosedError,
    TimeoutError,
    UnsupportedCapabilityError,
    from_gateway_error,
)
from .cloud import CloudApiError, KeresCloudClient
from .sync_api import keres

__version__ = "0.1.0"

__all__ = [
    "keres",
    "KeresError",
    "ConnectionError",
    "TimeoutError",
    "UnsupportedCapabilityError",
    "PermissionDeniedError",
    "TargetClosedError",
    "ProfileError",
    "ServerBusyError",
    "from_gateway_error",
    "__version__",
]
from ._expect import expect, KeresExpectationError

__all__ = [name for name in dir() if not name.startswith("_")]

