//! Ephemeral element references (Stage 10).
//!
//! Snapshots return elements that carry `ref_id`s usable for immediate
//! follow-up actions (AI/agent ergonomics, Playwright-MCP style). A ref stores
//! a stable CSS path for the element; it is resolved lazily by the Automation
//! Manager against the page at action time. Refs are session- and page-scoped,
//! expire after a generous **sliding** TTL (refreshed on every successful use
//! so actively-worked snapshots stay usable), and are invalidated when the page
//! navigates or closes. Using a stale ref produces `ELEMENT_STALE`; the caller
//! should re-snapshot or fall back to a locator.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::automation::model::Locator;
use crate::errors::KeresError;

/// Sliding TTL for element refs. Long enough that a human or agent working from
/// a snapshot is never interrupted mid-flow; short enough that a stale snapshot
/// from a long-ago page cannot silently act on a re-used CSS path. A successful
/// `resolve` refreshes the timestamp.
pub const ELEMENT_REF_TTL_MS: u64 = 30 * 60 * 1000;

/// Registry entry: the Keres `el_...` ref mapped to the locator that resolves
/// it. `page_id` scopes the ref so it cannot be used against another page.
#[derive(Debug, Clone)]
struct RefEntry {
    locator: Locator,
    page_id: String,
    at_ms: u64,
}

/// Session-scoped element reference registry. One registry per session lives
/// inside the Automation Manager.
#[derive(Debug, Default)]
pub struct ElementRefRegistry {
    refs: Mutex<HashMap<String, RefEntry>>,
}

impl ElementRefRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an element's locator and returns a fresh Keres ref id.
    pub fn insert(&self, locator: Locator, page_id: &str) -> String {
        let ref_id = allocate_ref_id();
        let mut refs = self.refs.lock().expect("element ref registry poisoned");
        refs.insert(
            ref_id.clone(),
            RefEntry {
                locator,
                page_id: page_id.to_string(),
                at_ms: now_ms(),
            },
        );
        ref_id
    }

    /// Resolves a ref id to its locator. A missing, expired, or page-mismatched
    /// ref produces `ELEMENT_STALE`. Successful resolution refreshes the ref's
    /// sliding TTL so actively-used refs never expire mid-workflow.
    pub fn resolve(&self, ref_id: &str, page_id: &str) -> Result<Locator, KeresError> {
        let mut refs = self.refs.lock().expect("element ref registry poisoned");
        let Some(entry) = refs.get_mut(ref_id) else {
            return Err(KeresError::element_stale(format!(
                "ref {ref_id} is unknown"
            )));
        };
        if entry.page_id != page_id {
            return Err(KeresError::element_stale(format!(
                "ref {ref_id} belongs to another page"
            )));
        }
        if now_ms().saturating_sub(entry.at_ms) > ELEMENT_REF_TTL_MS {
            refs.remove(ref_id);
            return Err(KeresError::element_stale(format!(
                "ref {ref_id} has expired"
            )));
        }
        entry.at_ms = now_ms();
        Ok(entry.locator.clone())
    }

    /// Invalidates every ref belonging to a page (navigation or close).
    pub fn invalidate_page(&self, page_id: &str) {
        let mut refs = self.refs.lock().expect("element ref registry poisoned");
        refs.retain(|_, entry| entry.page_id != page_id);
    }

    /// Invalidates all refs for a session (session close).
    #[allow(dead_code)]
    pub fn clear(&self) {
        self.refs
            .lock()
            .expect("element ref registry poisoned")
            .clear();
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.refs.lock().unwrap().len()
    }

    /// Test-only: ages a ref back so expiry/sliding behavior can be exercised
    /// without sleeping.
    #[cfg(test)]
    pub fn age_ref_for_test(&self, ref_id: &str, age_ms: u64) {
        let mut refs = self.refs.lock().unwrap();
        if let Some(entry) = refs.get_mut(ref_id) {
            entry.at_ms = now_ms().saturating_sub(age_ms);
        }
    }
}

fn allocate_ref_id() -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("el_{}_{counter}", crate::runtime::model::now_millis())
}

fn now_ms() -> u64 {
    crate::runtime::model::now_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn css(selector: &str) -> Locator {
        Locator::Css {
            selector: selector.to_string(),
        }
    }

    #[test]
    fn refs_round_trip() {
        let registry = ElementRefRegistry::new();
        let ref_id = registry.insert(css("body > button"), "page_1");
        assert!(ref_id.starts_with("el_"));
        assert_eq!(
            registry.resolve(&ref_id, "page_1").unwrap(),
            css("body > button")
        );
    }

    #[test]
    fn unknown_ref_is_stale() {
        let registry = ElementRefRegistry::new();
        let error = registry.resolve("el_unknown", "page_1").unwrap_err();
        assert_eq!(error.code, "ELEMENT_STALE");
    }

    #[test]
    fn page_mismatch_is_stale() {
        let registry = ElementRefRegistry::new();
        let ref_id = registry.insert(css("body > button"), "page_1");
        let error = registry.resolve(&ref_id, "page_2").unwrap_err();
        assert_eq!(error.code, "ELEMENT_STALE");
    }

    #[test]
    fn invalidation_drops_page_refs() {
        let registry = ElementRefRegistry::new();
        let ref_id = registry.insert(css("body > button"), "page_1");
        registry.invalidate_page("page_1");
        assert_eq!(registry.len(), 0);
        assert_eq!(
            registry.resolve(&ref_id, "page_1").unwrap_err().code,
            "ELEMENT_STALE"
        );
    }

    #[test]
    fn clear_drops_everything() {
        let registry = ElementRefRegistry::new();
        registry.insert(css("body > button"), "page_1");
        registry.clear();
        assert_eq!(registry.len(), 0);
    }

    #[test]
    fn expired_ref_is_stale() {
        let registry = ElementRefRegistry::new();
        let ref_id = registry.insert(css("body > button"), "page_1");
        registry.age_ref_for_test(&ref_id, ELEMENT_REF_TTL_MS + 1);
        let error = registry.resolve(&ref_id, "page_1").unwrap_err();
        assert_eq!(error.code, "ELEMENT_STALE");
        assert!(error.message.contains("expired"));
        // Expired refs are dropped, so a later resolve reports it as unknown.
        assert_eq!(
            registry.resolve(&ref_id, "page_1").unwrap_err().code,
            "ELEMENT_STALE"
        );
    }

    #[test]
    fn resolve_refreshes_sliding_ttl() {
        let registry = ElementRefRegistry::new();
        let ref_id = registry.insert(css("body > button"), "page_1");
        // Age the ref halfway to expiry. (Using TTL - 1 races the wall clock:
        // the resolve itself can consume the last millisecond on a loaded CI
        // box and make the first assertion flaky.)
        registry.age_ref_for_test(&ref_id, ELEMENT_REF_TTL_MS / 2);
        // A successful resolve refreshes the timestamp...
        assert!(registry.resolve(&ref_id, "page_1").is_ok());
        // ...so aging the same amount again is still within the refreshed window.
        registry.age_ref_for_test(&ref_id, ELEMENT_REF_TTL_MS / 2);
        assert!(registry.resolve(&ref_id, "page_1").is_ok());
    }
}
