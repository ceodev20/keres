"""Operation builders: the typed surface maps 1:1 onto the Keres
``AutomationOperation`` wire schema (camelCase tagged enums). These builders
are the single place that knows the shapes — Page and Locator compose them.

GOLDEN CONTRACT: the dicts produced here must stay byte-identical to
``@keres/playwright``'s ``internal/operations.ts``. The golden tests in both
packages pin the same shapes; any wire-shape change must touch BOTH suites.
"""

from __future__ import annotations

from dataclasses import dataclass
import re
from typing import Any, Dict, List, Optional, Sequence, Union
from urllib.parse import urlparse

from ._errors import TimeoutError, from_gateway_error
from ._protocol import ActionResult, ErrorShape

# --- locators -----------------------------------------------------------------


@dataclass(frozen=True)
class Css:
    selector: str


@dataclass(frozen=True)
class XPath:
    expression: str


@dataclass(frozen=True)
class Text:
    text: str
    exact: bool = False


@dataclass(frozen=True)
class Role:
    role: str
    name: Optional[str] = None


@dataclass(frozen=True)
class Label:
    text: str


@dataclass(frozen=True)
class Placeholder:
    text: str


@dataclass(frozen=True)
class TestId:
    id: str


LocatorSpec = Union[Css, XPath, Text, Role, Label, Placeholder, TestId]


def normalize_spec(spec: Any) -> LocatorSpec:
    """Accepts dataclass specs or tagged-dict literals (`{"type": "css", ...}`)."""
    if not isinstance(spec, dict):
        return spec
    kind = spec["type"]
    if kind == "css":
        return Css(spec["selector"])
    if kind == "xpath":
        return XPath(spec["expression"])
    if kind == "text":
        return Text(text=spec["text"], exact=spec.get("exact", False))
    if kind == "role":
        return Role(role=spec["role"], name=spec.get("name"))
    if kind == "label":
        return Label(spec["text"])
    if kind == "placeholder":
        return Placeholder(spec["text"])
    return TestId(spec["id"])


def locator_json(spec: Any) -> Dict[str, Any]:
    spec = normalize_spec(spec)
    if isinstance(spec, Css):
        return {"type": "css", "selector": spec.selector}
    if isinstance(spec, XPath):
        return {"type": "xpath", "expression": spec.expression}
    if isinstance(spec, Text):
        return {"type": "text", "text": spec.text, "exact": spec.exact}
    if isinstance(spec, Role):
        json: Dict[str, Any] = {"type": "role", "role": spec.role}
        if spec.name is not None:
            json["name"] = spec.name
        return json
    if isinstance(spec, Label):
        return {"type": "label", "text": spec.text}
    if isinstance(spec, Placeholder):
        return {"type": "placeholder", "text": spec.text}
    return {"type": "testId", "id": spec.id}


def _target(locator: LocatorSpec) -> Dict[str, Any]:
    return {"type": "locator", "locator": locator_json(locator)}


def _target_from(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    """A locator spec, a snapshot element ref id, or a frame composition."""
    if isinstance(source, str):
        return {"type": "ref", "refId": source}
    if isinstance(source, dict) and "frame" in source:
        # FrameTargetSpec: {"frame": <iframe selector>, "locator": <inner>}
        return {
            "type": "frame",
            "frame": locator_json(source["frame"]),
            "locator": locator_json(source["locator"]),
        }
    return _target(source)


# --- wait/navigation options ----------------------------------------------------


def _wait_until_json(wait_until: str) -> str:
    return {
        "commit": "COMMIT",
        "domContentLoaded": "DOM_CONTENT_LOADED",
        "load": "LOAD",
        # Reserved forward contract on the Rust side; spelled specially there.
        "networkIdle": "network_idle",
    }[wait_until]


def _selector_state_json(state: str) -> str:
    return {
        "visible": "VISIBLE",
        "hidden": "HIDDEN",
        "attached": "ATTACHED",
        "detached": "DETACHED",
    }[state]


def _load_state_json(state: str) -> str:
    return {
        "domContentLoaded": "DOM_CONTENT_LOADED",
        "load": "LOAD",
        "networkIdle": "NETWORK_IDLE",
    }[state]


def url_pattern_json(pattern: Any) -> Dict[str, Any]:
    """Maps a Playwright-style URL pattern onto Keres' matcher.

    Playwright accepts a string, a compiled regex, or a predicate. Keres
    matches by exact / glob / substring, so a string maps to ``exact`` and a
    compiled regex maps to ``contains`` over its literal source. Anything
    else is refused HERE with a clear message — a malformed pattern used to
    surface as a cryptic "missing field `value`" from the gateway.
    """
    if isinstance(pattern, str):
        return {"type": "exact", "value": pattern}
    if isinstance(pattern, re.Pattern):
        return {"type": "contains", "value": pattern.pattern}
    if not isinstance(pattern, dict):
        raise TypeError(
            "wait_for_url needs a URL string, a compiled regex, or "
            "{'exact' | 'glob' | 'contains'}"
        )
    if pattern.get("exact") is not None:
        return {"type": "exact", "value": pattern["exact"]}
    if pattern.get("glob") is not None:
        return {"type": "glob", "value": pattern["glob"]}
    if pattern.get("contains") is not None:
        return {"type": "contains", "value": pattern["contains"]}
    raise TypeError(
        "wait_for_url needs a URL string, a compiled regex, or "
        "{'exact' | 'glob' | 'contains'}"
    )


# --- cookie/storage models --------------------------------------------------------


def cookie_json(cookie: Dict[str, Any]) -> Dict[str, Any]:
    json: Dict[str, Any] = {
        "name": cookie.get("name"),
        "value": cookie.get("value"),
    }
    for key in ("domain", "path", "secure", "httpOnly", "sameSite", "expiresMs"):
        if cookie.get(key) is not None:
            json[key] = cookie[key]
    url = cookie.get("url")
    if url is not None:
        # Derive domain/path defaults from an URL form for convenience.
        try:
            parsed = urlparse(url)
            json.setdefault("domain", parsed.hostname)
            json.setdefault("path", "/")
        except ValueError:
            pass  # let the server validate instead
    json.setdefault("domain", "")
    json.setdefault("path", "/")
    return json


# --- execution ---------------------------------------------------------------------


async def execute(
    connection: Any,
    session_id: str,
    page_id: str,
    operation: Dict[str, Any],
    timeout_ms: Optional[float] = None,
) -> ActionResult:
    """Runs one operation; failures surface through one typed hierarchy."""
    result = await connection.request(
        "automation.execute",
        {"request": {"sessionId": session_id, "operation": {**operation, "pageId": page_id}}},
        timeout_ms,
    )
    action = ActionResult.from_mapping(result)
    if action.status == "FAILED":
        raise from_gateway_error(
            action.error
            or ErrorShape(
                code="ACTION_FAILED",
                message="the automation action failed",
                category="AUTOMATION",
            )
        )
    if action.status == "TIMEOUT":
        raise TimeoutError(
            ErrorShape(
                code="ACTION_TIMEOUT",
                message="the automation action timed out",
                category="AUTOMATION",
            )
        )
    return action


async def execute_data(
    connection: Any,
    session_id: str,
    page_id: str,
    operation: Dict[str, Any],
    timeout_ms: Optional[float] = None,
) -> Any:
    """Unwraps ``ActionResult.data`` payloads produced by the engine adapters."""
    action = await execute(connection, session_id, page_id, operation, timeout_ms)
    return action.data


# --- concrete builders ----------------------------------------------------------------


def navigate(url: str, options: Optional[dict] = None) -> Dict[str, Any]:
    json: Dict[str, Any] = {"type": "navigate", "url": url}
    wait_until = (options or {}).get("waitUntil")
    if wait_until:
        json["waitUntil"] = _wait_until_json(wait_until)
    return json


def reload() -> Dict[str, Any]:
    return {"type": "reload"}


def back() -> Dict[str, Any]:
    return {"type": "back"}


def forward() -> Dict[str, Any]:
    return {"type": "forward"}


def click(source: Union[LocatorSpec, str], click_count: Optional[int] = None) -> Dict[str, Any]:
    json: Dict[str, Any] = {"type": "click", "target": _target_from(source)}
    if click_count is not None:
        json["clickCount"] = click_count
    return json


def double_click(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "doubleClick", "target": _target_from(source)}


def fill(source: Union[LocatorSpec, str], value: str) -> Dict[str, Any]:
    return {"type": "fill", "target": _target_from(source), "value": value}


def type_text(source: Union[LocatorSpec, str], text: str) -> Dict[str, Any]:
    return {"type": "typeText", "target": _target_from(source), "text": text}


def press(source: Union[LocatorSpec, str], key: str) -> Dict[str, Any]:
    return {"type": "press", "target": _target_from(source), "key": key}


def select_option(source: Union[LocatorSpec, str], values: Sequence[str]) -> Dict[str, Any]:
    return {
        "type": "selectOption",
        "target": _target_from(source),
        "values": list(values),
    }


def check(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "check", "target": _target_from(source)}


def uncheck(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "uncheck", "target": _target_from(source)}


def hover(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "hover", "target": _target_from(source)}


def focus(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "focus", "target": _target_from(source)}


def scroll(x: float, y: float) -> Dict[str, Any]:
    return {"type": "scroll", "x": x, "y": y}


def wait_for_selector(
    spec: LocatorSpec, state: str, timeout_ms: Optional[float] = None
) -> Dict[str, Any]:
    json: Dict[str, Any] = {
        "type": "waitForSelector",
        "locator": locator_json(spec),
        "state": _selector_state_json(state),
    }
    if timeout_ms is not None:
        json["timeoutMs"] = timeout_ms
    return json


def wait_for_url(pattern: Any, timeout_ms: Optional[float] = None) -> Dict[str, Any]:
    json: Dict[str, Any] = {
        "type": "waitForUrl",
        "pattern": url_pattern_json(pattern),
    }
    if timeout_ms is not None:
        json["timeoutMs"] = timeout_ms
    return json


def wait_for_load_state(state: str, timeout_ms: Optional[float] = None) -> Dict[str, Any]:
    json: Dict[str, Any] = {"type": "waitForLoadState", "state": _load_state_json(state)}
    if timeout_ms is not None:
        json["timeoutMs"] = timeout_ms
    return json


def evaluate(script: str) -> Dict[str, Any]:
    return {"type": "evaluate", "script": script}


def snapshot(limits: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
    json: Dict[str, Any] = {"type": "snapshot"}
    if limits:
        json["limits"] = limits
    return json


def screenshot(options: Dict[str, Any]) -> Dict[str, Any]:
    mode = options.get("mode", "viewport")
    format_ = options.get("format", "png")
    payload: Dict[str, Any] = {
        "mode": "FULL_PAGE" if mode == "fullPage" else ("ELEMENT" if mode == "element" else "VIEWPORT"),
        "format": "JPEG" if format_ == "jpeg" else "PNG",
    }
    quality = options.get("quality")
    if quality is not None:
        payload["quality"] = quality
    payload["fullPage"] = mode == "fullPage"
    return {"type": "screenshot", "options": payload}


def get_text(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "getText", "target": _target_from(source)}


def get_attribute(source: Union[LocatorSpec, str], name: str) -> Dict[str, Any]:
    return {"type": "getAttribute", "target": _target_from(source), "name": name}


def is_visible(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "isVisible", "target": _target_from(source)}


def is_enabled(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "isEnabled", "target": _target_from(source)}


def is_checked(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "isChecked", "target": _target_from(source)}


def get_cookies() -> Dict[str, Any]:
    return {"type": "getCookies"}


def set_cookie(cookie: Dict[str, Any]) -> Dict[str, Any]:
    return {"type": "setCookie", "cookie": cookie_json(cookie)}


def delete_cookie(name: str, url: str) -> Dict[str, Any]:
    return {"type": "deleteCookie", "name": name, "url": url}


def clear_cookies() -> Dict[str, Any]:
    return {"type": "clearCookies"}


def get_storage(storage_type: str) -> Dict[str, Any]:
    return {"type": "getStorage", "storageType": "LOCAL" if storage_type == "local" else "SESSION"}


def set_storage(storage_type: str, key: str, value: str) -> Dict[str, Any]:
    return {
        "type": "setStorage",
        "storageType": "LOCAL" if storage_type == "local" else "SESSION",
        "key": key,
        "value": value,
    }


def remove_storage(storage_type: str, key: str) -> Dict[str, Any]:
    return {
        "type": "removeStorage",
        "storageType": "LOCAL" if storage_type == "local" else "SESSION",
        "key": key,
    }


def list_frames() -> Dict[str, Any]:
    return {"type": "listFrames"}


def list_downloads() -> Dict[str, Any]:
    return {"type": "listDownloads"}


def dialog_accept() -> Dict[str, Any]:
    return {"type": "dialogAccept"}


def dialog_dismiss() -> Dict[str, Any]:
    return {"type": "dialogDismiss"}


# --- Stage 12B builders -------------------------------------------------------------


def blur(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "blur", "target": _target_from(source)}


def scroll_into_view(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "scrollIntoView", "target": _target_from(source)}


def key_down(key: str) -> Dict[str, Any]:
    return {"type": "keyDown", "key": key}


def key_up(key: str) -> Dict[str, Any]:
    return {"type": "keyUp", "key": key}


def insert_text(text: str) -> Dict[str, Any]:
    return {"type": "insertText", "text": text}


def mouse_move(x: float, y: float) -> Dict[str, Any]:
    return {"type": "mouseMove", "x": x, "y": y}


def mouse_click(x: float, y: float, click_count: Optional[int] = None) -> Dict[str, Any]:
    json: Dict[str, Any] = {"type": "mouseClick", "x": x, "y": y}
    if click_count is not None:
        json["clickCount"] = click_count
    return json


def mouse_down() -> Dict[str, Any]:
    return {"type": "mouseDown"}


def mouse_up() -> Dict[str, Any]:
    return {"type": "mouseUp"}


def wheel(delta_x: float, delta_y: float) -> Dict[str, Any]:
    return {"type": "wheel", "deltaX": delta_x, "deltaY": delta_y}


def wait_for_function(script: str, timeout_ms: Optional[float] = None) -> Dict[str, Any]:
    json: Dict[str, Any] = {"type": "waitForFunction", "script": script}
    if timeout_ms is not None:
        json["timeoutMs"] = timeout_ms
    return json


def get_property(source: Union[LocatorSpec, str], name: str) -> Dict[str, Any]:
    return {"type": "getProperty", "target": _target_from(source), "name": name}


def get_html(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "getHtml", "target": _target_from(source)}


def is_editable(source: Union[LocatorSpec, str]) -> Dict[str, Any]:
    return {"type": "isEditable", "target": _target_from(source)}


def clear_storage(storage_type: str) -> Dict[str, Any]:
    return {
        "type": "clearStorage",
        "storageType": "LOCAL" if storage_type == "local" else "SESSION",
    }


def dialog_input(text: str) -> Dict[str, Any]:
    return {"type": "dialogInput", "text": text}


def list_network_requests() -> Dict[str, Any]:
    return {"type": "listNetworkRequests"}


def batch(
    actions: List[Dict[str, Any]],
) -> Dict[str, Any]:
    """Each action: ``{"actionId": optional, "operation": <op dict>}``."""
    return {
        "type": "batch",
        "actions": [
            {k: v for k, v in action.items() if k == "operation" or v is not None}
            for action in actions
        ],
    }


def set_input_files(source: Union[LocatorSpec, str], files: Sequence[str]) -> Dict[str, Any]:
    return {"type": "setInputFiles", "target": _target_from(source), "files": list(files)}


def screenshot_element(source: Union[LocatorSpec, str], options: Optional[dict] = None) -> Dict[str, Any]:
    options = options or {}
    format_ = options.get("format")
    quality = options.get("quality")
    json: Dict[str, Any] = {
        "type": "screenshotElement",
        "target": _target_from(source),
        "format": "JPEG" if format_ == "jpeg" else "PNG",
    }
    if quality is not None:
        json["quality"] = quality
    return json


def export_storage_state() -> Dict[str, Any]:
    return {"type": "exportStorageState"}


def import_storage_state(state: Dict[str, Any]) -> Dict[str, Any]:
    return {"type": "importStorageState", "state": state}


def route_action_json(action: Dict[str, Any]) -> Dict[str, Any]:
    """``{"kind": "abort"}`` or fulfill with body convenience encoding."""
    if action.get("kind") == "abort":
        return {"kind": "abort"}
    import base64 as _base64

    json: Dict[str, Any] = {"kind": "fulfill", "status": action["status"]}
    if action.get("headers"):
        json["headers"] = action["headers"]
    if action.get("bodyBase64") is not None:
        json["bodyBase64"] = action["bodyBase64"]
    elif action.get("body") is not None:
        json["bodyBase64"] = _base64.b64encode(str(action["body"]).encode()).decode()
    return json


def add_route(pattern: Dict[str, Any], action: Dict[str, Any]) -> Dict[str, Any]:
    return {
        "type": "addRoute",
        "pattern": url_pattern_json(pattern),
        "action": route_action_json(action),
    }


def clear_routes(pattern: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
    json: Dict[str, Any] = {"type": "clearRoutes"}
    if pattern:
        json["pattern"] = url_pattern_json(pattern)
    return json
