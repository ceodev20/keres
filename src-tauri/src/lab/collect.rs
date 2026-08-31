//! Measurement collection (vision §15).
//!
//! Runs every probe against one live page through the engine-neutral
//! [`AutomationBackend::evaluate`] channel and parses the JSON payloads into
//! typed measurements. Collection never judges; analysis lives in
//! [`crate::lab::identity`] and the suites.

use serde_json::Value;

use crate::engines::protocol::automation::AutomationSession;
use crate::errors::KeresError;
use crate::lab::probes;

/// One page's measured surfaces.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Measurements {
    pub navigator: Value,
    pub screen: Value,
    pub intl: Value,
    pub webgl: Value,
    pub canvas: Value,
    pub fonts: Value,
    pub media: Value,
    pub api: Value,
    pub permissions: Value,
}

impl Measurements {
    /// Reads a string field out of one of the collected payloads.
    pub fn str<'a>(&'a self, payload: &'a Value, field: &str) -> Option<&'a str> {
        payload.get(field).and_then(Value::as_str)
    }

    /// Reads an optional numeric field (`null` becomes `None`).
    pub fn number(payload: &Value, field: &str) -> Option<f64> {
        payload.get(field).and_then(Value::as_f64)
    }

    /// Reads a boolean field, treating absence as `None`.
    pub fn boolean(payload: &Value, field: &str) -> Option<bool> {
        payload.get(field).and_then(Value::as_bool)
    }
}

/// Executes one probe and parses its JSON-string result.
///
/// Both protocol adapters return remote values as plain JSON, so a probe's
/// `JSON.stringify` payload arrives as `Value::String`; anything else is taken
/// verbatim (defensive — keeps collection working if adapter normalization
/// evolves).
pub fn run_probe(
    session: &dyn AutomationSession,
    page_id: &str,
    script: &str,
) -> Result<Value, KeresError> {
    let raw = session.evaluate(page_id, script)?;
    match raw {
        Value::String(text) => serde_json::from_str(&text).map_err(|error| {
            KeresError::internal(format!("probe returned unparseable JSON: {error}"))
        }),
        other => Ok(other),
    }
}

/// Collects every surface from one page.
pub fn measure(session: &dyn AutomationSession, page_id: &str) -> Result<Measurements, KeresError> {
    Ok(Measurements {
        navigator: run_probe(session, page_id, probes::NAVIGATOR)?,
        screen: run_probe(session, page_id, probes::SCREEN)?,
        intl: run_probe(session, page_id, probes::INTL)?,
        webgl: run_probe(session, page_id, probes::WEBGL)?,
        canvas: run_probe(session, page_id, probes::CANVAS)?,
        fonts: run_probe(session, page_id, probes::FONTS)?,
        media: run_probe(session, page_id, probes::MEDIA)?,
        api: run_probe(session, page_id, probes::API_BASICS)?,
        permissions: run_probe(session, page_id, probes::PERMISSIONS)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::{ErrorCategory, KeresError};
    use std::cell::RefCell;

    /// A fake backend returning canned results per probe keyword.
    struct FakeSession {
        responses: RefCell<Vec<(String, Value)>>,
    }

    impl FakeSession {
        fn new(responses: Vec<(&str, Value)>) -> Self {
            Self {
                responses: RefCell::new(
                    responses
                        .into_iter()
                        .map(|(key, value)| (key.to_string(), value))
                        .collect(),
                ),
            }
        }
    }

    // Only `evaluate` matters for collection; everything else is unsupported
    // by default on AutomationBackend.
    type NP = crate::engines::protocol::session::NativePage;

    impl crate::engines::protocol::BrowserSession for FakeSession {
        fn protocol(&self) -> &'static str {
            "fake"
        }
        fn list_pages(&self) -> Result<Vec<NP>, KeresError> {
            Ok(Vec::new())
        }
        fn create_page(&self) -> Result<NP, KeresError> {
            Err(KeresError::internal("fake session"))
        }
        fn close_page(&self, _native_id: &str) -> Result<(), KeresError> {
            Err(KeresError::internal("fake session"))
        }
        fn activate_page(&self, _native_id: &str) -> Result<(), KeresError> {
            Ok(())
        }
        fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<Value> {
            tokio::sync::broadcast::channel(1).1
        }
        fn close(&self) {}
    }

    impl crate::engines::protocol::automation::AutomationBackend for FakeSession {
        fn engine(&self) -> crate::runtime::model::Engine {
            crate::runtime::model::Engine::Chromium
        }

        fn evaluate(&self, _page: &str, script: &str) -> Result<Value, KeresError> {
            for (key, value) in self.responses.borrow().iter() {
                if script.contains(key.as_str()) {
                    return Ok(value.clone());
                }
            }
            Err(KeresError::internal("unexpected probe"))
        }
    }

    #[test]
    fn parses_stringified_probe_payloads() {
        let session = FakeSession::new(vec![
            (
                "navigator",
                serde_json::json!(r#"{"ua":"Test","webdriver":false}"#),
            ),
            (
                "timeZone",
                serde_json::json!(r#"{"timeZone":"America/New_York"}"#),
            ),
        ]);
        let navigator = run_probe(&session, "p", probes::NAVIGATOR).unwrap();
        assert_eq!(navigator["ua"], "Test");
        assert_eq!(navigator["webdriver"], false);
        let intl = run_probe(&session, "p", probes::INTL).unwrap();
        assert_eq!(intl["timeZone"], "America/New_York");
    }

    #[test]
    fn non_string_results_pass_through() {
        let session = FakeSession::new(vec![("webdriver", serde_json::json!({ "a": 1 }))]);
        let value = run_probe(&session, "p", "x webdriver x").unwrap();
        assert_eq!(value["a"], 1);
    }

    #[test]
    fn unparseable_payloads_are_internal_errors() {
        let session = FakeSession::new(vec![("navigator", serde_json::json!("not-json"))]);
        let error = run_probe(&session, "p", probes::NAVIGATOR).unwrap_err();
        assert_eq!(error.category, ErrorCategory::Internal);
    }

    #[test]
    fn measure_collects_all_surfaces() {
        let session = FakeSession::new(vec![
            ("hardwareConcurrency", serde_json::json!(r#"{"ua":"U"}"#)),
            ("devicePixelRatio", serde_json::json!(r#"{"width":1}"#)),
            ("timeZone", serde_json::json!(r#"{"timeZone":"TZ"}"#)),
            (
                "debug_renderer_info",
                serde_json::json!(r#"{"supported":false}"#),
            ),
            (
                "toDataURL",
                serde_json::json!(r#"{"supported":true,"hash":"ab"}"#),
            ),
            ("offsetWidth", serde_json::json!(r#"{"available":[]}"#)),
            ("enumerateDevices", serde_json::json!(r#"{"audioinput":1}"#)),
            (
                "mutationObserver",
                serde_json::json!(r#"{"storageLocal":true}"#),
            ),
            ("permissions.query", serde_json::json!(r#"{"ok":true}"#)),
        ]);

        // The fake matches probes by unique substrings (see keys above), so
        // overlapping scripts like NAVIGATOR/API never cross-match.
        let measurements = measure(&session, "page").unwrap();
        assert_eq!(measurements.navigator["ua"], "U");
        assert_eq!(measurements.screen["width"], 1);
        assert_eq!(measurements.intl["timeZone"], "TZ");
        assert_eq!(measurements.webgl["supported"], false);
        assert_eq!(measurements.canvas["hash"], "ab");
        assert_eq!(measurements.fonts["available"], serde_json::json!([]));
        assert_eq!(measurements.media["audioinput"], 1);
        assert_eq!(measurements.api["storageLocal"], true);
        assert_eq!(measurements.permissions["ok"], true);
    }

    #[test]
    fn accessors_handle_null_and_absence() {
        let payload = serde_json::json!({"deviceMemory": null, "webdriver": false});
        assert_eq!(Measurements::number(&payload, "deviceMemory"), None);
        assert_eq!(Measurements::boolean(&payload, "webdriver"), Some(false));
        assert_eq!(Measurements::boolean(&payload, "missing"), None);
        assert_eq!(
            Measurements {
                navigator: payload.clone(),
                ..Default::default()
            }
            .str(&payload, "nope"),
            None
        );
    }
}
