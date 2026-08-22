//! Test helpers shared by engine test modules.

use std::ffi::OsString;
use std::sync::{Mutex, MutexGuard};

/// Serializes process-global environment mutations across tests.
///
/// `std::env` state is process-global, so parallel tests that override the same
/// engine path variable can race: one test's guard restoring its previous value
/// can leave another test's override momentarily missing. On machines with a
/// system browser installed, that lets resolution fall through to system
/// discovery and breaks hermetic "force failure" tests. Holding the lock for
/// the guard's whole lifetime makes each override atomic with respect to all
/// other overrides. The lock is reentrant within a thread so a single test can
/// hold several guards at once.
static ENV_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    /// Whether this thread already holds `ENV_LOCK`.
    static ENV_HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn acquire_env_lock() -> Option<MutexGuard<'static, ()>> {
    ENV_HELD.with(|held| {
        if held.get() {
            return None;
        }
        let guard = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        held.set(true);
        Some(guard)
    })
}

/// Restores an environment variable when dropped so tests that force an engine
/// path override to a bogus value do not leak that setting into other tests
/// (which may run in parallel).
pub struct EnvGuard {
    key: &'static str,
    previous: Option<OsString>,
    lock: Option<MutexGuard<'static, ()>>,
}

impl EnvGuard {
    /// Forces `key` to `value` for the duration of the guard. The global lock
    /// is held until the outermost guard drops, so the override cannot be
    /// disturbed by another test's guard.
    pub fn set(key: &'static str, value: &str) -> Self {
        let lock = acquire_env_lock();
        let previous = std::env::var_os(key);
        std::env::set_var(key, value);
        Self {
            key,
            previous,
            lock,
        }
    }

    /// Removes `key` for the duration of the guard (same locking discipline).
    pub fn remove(key: &'static str) -> Self {
        let lock = acquire_env_lock();
        let previous = std::env::var_os(key);
        std::env::remove_var(key);
        Self {
            key,
            previous,
            lock,
        }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match &self.previous {
            Some(value) => std::env::set_var(self.key, value),
            None => std::env::remove_var(self.key),
        }
        if self.lock.is_some() {
            ENV_HELD.with(|held| held.set(false));
        }
    }
}
