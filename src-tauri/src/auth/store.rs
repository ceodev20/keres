//! Auth persistence (Stage 26).
//!
//! Layout under `<data>/auth/` (all JSON, atomic writes):
//! - `account.json` — signed-in account + active session (no secrets).
//! - `devices.json` — device registry including the stable local device id.
//! - `entitlement_cache.json` — sealed entitlement snapshot (payload + seal).
//!
//! Refresh tokens and the seal key live only in the OS keyring. Corrupt
//! files are reported, never silently rewritten (profile-data convention).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::model::{AuthSession, Device, Entitlement, KeresAccount, AUTH_SCHEMA_VERSION};
use crate::errors::KeresError;
use crate::storage::atomic_write;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AccountFile {
    schema_version: u32,
    account: KeresAccount,
    session: AuthSession,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DevicesFile {
    schema_version: u32,
    local_device_id: String,
    devices: Vec<Device>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SealedEntitlement {
    pub payload: Entitlement,
    pub seal: String,
}

pub struct AuthStore {
    dir: PathBuf,
}

impl AuthStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn account_path(&self) -> PathBuf {
        self.dir.join("account.json")
    }

    fn devices_path(&self) -> PathBuf {
        self.dir.join("devices.json")
    }

    fn entitlement_path(&self) -> PathBuf {
        self.dir.join("entitlement_cache.json")
    }

    fn read_json<T: serde::de::DeserializeOwned>(
        &self,
        path: &std::path::Path,
    ) -> Result<Option<T>, KeresError> {
        if !path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read(path).map_err(|error| {
            KeresError::storage("unable to read account data").with_context(error.to_string())
        })?;
        serde_json::from_slice(&raw).map(Some).map_err(|error| {
            KeresError::storage("account data is not valid; sign in again to repair it")
                .with_context(error.to_string())
        })
    }

    fn write_json<T: Serialize>(
        &self,
        path: &std::path::Path,
        value: &T,
    ) -> Result<(), KeresError> {
        let raw = serde_json::to_vec_pretty(value).map_err(|error| {
            KeresError::storage("unable to encode account data").with_context(error.to_string())
        })?;
        atomic_write(path, &raw)
    }

    pub fn load_account(&self) -> Result<Option<(KeresAccount, AuthSession)>, KeresError> {
        let file: Option<AccountFile> = self.read_json(&self.account_path())?;
        match file {
            None => Ok(None),
            Some(file) => {
                if file.schema_version != AUTH_SCHEMA_VERSION {
                    return Err(KeresError::storage(
                        "account data uses an unsupported version; sign in again to repair it",
                    ));
                }
                Ok(Some((file.account, file.session)))
            }
        }
    }

    pub fn save_account(
        &self,
        account: &KeresAccount,
        session: &AuthSession,
    ) -> Result<(), KeresError> {
        self.write_json(
            &self.account_path(),
            &AccountFile {
                schema_version: AUTH_SCHEMA_VERSION,
                account: account.clone(),
                session: session.clone(),
            },
        )
    }

    pub fn clear_account(&self) -> Result<(), KeresError> {
        let path = self.account_path();
        if path.exists() {
            std::fs::remove_file(&path).map_err(|error| {
                KeresError::storage("unable to clear account data").with_context(error.to_string())
            })?;
        }
        Ok(())
    }

    pub fn load_devices(&self) -> Result<Option<(String, Vec<Device>)>, KeresError> {
        let file: Option<DevicesFile> = self.read_json(&self.devices_path())?;
        match file {
            None => Ok(None),
            Some(file) => {
                if file.schema_version != AUTH_SCHEMA_VERSION {
                    return Err(KeresError::storage(
                        "device data uses an unsupported version; sign in again to repair it",
                    ));
                }
                Ok(Some((file.local_device_id, file.devices)))
            }
        }
    }

    pub fn save_devices(
        &self,
        local_device_id: &str,
        devices: &[Device],
    ) -> Result<(), KeresError> {
        self.write_json(
            &self.devices_path(),
            &DevicesFile {
                schema_version: AUTH_SCHEMA_VERSION,
                local_device_id: local_device_id.to_string(),
                devices: devices.to_vec(),
            },
        )
    }

    pub fn load_sealed_entitlement(&self) -> Result<Option<SealedEntitlement>, KeresError> {
        self.read_json(&self.entitlement_path())
    }

    pub fn save_sealed_entitlement(&self, sealed: &SealedEntitlement) -> Result<(), KeresError> {
        self.write_json(&self.entitlement_path(), sealed)
    }

    /// Full reset for account-data repair flows (corrupt/tampered cache).
    /// Not wired to any command in Stage 26; sign-out covers the normal path.
    #[allow(dead_code)]
    pub fn clear_all(&self) -> Result<(), KeresError> {
        self.clear_account()?;
        for file in [self.devices_path(), self.entitlement_path()] {
            if file.exists() {
                std::fs::remove_file(&file).map_err(|error| {
                    KeresError::storage("unable to clear account data")
                        .with_context(error.to_string())
                })?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::model::{Plan, PLAN_VERSION};

    fn store() -> (tempfile::TempDir, AuthStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = AuthStore::new(dir.path().to_path_buf());
        (dir, store)
    }

    fn account(now: u64) -> (KeresAccount, AuthSession) {
        (
            KeresAccount {
                id: "acct_1".to_string(),
                display_label: "Test User".to_string(),
                created_at_ms: now,
            },
            AuthSession {
                session_id: "sess_1".to_string(),
                account_id: "acct_1".to_string(),
                device_id: "dev_1".to_string(),
                created_at_ms: now,
                access_expires_at_ms: now + 3_600_000,
                refresh_expires_at_ms: now + 30 * 24 * 3_600_000,
                last_activity_ms: now,
                revoked: false,
            },
        )
    }

    #[test]
    fn account_round_trips() {
        let (_tmp, store) = store();
        assert!(store.load_account().unwrap().is_none());
        let (account, session) = account(1_000);
        store.save_account(&account, &session).unwrap();
        assert_eq!(store.load_account().unwrap().unwrap().0, account);
    }

    #[test]
    fn devices_round_trip() {
        let (_tmp, store) = store();
        let device = Device {
            device_id: "dev_1".to_string(),
            name: "Laptop".to_string(),
            platform: "windows".to_string(),
            registered_at_ms: 1_000,
            last_seen_ms: 1_000,
            revoked: false,
        };
        store.save_devices("dev_1", &[device.clone()]).unwrap();
        let (local, devices) = store.load_devices().unwrap().unwrap();
        assert_eq!(local, "dev_1");
        assert_eq!(devices, vec![device]);
    }

    #[test]
    fn sealed_entitlement_round_trips() {
        let (_tmp, store) = store();
        let sealed = SealedEntitlement {
            payload: Entitlement {
                plan: Plan::Free,
                plan_version: PLAN_VERSION,
                profile_cap: Some(5),
                sync_enabled: false,
                cli_enabled: false,
                cloud_enabled: false,
                cached_at_ms: 1_000,
                valid_until_ms: 2_000,
                stale: false,
            },
            seal: "abc".to_string(),
        };
        store.save_sealed_entitlement(&sealed).unwrap();
        assert_eq!(
            store.load_sealed_entitlement().unwrap().unwrap().seal,
            "abc"
        );
    }

    #[test]
    fn corrupt_account_file_is_an_honest_error() {
        let (tmp, store) = store();
        std::fs::write(tmp.path().join("account.json"), b"{oops").unwrap();
        let error = store.load_account().unwrap_err();
        assert_eq!(error.code, "STORAGE_ERROR");
    }

    #[test]
    fn clear_all_removes_everything() {
        let (_tmp, store) = store();
        let (account, session) = account(1_000);
        store.save_account(&account, &session).unwrap();
        store.clear_all().unwrap();
        assert!(store.load_account().unwrap().is_none());
        assert!(store.load_sealed_entitlement().unwrap().is_none());
    }
}
