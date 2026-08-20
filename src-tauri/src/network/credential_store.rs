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

/// In-memory fake for tests and environments without a keyring. Never used in
/// production: production always wires the OS keyring.
#[cfg(test)]
pub struct InMemoryCredentialStore {
    entries: std::sync::Mutex<std::collections::HashMap<String, (String, String)>>,
}

#[cfg(test)]
impl InMemoryCredentialStore {
    pub fn new() -> Self {
        Self {
            entries: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }
}

#[cfg(test)]
impl Default for InMemoryCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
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
}
