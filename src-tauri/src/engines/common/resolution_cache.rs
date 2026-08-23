//! Engine executable resolution cache (Stage 15).
//!
//! Launches previously re-ran full executable discovery (registry reads,
//! managed-layout scans, and sometimes a version probe) on every start. The
//! cache memoizes the resolved [`ResolvedExecutable`] per provider instance:
//!
//! - `managed` and `env` sources are valid until explicitly invalidated
//!   (`engine_install` invalidates on completion),
//! - `system` sources carry a short TTL so an out-of-band browser upgrade is
//!   still noticed within a minute.
//!
//! Instances register themselves in a process-global weak-handle list so
//! invalidation can reach every provider without extending the engine-neutral
//! `RuntimeProvider` trait. This is infrastructure caching, not global mutable
//! configuration state (AGENTS.md §35): nothing consults the cache to make
//! behavioral decisions.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::engines::ResolvedExecutable;
use crate::errors::KeresError;
use crate::runtime::model::Engine;

/// How long a system-discovered resolution stays trusted.
const SYSTEM_SOURCE_TTL: Duration = Duration::from_secs(60);

struct CacheEntry {
    resolved: ResolvedExecutable,
    cached_at: Instant,
}

fn handles() -> &'static Mutex<HashMap<usize, Weak<ResolutionCache>>> {
    static HANDLES: OnceLock<Mutex<HashMap<usize, Weak<ResolutionCache>>>> = OnceLock::new();
    HANDLES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// One provider's resolution cache. Construct through [`ResolutionCache::new`]
/// so the instance participates in engine-wide invalidation.
pub struct ResolutionCache {
    engine: Engine,
    entry: Mutex<Option<CacheEntry>>,
}

impl ResolutionCache {
    /// Creates and registers a cache for one engine.
    pub fn new(engine: Engine) -> std::sync::Arc<Self> {
        let cache = std::sync::Arc::new(Self {
            engine,
            entry: Mutex::new(None),
        });
        let mut registry = handles()
            .lock()
            .expect("resolution cache registry poisoned");
        registry.insert(
            std::ptr::from_ref(cache.as_ref()) as usize,
            std::sync::Arc::downgrade(&cache),
        );
        cache
    }

    /// Returns the cached resolution when it is still trustworthy; resolves,
    /// caches, and returns otherwise. The closure runs at most once per miss.
    pub fn get_or_resolve(
        &self,
        resolve: impl FnOnce() -> Result<ResolvedExecutable, KeresError>,
    ) -> Result<ResolvedExecutable, KeresError> {
        if let Some(hit) = self.valid_entry() {
            return Ok(hit);
        }
        let resolved = resolve()?;
        *self.entry.lock().expect("resolution entry lock poisoned") = Some(CacheEntry {
            resolved: resolved.clone(),
            cached_at: Instant::now(),
        });
        Ok(resolved)
    }

    fn valid_entry(&self) -> Option<ResolvedExecutable> {
        let mut guard = self.entry.lock().expect("resolution entry lock poisoned");
        match guard.as_mut() {
            None => None,
            Some(entry) => {
                let expired = entry.resolved.source == crate::engines::RuntimeSource::System
                    && entry.cached_at.elapsed() > SYSTEM_SOURCE_TTL;
                if expired {
                    *guard = None;
                    None
                } else {
                    Some(entry.resolved.clone())
                }
            }
        }
    }

    /// Drops this instance's cached resolution.
    pub fn invalidate(&self) {
        *self.entry.lock().expect("resolution entry lock poisoned") = None;
    }

    /// Invalidates every live cache registered for `engine` (used by
    /// `engine_install` after a successful managed install).
    pub fn invalidate_engine(engine: Engine) {
        let mut registry = handles()
            .lock()
            .expect("resolution cache registry poisoned");
        registry.retain(|_, weak| {
            match weak.upgrade() {
                Some(cache) => {
                    if cache.engine == engine {
                        cache.invalidate();
                    }
                    true
                }
                // The provider is gone; drop the dead handle.
                None => false,
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn resolved(version: &str) -> ResolvedExecutable {
        ResolvedExecutable {
            path: PathBuf::from(format!("C:/browsers/{version}.exe")),
            version: version.to_string(),
            source: crate::engines::RuntimeSource::Managed,
        }
    }

    #[test]
    fn resolution_is_cached_across_calls() {
        let cache = ResolutionCache::new(Engine::Chromium);
        let first = cache.get_or_resolve(|| Ok(resolved("151"))).unwrap();
        // The second call must not run the resolver: it would fail here.
        let second = cache
            .get_or_resolve(|| Err(KeresError::internal("must not run")))
            .unwrap();
        assert_eq!(first.version, "151");
        assert_eq!(second.version, "151");
    }

    #[test]
    fn invalidate_forces_a_fresh_resolution() {
        let cache = ResolutionCache::new(Engine::Gecko);
        cache.get_or_resolve(|| Ok(resolved("154"))).unwrap();
        cache.invalidate();
        let fresh = cache.get_or_resolve(|| Ok(resolved("155"))).unwrap();
        assert_eq!(fresh.version, "155");
    }

    #[test]
    fn invalidate_engine_reaches_registered_instances_only_for_that_engine() {
        let chromium = ResolutionCache::new(Engine::Chromium);
        let gecko = ResolutionCache::new(Engine::Gecko);
        chromium.get_or_resolve(|| Ok(resolved("a"))).unwrap();
        gecko.get_or_resolve(|| Ok(resolved("b"))).unwrap();
        ResolutionCache::invalidate_engine(Engine::Chromium);
        // Chromium must resolve again (closure runs), Gecko must still hit.
        chromium
            .get_or_resolve(|| Err(KeresError::internal("must re-resolve")))
            .unwrap_err();
        let gecko_hit = gecko
            .get_or_resolve(|| Err(KeresError::internal("must not run")))
            .unwrap();
        assert_eq!(gecko_hit.version, "b");
    }

    #[test]
    fn resolver_errors_are_not_cached() {
        let cache = ResolutionCache::new(Engine::Camoufox);
        assert!(cache
            .get_or_resolve(|| Err(KeresError::engine_startup_failed("missing")))
            .is_err());
        // A later successful resolution works and is then cached.
        cache.get_or_resolve(|| Ok(resolved("152"))).unwrap();
        let hit = cache
            .get_or_resolve(|| Err(KeresError::internal("must not run")))
            .unwrap();
        assert_eq!(hit.version, "152");
    }

    #[test]
    fn system_source_entries_expire_after_ttl() {
        let cache = ResolutionCache::new(Engine::Chromium);
        cache
            .get_or_resolve(|| {
                Ok(ResolvedExecutable {
                    path: PathBuf::from("C:/Program Files/chrome.exe"),
                    version: "system".to_string(),
                    source: crate::engines::RuntimeSource::System,
                })
            })
            .unwrap();
        // Force expiry by backdating the cache timestamp.
        {
            let mut guard = cache.entry.lock().unwrap();
            if let Some(entry) = guard.as_mut() {
                entry.cached_at = Instant::now() - SYSTEM_SOURCE_TTL - Duration::from_secs(1);
            }
        }
        assert!(cache
            .get_or_resolve(|| Err(KeresError::internal("expired entries must re-resolve")))
            .is_err());
    }
}
