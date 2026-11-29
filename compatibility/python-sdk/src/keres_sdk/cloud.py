"""Keres Cloud control-plane client for Python.

Deliberately separate from the local browser gateway: this client talks to the
account HTTPS API and uses the same machines, schedules, jobs, and Cloud Files
as Desktop, CLI, and the JavaScript SDK.
"""

from __future__ import annotations

import json
import os
import urllib.error
import urllib.parse
import urllib.request
from typing import Any, Dict, Optional


class CloudApiError(Exception):
    """Structured Keres Cloud error (status + stable code)."""

    def __init__(self, status: int, code: str, message: str) -> None:
        super().__init__(message)
        self.status = status
        self.code = code


class KeresCloudClient:
    def __init__(
        self,
        token: Optional[str] = None,
        base_url: Optional[str] = None,
        timeout: float = 30.0,
    ) -> None:
        self._token = token or os.environ.get("KERES_CLOUD_TOKEN", "")
        self._base = (base_url or os.environ.get("KERES_CLOUD_URL") or "https://api.keresruntime.com").rstrip("/")
        self._timeout = timeout
        if not self._token:
            raise ValueError("KERES_CLOUD_TOKEN or an explicit token is required")

    def _request(self, method: str, path: str, body: Optional[Dict[str, Any]] = None) -> Any:
        data = None if body is None else json.dumps(body).encode("utf-8")
        request = urllib.request.Request(
            f"{self._base}{path}",
            data=data,
            method=method,
            headers={
                "Authorization": f"Bearer {self._token}",
                "Content-Type": "application/json",
            },
        )
        try:
            with urllib.request.urlopen(request, timeout=self._timeout) as response:
                raw = response.read()
                if not raw:
                    return None
                return json.loads(raw.decode("utf-8"))
        except urllib.error.HTTPError as error:
            try:
                payload = json.loads(error.read().decode("utf-8"))
            except Exception:
                payload = {}
            raise CloudApiError(
                error.code,
                str(payload.get("code", f"HTTP_{error.code}")),
                str(payload.get("message", "Keres Cloud request failed.")),
            ) from error

    def status(self) -> Dict[str, Any]:
        return self._request("GET", "/v1/cloud/status")

    def usage(self) -> Dict[str, Any]:
        return self._request("GET", "/v1/cloud/usage")

    def tasks(self) -> Dict[str, Any]:
        return self._request("GET", "/v1/cloud/tasks")

    def run_now(self, task_id: str, task_name: str, profile_group_id: str) -> Dict[str, Any]:
        return self._request(
            "POST",
            "/v1/cloud/run-now",
            {"taskId": task_id, "taskName": task_name, "profileGroupId": profile_group_id},
        )

    def sync_schedule(self, schedule: Dict[str, Any]) -> Dict[str, Any]:
        return self._request("POST", "/v1/cloud/schedules/sync", schedule)

    def set_schedule_state(self, schedule_id: str, action: str) -> Dict[str, Any]:
        if action not in ("pause", "resume"):
            raise ValueError("action must be pause or resume")
        return self._request(
            "POST",
            f"/v1/cloud/schedules/{urllib.parse.quote(schedule_id)}/{action}",
            {},
        )

    def delete_schedule(self, schedule_id: str) -> Dict[str, Any]:
        return self._request(
            "DELETE", f"/v1/cloud/schedules/{urllib.parse.quote(schedule_id)}"
        )

    def remote_login(self, machine_id: str, profile_id: str) -> Dict[str, Any]:
        return self._request(
            "POST",
            "/v1/cloud/remote-login",
            {"machineId": machine_id, "profileId": profile_id, "loginUrl": "about:blank"},
        )

    def close_remote_login(self, session_id: str) -> Dict[str, Any]:
        return self._request(
            "POST",
            f"/v1/cloud/remote-login/{urllib.parse.quote(session_id)}/close",
            {},
        )

    def files_list(self, path: str = "") -> Dict[str, Any]:
        return self._request("GET", f"/v1/cloud/files?path={urllib.parse.quote(path)}")

    def files_download(self, path: str) -> bytes:
        request = urllib.request.Request(
            f"{self._base}/v1/cloud/files/download?path={urllib.parse.quote(path)}",
            headers={"Authorization": f"Bearer {self._token}"},
        )
        try:
            with urllib.request.urlopen(request, timeout=max(self._timeout, 120.0)) as response:
                return response.read()
        except urllib.error.HTTPError as error:
            raise CloudApiError(error.code, f"HTTP_{error.code}", "Cloud file download failed.") from error

    def files_upload(self, path: str, content: bytes, content_type: str = "application/octet-stream") -> Dict[str, Any]:
        request = urllib.request.Request(
            f"{self._base}/v1/cloud/files/upload?path={urllib.parse.quote(path)}",
            data=content,
            method="POST",
            headers={
                "Authorization": f"Bearer {self._token}",
                "Content-Type": content_type,
            },
        )
        try:
            with urllib.request.urlopen(request, timeout=max(self._timeout, 120.0)) as response:
                return json.loads(response.read().decode("utf-8"))
        except urllib.error.HTTPError as error:
            raise CloudApiError(error.code, f"HTTP_{error.code}", "Cloud file upload failed.") from error

    def files_mkdir(self, path: str) -> Dict[str, Any]:
        return self._request("POST", "/v1/cloud/files/folder", {"path": path})

    def files_delete(self, path: str) -> Dict[str, Any]:
        return self._request("DELETE", f"/v1/cloud/files?path={urllib.parse.quote(path)}")

    def files_copy(self, source: str, destination: str) -> Dict[str, Any]:
        return self._request("POST", "/v1/cloud/files/copy", {"from": source, "to": destination})

    def files_move(self, source: str, destination: str) -> Dict[str, Any]:
        return self._request("POST", "/v1/cloud/files/move", {"from": source, "to": destination})
