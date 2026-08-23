"""Endpoint and token resolution.

Order mirrors ``@keres/playwright`` exactly:
1. explicit option
2. environment (`KERES_GATEWAY_ENDPOINT` / `KERES_GATEWAY_TOKEN`)
3. `<app data>/gateway/endpoint.json` published by the running Keres app.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
from typing import Optional

from ._errors import ConnectionError

_IDENTIFIER = "com.keres.browser"


def resolve_endpoint(
    explicit: Optional[str] = None,
    *,
    platform: Optional[str] = None,
    appdata: Optional[str] = None,
    home: Optional[str] = None,
    xdg_config_home: Optional[str] = None,
) -> str:
    if explicit:
        return normalize_endpoint(explicit)
    env = os.environ.get("KERES_GATEWAY_ENDPOINT")
    if env:
        return normalize_endpoint(env)
    path = endpoint_file_path(
        platform=platform, appdata=appdata, home=home, xdg_config_home=xdg_config_home
    )
    try:
        parsed = json.loads(path.read_text(encoding="utf-8"))
        port = parsed.get("port")
        if isinstance(port, int):
            return f"ws://127.0.0.1:{port}/gateway"
    except (OSError, ValueError):
        pass
    raise ConnectionError(
        "no gateway endpoint found; pass {'endpoint': ...} or set KERES_GATEWAY_ENDPOINT"
    )


def normalize_endpoint(value: str) -> str:
    """Accepts bare http(s) discovery-style URLs for convenience."""
    if value.startswith("http://") or value.startswith("https://"):
        from urllib.parse import urlparse

        parsed = urlparse(value)
        host = parsed.netloc
        return f"ws://{host}/gateway"
    return value


def endpoint_file_path(
    *,
    platform: Optional[str] = None,
    appdata: Optional[str] = None,
    home: Optional[str] = None,
    xdg_config_home: Optional[str] = None,
) -> Path:
    platform = platform or _system_platform()
    home = home or str(Path.home())
    if platform == "win32":
        base = appdata or os.environ.get("APPDATA") or str(Path(home, "AppData", "Roaming"))
        return Path(base, _IDENTIFIER, "gateway", "endpoint.json")
    if platform == "darwin":
        return Path(home, "Library", "Application Support", _IDENTIFIER, "gateway", "endpoint.json")
    config_home = xdg_config_home or os.environ.get("XDG_CONFIG_HOME") or str(Path(home, ".config"))
    return Path(config_home, _IDENTIFIER, "gateway", "endpoint.json")


def resolve_token(explicit: Optional[str] = None) -> str:
    token = explicit if explicit is not None else os.environ.get("KERES_GATEWAY_TOKEN")
    if not token:
        raise ConnectionError(
            "no gateway token found; pass {'token': ...} or set KERES_GATEWAY_TOKEN "
            "(reveal it in Keres Settings)"
        )
    return token


def _system_platform() -> str:
    import sys

    return sys.platform
