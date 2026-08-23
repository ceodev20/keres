"""Golden-shape tests: byte-identical wire shapes to @keres/playwright.

Ported assertion-for-assertion from ``test/mappings.test.ts``. Any wire-shape
change must touch BOTH suites (see _operations.py header).
"""

from keres_playwright._errors import from_gateway_error
from keres_playwright._operations import (
    click,
    cookie_json,
    fill,
    locator_json,
    navigate,
    screenshot,
    set_cookie,
    set_storage,
    wait_for_load_state,
    wait_for_selector,
    wait_for_url,
)
from keres_playwright._operations import Css, Role


class TestLocatorSerialization:
    def test_maps_every_strategy_onto_the_wire_shape(self):
        from keres_playwright._operations import Label, Placeholder, TestId, Text, XPath

        assert locator_json(Css(selector="#a")) == {"type": "css", "selector": "#a"}
        assert locator_json(XPath(expression="//button[1]")) == {
            "type": "xpath",
            "expression": "//button[1]",
        }
        assert locator_json(Text(text="Sign in")) == {
            "type": "text",
            "text": "Sign in",
            "exact": False,
        }
        assert locator_json(Role(role="button", name="Sign in")) == {
            "type": "role",
            "role": "button",
            "name": "Sign in",
        }
        assert locator_json(Label(text="Email")) == {"type": "label", "text": "Email"}
        assert locator_json(Placeholder(text="you@x.dev")) == {
            "type": "placeholder",
            "text": "you@x.dev",
        }
        assert locator_json(TestId(id="submit")) == {"type": "testId", "id": "submit"}

    def test_role_omits_name_when_absent(self):
        assert locator_json(Role(role="button")) == {"type": "role", "role": "button"}

    def test_tagged_dict_literals_are_accepted_like_ts_object_literals(self):
        assert locator_json({"type": "css", "selector": "#a"}) == {
            "type": "css",
            "selector": "#a",
        }
        assert locator_json({"type": "role", "role": "button", "name": "Sign in"}) == {
            "type": "role",
            "role": "button",
            "name": "Sign in",
        }
        assert wait_for_selector({"type": "css", "selector": "h3"}, "visible") == {
            "type": "waitForSelector",
            "locator": {"type": "css", "selector": "h3"},
            "state": "VISIBLE",
        }


class TestOperationBuilders:
    def test_navigation_maps_wait_until_including_network_idle_contract(self):
        assert navigate("https://example.com") == {"type": "navigate", "url": "https://example.com"}
        assert navigate("https://example.com", {"waitUntil": "domContentLoaded"}) == {
            "type": "navigate",
            "url": "https://example.com",
            "waitUntil": "DOM_CONTENT_LOADED",
        }
        assert navigate("https://example.com", {"waitUntil": "networkIdle"}) == {
            "type": "navigate",
            "url": "https://example.com",
            "waitUntil": "network_idle",
        }

    def test_waits_carry_typed_states_and_optional_deadlines(self):
        assert wait_for_selector(Css(selector="#a"), "visible", 5000) == {
            "type": "waitForSelector",
            "locator": {"type": "css", "selector": "#a"},
            "state": "VISIBLE",
            "timeoutMs": 5000,
        }
        assert wait_for_url({"glob": "https://x/*/pricing"}, 250) == {
            "type": "waitForUrl",
            "pattern": {"type": "glob", "value": "https://x/*/pricing"},
            "timeoutMs": 250,
        }
        assert wait_for_load_state("load") == {"type": "waitForLoadState", "state": "LOAD"}

    def test_screenshots_map_full_page_onto_the_full_page_mode(self):
        assert screenshot({"mode": "viewport"}) == {
            "type": "screenshot",
            "options": {"mode": "VIEWPORT", "format": "PNG", "fullPage": False},
        }
        assert screenshot({"mode": "fullPage", "format": "jpeg", "quality": 80}) == {
            "type": "screenshot",
            "options": {
                "mode": "FULL_PAGE",
                "format": "JPEG",
                "quality": 80,
                "fullPage": True,
            },
        }

    def test_storage_and_cookies_serialize_engine_neutral_shapes(self):
        assert set_storage("session", "k", "v") == {
            "type": "setStorage",
            "storageType": "SESSION",
            "key": "k",
            "value": "v",
        }
        built = set_cookie({"name": "sid", "value": "abc", "url": "https://example.com/app"})
        assert built["type"] == "setCookie"
        assert built["cookie"]["domain"] == "example.com"
        assert built["cookie"]["path"] == "/"

    def test_targeted_ops_use_locator_targets(self):
        assert fill(Css(selector="#email"), "a@b.dev") == {
            "type": "fill",
            "target": {"type": "locator", "locator": {"type": "css", "selector": "#email"}},
            "value": "a@b.dev",
        }
        # Bare strings are snapshot element reference ids, not selectors.
        assert click("el_42") == {"type": "click", "target": {"type": "ref", "refId": "el_42"}}


class TestErrorTranslation:
    base = {"message": "boom", "category": "AUTOMATION"}

    def _shape(self, code):
        from keres_playwright._protocol import ErrorShape

        return ErrorShape(code=code, message=self.base["message"], category="AUTOMATION")

    def test_maps_stable_codes_to_playwright_familiar_classes(self):
        assert type(from_gateway_error(self._shape("NAVIGATION_TIMEOUT"))).__name__ == "TimeoutError"
        assert (
            type(from_gateway_error(self._shape("CAPABILITY_UNSUPPORTED"))).__name__
            == "UnsupportedCapabilityError"
        )
        assert (
            type(from_gateway_error(self._shape("ENGINE_VARIANT_UNAVAILABLE"))).__name__
            == "UnsupportedCapabilityError"
        )
        assert (
            type(from_gateway_error(self._shape("GATEWAY_PERMISSION_DENIED"))).__name__
            == "PermissionDeniedError"
        )
        assert type(from_gateway_error(self._shape("PROFILE_NOT_FOUND"))).__name__ == "ProfileError"
        assert type(from_gateway_error(self._shape("SESSION_CLOSED"))).__name__ == "TargetClosedError"
        assert type(from_gateway_error(self._shape("GATEWAY_SERVER_BUSY"))).__name__ == "ServerBusyError"
        assert type(from_gateway_error(self._shape("SOMETHING_ELSE"))).__name__ == "KeresError"

    def test_preserves_the_structured_keres_code_on_every_error(self):
        error = from_gateway_error(self._shape("PROFILE_LOCKED"))
        assert error.code == "PROFILE_LOCKED"
        assert str(error) == "boom"


def test_cookie_json_derives_domain_and_path_from_url():
    shaped = cookie_json({"name": "a", "value": "b", "url": "https://sub.example.com/x"})
    assert shaped["domain"] == "sub.example.com"
    assert shaped["path"] == "/"

class TestStage12bShapes:
    """Stage 12B wire shapes mirror @keres/playwright byte-for-byte."""

    def test_frame_target_composition(self):
        import keres_playwright._operations as ops

        frame = {"frame": {"type": "css", "selector": "#payment"}, "locator": {"type": "css", "selector": "input#cc"}}
        assert ops.click(frame) == {
            "type": "click",
            "target": {
                "type": "frame",
                "frame": {"type": "css", "selector": "#payment"},
                "locator": {"type": "css", "selector": "input#cc"},
            },
        }

    def test_upload_storage_state_and_routes(self):
        import base64
        import keres_playwright._operations as ops

        assert ops.set_input_files({"type": "css", "selector": "input[type=file]"}, ["C:\\tmp\\a.png"]) == {
            "type": "setInputFiles",
            "target": {"type": "locator", "locator": {"type": "css", "selector": "input[type=file]"}},
            "files": ["C:\\tmp\\a.png"],
        }
        assert ops.add_route({"glob": "**/*.png"}, {"kind": "abort"}) == {
            "type": "addRoute",
            "pattern": {"type": "glob", "value": "**/*.png"},
            "action": {"kind": "abort"},
        }
        body = base64.b64encode(b"{}").decode()
        assert ops.add_route({"contains": "/api"}, {"kind": "fulfill", "status": 200, "body": "{}"}) == {
            "type": "addRoute",
            "pattern": {"type": "contains", "value": "/api"},
            "action": {"kind": "fulfill", "status": 200, "bodyBase64": body},
        }
        assert ops.clear_routes() == {"type": "clearRoutes"}
        assert ops.export_storage_state() == {"type": "exportStorageState"}
        assert ops.import_storage_state({"cookies": [], "origins": []}) == {
            "type": "importStorageState",
            "state": {"cookies": [], "origins": []},
        }
        assert ops.batch([{"operation": {"type": "reload"}}]) == {
            "type": "batch",
            "actions": [{"operation": {"type": "reload"}}],
        }

    def test_raw_input_builders(self):
        import keres_playwright._operations as ops

        assert ops.mouse_move(10, 20) == {"type": "mouseMove", "x": 10, "y": 20}
        assert ops.wheel(0, -120) == {"type": "wheel", "deltaX": 0, "deltaY": -120}
        assert ops.key_down("Shift") == {"type": "keyDown", "key": "Shift"}
        assert ops.wait_for_function("() => true", 1500) == {
            "type": "waitForFunction",
            "script": "() => true",
            "timeoutMs": 1500,
        }
        assert ops.dialog_input("answer") == {"type": "dialogInput", "text": "answer"}
        assert ops.clear_storage("session") == {"type": "clearStorage", "storageType": "SESSION"}
        assert ops.screenshot_element({"type": "css", "selector": "#hero"}, {"format": "jpeg"}) == {
            "type": "screenshotElement",
            "target": {"type": "locator", "locator": {"type": "css", "selector": "#hero"}},
            "format": "JPEG",
        }
