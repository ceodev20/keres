//! Proxy credential storage (Stage 8).
//!
//! Credentials are never stored in profile configuration. Profiles hold only a
//! `credential_id`; the secret lives in the OS keyring (Windows Credential
//! Manager on Windows, Keychain on macOS, Secret Service on Linux) via the
//! `keyring` crate. A trait boundary keeps tests hermetic and CI-safe with an
//! in-memory fake.

use crate::errors::KeresError;

/// Service name used for every keyring entry. Stable across versions so users
/// do not lose credentials on upgrade.
pub const KEYRING_SERVICE: &str = "com.keres.browser";

/// How a credential is stored and retrieved. Implementations must never expose
/// secrets in error messages or logs.
pub trait CredentialStore: Send + Sync {
    /// Stores a credential under `id`. Overwrites an existing entry.
    fn set(&self, id: &str, username: &str, password: &str) -> Result<(), KeresError>;

    /// Retrieves `(username, password)` for `id`. `Ok(None)` when the
    /// credential does not exist.
    fn get(&self, id: &str) -> Result<Option<(String, String)>, KeresError>;

    /// Removes the credential under `id`. Idempotent when missing.
    fn delete(&self, id: &str) -> Result<(), KeresError>;
}

/// OS keyring-backed store using the `keyring` crate.
///
/// Each credential uses two keyring entries: the password under `id` and the
/// username under `{id}::username` (usernames are not secrets but must travel
/// with the credential). Both live in the stable `com.keres.browser` service.
pub struct KeyringCredentialStore;

fn username_key(id: &str) -> String {
    format!("{id}::username")
}

impl CredentialStore for KeyringCredentialStore {
    fn set(&self, id: &str, username: &str, password: &str) -> Result<(), KeresError> {
        keyring_entry(id)?
            .set_password(password)
            .map_err(KeresError::network_credential_store_failed)?;
        keyring_entry(&username_key(id))?
            .set_password(username)
            .map_err(KeresError::network_credential_store_failed)?;
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Option<(String, String)>, KeresError> {
        let password_entry = keyring_entry(id)?;
        let password = match password_entry.get_password() {
            Ok(password) => password,
            Err(keyring::Error::NoEntry) => return Ok(None),
            Err(error) => return Err(KeresError::network_credential_store_failed(error)),
        };
        let username = match keyring_entry(&username_key(id))?.get_password() {
            Ok(username) => username,
            Err(keyring::Error::NoEntry) => String::new(),
            Err(error) => return Err(KeresError::network_credential_store_failed(error)),
        };
        Ok(Some((username, password)))
    }

    fn delete(&self, id: &str) -> Result<(), KeresError> {
        let delete = |entry: Result<keyring::Entry, KeresError>| match entry {
            Ok(entry) => match entry.delete_credential() {
                Ok(()) => Ok(()),
                Err(keyring::Error::NoEntry) => Ok(()),
                Err(error) => Err(KeresError::network_credential_store_failed(error)),
            },
            Err(error) => Err(error),
        };
        delete(keyring_entry(id))?;
        delete(keyring_entry(&username_key(id)))?;
        Ok(())
    }
}

fn keyring_entry(id: &str) -> Result<keyring::Entry, KeresError> {
    keyring::Entry::new(KEYRING_SERVICE, id).map_err(KeresError::network_credential_store_failed)
}

/// Credential ids that belonged to removed subsystems. Startup cleanup keeps
/// stale secrets out of the OS keyring after a feature is removed.
pub const LEGACY_CREDENTIAL_IDS: &[&str] = &["koofr::account"];

/// Deletes legacy credentials left behind by removed features. Best-effort:
/// a missing entry is a no-op and an unavailable keyring must not block
/// startup.
pub fn purge_legacy_credentials(store: &dyn CredentialStore) {
    for id in LEGACY_CREDENTIAL_IDS {
        match store.get(id) {
            Ok(Some(_)) => match store.delete(id) {
                Ok(()) => log::info!("removed legacy credential {id}"),
                Err(error) => log::warn!("legacy credential cleanup failed for {id}: {error}"),
            },
            Ok(None) => {}
            Err(error) => log::debug!("legacy credential lookup skipped for {id}: {error}"),
        }
    }
}

/// In-memory credential store. Used by hermetic tests and by the cloud runner
/// for decrypted bundle secrets (memory only, never written to disk).
pub struct InMemoryCredentialStore {
    entries: std::sync::Mutex<std::collections::HashMap<String, (String, String)>>,
}

impl InMemoryCredentialStore {
    pub fn new() -> Self {
        Self {
            entries: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }
}

impl Default for InMemoryCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CredentialStore for InMemoryCredentialStore {
    fn set(&self, id: &str, username: &str, password: &str) -> Result<(), KeresError> {
        self.entries
            .lock()
            .expect("credential store lock poisoned")
            .insert(id.to_string(), (username.to_string(), password.to_string()));
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Option<(String, String)>, KeresError> {
        Ok(self
            .entries
            .lock()
            .expect("credential store lock poisoned")
            .get(id)
            .cloned())
    }

    fn delete(&self, id: &str) -> Result<(), KeresError> {
        self.entries
            .lock()
            .expect("credential store lock poisoned")
            .remove(id);
        Ok(())
    }
}

/// Reads from `primary` first, then `fallback`. The cloud runner puts
/// bundle-provided provider keys in front of the (usually unavailable) OS
/// keyring, so a scheduled run can answer with the user's configured AI.
pub struct LayeredCredentialStore {
    primary: std::sync::Arc<dyn CredentialStore>,
    fallback: std::sync::Arc<dyn CredentialStore>,
}

impl LayeredCredentialStore {
    pub fn new(
        primary: std::sync::Arc<dyn CredentialStore>,
        fallback: std::sync::Arc<dyn CredentialStore>,
    ) -> Self {
        Self { primary, fallback }
    }
}

impl CredentialStore for LayeredCredentialStore {
    fn set(&self, id: &str, username: &str, password: &str) -> Result<(), KeresError> {
        self.primary.set(id, username, password)
    }

    fn get(&self, id: &str) -> Result<Option<(String, String)>, KeresError> {
        match self.primary.get(id) {
            Ok(Some(value)) => Ok(Some(value)),
            Ok(None) => self.fallback.get(id),
            Err(_) => self.fallback.get(id),
        }
    }

    fn delete(&self, id: &str) -> Result<(), KeresError> {
        let primary = self.primary.delete(id);
        let fallback = self.fallback.delete(id);
        primary.and(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_store_round_trips() {
        let store = InMemoryCredentialStore::new();
        store.set("cred_1", "user", "secret").unwrap();
        assert_eq!(
            store.get("cred_1").unwrap(),
            Some(("user".to_string(), "secret".to_string()))
        );
    }

    #[test]
    fn in_memory_store_missing_is_none() {
        let store = InMemoryCredentialStore::new();
        assert_eq!(store.get("missing").unwrap(), None);
    }

    #[test]
    fn in_memory_store_overwrites() {
        let store = InMemoryCredentialStore::new();
        store.set("cred_1", "user", "one").unwrap();
        store.set("cred_1", "user", "two").unwrap();
        assert_eq!(store.get("cred_1").unwrap().unwrap().1, "two");
    }

    #[test]
    fn in_memory_store_delete_is_idempotent() {
        let store = InMemoryCredentialStore::new();
        store.set("cred_1", "user", "secret").unwrap();
        store.delete("cred_1").unwrap();
        store.delete("cred_1").unwrap();
        assert_eq!(store.get("cred_1").unwrap(), None);
    }

    #[test]
    fn legacy_credential_purge_removes_koofr_account() {
        let store = InMemoryCredentialStore::new();
        store
            .set("koofr::account", "user@example.com", "app-password")
            .unwrap();
        store.set("cred_keep", "user", "secret").unwrap();

        purge_legacy_credentials(&store);

        assert_eq!(store.get("koofr::account").unwrap(), None);
        assert_eq!(
            store.get("cred_keep").unwrap(),
            Some(("user".to_string(), "secret".to_string()))
        );
    }
}
