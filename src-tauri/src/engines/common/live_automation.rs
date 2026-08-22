//! Live automation-contract runner (test-only helper).
//!
//! Exercises the engine-neutral automation contract against a real browser:
//! navigate, resolve locators, fill, click, evaluate, snapshot, screenshot, and
//! cookie access. Every engine provider's live gate calls the same contract so
//! the cross-engine guarantee is measured, not claimed (AGENTS.md §29/§49).
//!
//! This module is only compiled for tests and is never part of the shipped
//! runtime.

#![cfg(test)]

use crate::automation::model::{
    Locator, NavigationResult, NavigationStatus, NavigationWaitUntil, ScreenshotOptions,
    SnapshotLimits,
};
use crate::engines::protocol::session_for;
use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeEndpoint};

const SETUP_SCRIPT: &str = r#"
document.body.innerHTML =
  '<input id="q" name="q" type="text" placeholder="Search">' +
  '<button id="go" type="button">Go</button>' +
  '<div id="out"></div>';
document.getElementById('go').onclick = function () {
  document.getElementById('out').textContent = document.getElementById('q').value;
};
true;
"#;

/// Runs the shared automation contract against `endpoint`. Callers must only
/// invoke this when a real engine is resolvable (live gates).
pub fn run_automation_contract(
    engine: Engine,
    endpoint: &RuntimeEndpoint,
) -> Result<(), KeresError> {
    let session = session_for(engine, endpoint)?;
    let native_id = {
        let pages = session.list_pages()?;
        match pages.first() {
            Some(page) => page.native_id.clone(),
            None => session.create_page()?.native_id,
        }
    };

    // Navigate to a blank page (safe under the Keres URL policy) and inject a
    // form the contract can interact with.
    let navigation: NavigationResult =
        session.navigate(&native_id, "about:blank", NavigationWaitUntil::Load)?;
    assert_eq!(navigation.status, NavigationStatus::Completed);

    let setup = session.evaluate(&native_id, SETUP_SCRIPT)?;
    assert_eq!(setup, serde_json::json!(true));

    // Fill the input by locator.
    let input = session.resolve_element(
        &native_id,
        &Locator::Css {
            selector: "#q".to_string(),
        },
    )?;
    session.fill(&native_id, &input, "keres")?;
    let typed = session.evaluate(&native_id, "document.getElementById('q').value")?;
    assert_eq!(typed, serde_json::json!("keres"));

    // Click the button and verify the script ran.
    let button = session.resolve_element(
        &native_id,
        &Locator::Role {
            role: "button".to_string(),
            name: Some("Go".to_string()),
        },
    )?;
    session.click(&native_id, &button, 1)?;
    let output = session.evaluate(&native_id, "document.getElementById('out').textContent")?;
    assert_eq!(output, serde_json::json!("keres"));

    // Snapshot must include the interactable elements.
    let snapshot = session.snapshot(&native_id, &SnapshotLimits::default())?;
    assert!(
        !snapshot.elements.is_empty(),
        "snapshot should include page elements"
    );

    // Screenshot returns encoded image data.
    let screenshot = session.screenshot(&native_id, &ScreenshotOptions::default())?;
    assert!(
        !screenshot.base64.is_empty(),
        "screenshot should return image data"
    );

    // Cookies are observable (may be empty on about:blank).
    let _cookies = session.get_cookies(&native_id)?;

    session.close();
    log::info!("automation contract passed for {engine}");
    Ok(())
}
