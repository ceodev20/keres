"""Endpoint and token resolution: explicit > environment > discovery file."""

import json

import pytest

from keres_playwright._errors import ConnectionError
from keres_playwright._resolution import (
    endpoint_file_path,
    normalize_endpoint,
    resolve_endpoint,
    resolve_token,
)


def test_explicit_endpoint_wins_and_normalizes_http(monkeypatch):
    monkeypatch.setenv("KERES_GATEWAY_ENDPOINT", "ws://ignored:1/gateway")
    assert normalize_endpoint("http://127.0.0.1:9379") == "ws://127.0.0.1:9379/gateway"
    assert normalize_endpoint("https://keres.local") == "ws://keres.local/gateway"
    assert (
        resolve_endpoint("ws://127.0.0.1:9379/gateway") == "ws://127.0.0.1:9379/gateway"
    )


def test_environment_variable_used_without_explicit(monkeypatch):
    monkeypatch.setenv("KERES_GATEWAY_ENDPOINT", "http://127.0.0.1:9379")
    monkeypatch.delenv("KERES_GATEWAY_TOKEN", raising=False)
    assert resolve_endpoint() == "ws://127.0.0.1:9379/gateway"


def test_discovery_file_published_by_the_app(tmp_path, monkeypatch):
    (tmp_path / "com.keres.browser" / "gateway").mkdir(parents=True)
    (tmp_path / "com.keres.browser" / "gateway" / "endpoint.json").write_text(
        json.dumps({"port": 9379})
    )
    monkeypatch.delenv("KERES_GATEWAY_ENDPOINT", raising=False)
    path = endpoint_file_path(platform="win32", appdata=str(tmp_path))
    assert path.name == "endpoint.json"
    assert resolve_endpoint(platform="win32", appdata=str(tmp_path)) == "ws://127.0.0.1:9379/gateway"


def test_platform_paths(tmp_path):
    from pathlib import Path

    home = str(tmp_path / "home")
    win = endpoint_file_path(platform="win32", appdata="C:/ad", home=home)
    mac = endpoint_file_path(platform="darwin", home=home)
    linux = endpoint_file_path(platform="linux", home=home, xdg_config_home="/cfg")
    assert win == Path("C:/ad/com.keres.browser/gateway/endpoint.json")
    assert mac == Path(home) / "Library" / "Application Support" / "com.keres.browser" / "gateway" / "endpoint.json"
    assert linux == Path("/cfg/com.keres.browser/gateway/endpoint.json")


def test_missing_everywhere_raises_connection_error(monkeypatch, tmp_path):
    monkeypatch.delenv("KERES_GATEWAY_ENDPOINT", raising=False)
    with pytest.raises(ConnectionError):
        resolve_endpoint(
            platform="linux",
            appdata=str(tmp_path),
            home=str(tmp_path / "none"),
            xdg_config_home=str(tmp_path / "none-cfg"),
        )


def test_token_resolution_order(monkeypatch):
    monkeypatch.setenv("KERES_GATEWAY_TOKEN", "env-token")
    assert resolve_token("explicit") == "explicit"
    assert resolve_token() == "env-token"
    monkeypatch.delenv("KERES_GATEWAY_TOKEN", raising=False)
    with pytest.raises(ConnectionError):
        resolve_token()
