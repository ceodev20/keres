import json
from unittest.mock import patch

from keres_sdk import KeresCloudClient


class _Response:
    def __init__(self, payload):
        self._payload = json.dumps(payload).encode()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        return False

    def read(self):
        return self._payload


def test_status_uses_bearer_and_cloud_path():
    client = KeresCloudClient(token="secret", base_url="https://example.test")
    with patch("urllib.request.urlopen", return_value=_Response({"enabled": True})) as call:
        assert client.status() == {"enabled": True}
    request = call.call_args.args[0]
    assert request.full_url == "https://example.test/v1/cloud/status"
    assert request.get_header("Authorization") == "Bearer secret"


def test_schedule_state_rejects_unknown_action():
    client = KeresCloudClient(token="secret", base_url="https://example.test")
    try:
        client.set_schedule_state("schedule_1", "explode")
    except ValueError as error:
        assert "pause or resume" in str(error)
    else:
        raise AssertionError("expected ValueError")
