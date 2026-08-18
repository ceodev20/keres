//! Browser object mapping (Stage 6 §10).
//!
//! Maps protocol objects to Keres objects and back, so application code never
//! touches CDP targets or BiDi contexts directly:
//!
//! ```text
//! Keres Page    <->  CDP Target        (Chromium)
//! Keres Page    <->  BiDi BrowsingContext (Gecko)
//! Keres Session <->  CDP Connection / BiDi Session
//! ```
//!
//! Stage 6 maps the objects the current status clients already observe. Live
//! target/session discovery arrives with the session and automation stages; the
//! mapping contract here is what those stages will extend.

use crate::engines::chromium::cdp::client::BrowserVersion;
use crate::engines::core::browser::{Browser, Frame, Page, Target};
use crate::engines::gecko::bidi::status::{BidiContext, BidiStatus};

/// Maps a CDP `Browser.getVersion` result onto a Keres `Browser`.
pub fn browser_from_cdp_version(version: &BrowserVersion) -> Browser {
    Browser {
        engine: crate::runtime::model::Engine::Chromium,
        version: version.product.clone(),
        user_agent: version.user_agent.clone(),
        protocol: "cdp".to_string(),
    }
}

/// Maps a BiDi status probe onto a Keres `Browser`.
pub fn browser_from_bidi_status(status: &BidiStatus) -> Browser {
    Browser {
        engine: crate::runtime::model::Engine::Gecko,
        version: status.browser_version.clone(),
        user_agent: status.user_agent.clone(),
        protocol: "bidi".to_string(),
    }
}

/// Maps a BiDi top-level browsing context onto a Keres `Page`.
pub fn page_from_bidi_context(context: &BidiContext) -> Page {
    Page {
        id: context.id.clone(),
        url: context.url.clone(),
        title: context.title.clone(),
        context: context.user_context.clone(),
    }
}

/// Maps a BiDi browsing context onto a Keres `Target`. The status probe cannot
/// observe parent/child structure, so `kind` is the stable `page` label.
#[allow(dead_code)] // populated by the session stage (9)
pub fn target_from_bidi_context(context: &BidiContext) -> Target {
    Target {
        id: context.id.clone(),
        kind: "page".to_string(),
        url: context.url.clone(),
    }
}

/// Maps a BiDi browsing context onto a Keres `Frame`. Parentage is unknown at
/// status level; the session layer populates it later.
#[allow(dead_code)] // populated by the session stage (9)
pub fn frame_from_bidi_context(context: &BidiContext) -> Frame {
    Frame {
        id: context.id.clone(),
        parent: None,
        url: context.url.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(id: &str) -> BidiContext {
        BidiContext {
            id: id.to_string(),
            url: "https://example.com".to_string(),
            title: "Example".to_string(),
            user_context: Some("default".to_string()),
        }
    }

    #[test]
    fn page_maps_bidi_context_fields() {
        let page = page_from_bidi_context(&context("ctx-1"));
        assert_eq!(page.id, "ctx-1");
        assert_eq!(page.url, "https://example.com");
        assert_eq!(page.title, "Example");
        assert_eq!(page.context.as_deref(), Some("default"));
    }

    #[test]
    fn target_and_frame_derive_from_context() {
        let target = target_from_bidi_context(&context("ctx-2"));
        assert_eq!(target.kind, "page");
        assert_eq!(target.url, "https://example.com");

        let frame = frame_from_bidi_context(&context("ctx-2"));
        assert_eq!(frame.id, "ctx-2");
        assert!(frame.parent.is_none());
    }

    #[test]
    fn browser_maps_cdp_version() {
        let version = BrowserVersion {
            protocol_version: "1.3".to_string(),
            product: "Chrome/151.0.7922.138".to_string(),
            revision: "@hash".to_string(),
            user_agent: "Mozilla/5.0".to_string(),
            js_version: "15.1.206.17".to_string(),
        };
        let browser = browser_from_cdp_version(&version);
        assert_eq!(browser.engine, crate::runtime::model::Engine::Chromium);
        assert_eq!(browser.version, "Chrome/151.0.7922.138");
        assert_eq!(browser.protocol, "cdp");
    }

    #[test]
    fn browser_maps_bidi_status() {
        let status = BidiStatus {
            session_id: "session-1".to_string(),
            browser_name: "firefox".to_string(),
            browser_version: "153.0.4".to_string(),
            user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:153.0)".to_string(),
            contexts: vec![],
        };
        let browser = browser_from_bidi_status(&status);
        assert_eq!(browser.engine, crate::runtime::model::Engine::Gecko);
        assert_eq!(browser.version, "153.0.4");
        assert_eq!(browser.protocol, "bidi");
    }
}
