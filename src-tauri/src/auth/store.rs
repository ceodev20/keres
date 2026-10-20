//! Auth persistence (Stage 26).
//!
//! Layout under `<data>/auth/` (all JSON, atomic writes):
//! - `account.json` — signed-in account + active session (no secrets).
//! - `devices.json` — device registry including the stable local device id.
//! - `entitlement_cache.json` — sealed entitlement snapshot (payload + seal).
//! - `suspension.json` — operator suspension flag (ADR-041; absent = clear).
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

/// Anonymous install record (ADR-042). The id is generated once and never
/// rotated; `last_beat_ms` gates re-beats (10 minutes) so a restart storms
/// nothing and presence stays coarse. Old files carrying `last_beat_hour`
/// or the removed opt-out flag still parse (unknown fields are ignored).
#[derive(Debug, Clone)]
pub struct InstallDoc {
    pub install_id: String,
    pub last_beat_ms: u64,
}

/// Free-trial meter for integrations (ADR-039): calendar-month bucket plus
/// runs consumed. Absent file = never metered (pre-existing setups stay
/// grandfathered). Corrupt file = honest error, same convention as the
/// account files (delete it and the next run re-enrolls a fresh month).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrialDoc {
    pub schema_version: u32,
    pub month: String,
    pub used: u32,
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

    fn trial_path(&self) -> PathBuf {
        self.dir.join("trial.json")
    }

    fn suspension_path(&self) -> PathBuf {
        self.dir.join("suspension.json")
    }

    fn install_path(&self) -> PathBuf {
        self.dir.join("install.json")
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

    pub fn load_trial(&self) -> Result<Option<TrialDoc>, KeresError> {
        let file: Option<TrialDoc> = self.read_json(&self.trial_path())?;
        match file {
            None => Ok(None),
            Some(file) => {
                if file.schema_version != AUTH_SCHEMA_VERSION {
                    return Err(KeresError::storage(
                        "trial data uses an unsupported version; delete trial.json to re-enroll",
                    ));
                }
                Ok(Some(file))
            }
        }
    }

    pub fn save_trial(&self, doc: &TrialDoc) -> Result<(), KeresError> {
        self.write_json(&self.trial_path(), doc)
    }

    /// Operator suspension flag + user-facing notice + origin (ADR-041).
    /// Absent file = clear (pre-existing installs behave); corrupt file =
    /// honest error like the other files. Origin is `"account"`,
    /// `"install"`, or `""` (legacy account-origin flags).
    pub fn load_suspended(&self) -> Result<(bool, String, String), KeresError> {
        #[derive(Deserialize)]
        struct SuspensionFile {
            suspended: bool,
            #[serde(default)]
            message: String,
            #[serde(default)]
            origin: String,
        }
        let file: Option<SuspensionFile> = self.read_json(&self.suspension_path())?;
        Ok(file
            .map(|file| (file.suspended, file.message, file.origin))
            .unwrap_or((false, String::new(), String::new())))
    }

    pub fn save_suspended(
        &self,
        suspended: bool,
        message: &str,
        origin: &str,
    ) -> Result<(), KeresError> {
        #[derive(Serialize)]
        struct SuspensionFile {
            schema_version: u32,
            suspended: bool,
            message: String,
            origin: String,
        }
        self.write_json(
            &self.suspension_path(),
            &SuspensionFile {
                schema_version: AUTH_SCHEMA_VERSION,
                suspended,
                message: message.to_string(),
                origin: origin.to_string(),
            },
        )
    }

    /// Anonymous install record (ADR-042): stable random id + last
    /// heartbeat hour. Created once, never rotated — the id is the
    /// install's identity and rotating it would fork its history.
    /// Reporting is always on (owner decision): there is no opt-out flag.
    /// Old files carrying one still parse (serde ignores it).
    pub fn load_install(&self) -> Result<InstallDoc, KeresError> {
        #[derive(Deserialize)]
        struct InstallFile {
            #[allow(dead_code)]
            schema_version: u32,
            install_id: String,
            #[serde(default)]
            last_beat_ms: u64,
        }
        let file: Option<InstallFile> = self.read_json(&self.install_path())?;
        match file {
            Some(file) if !file.install_id.trim().is_empty() => Ok(InstallDoc {
                install_id: file.install_id,
                last_beat_ms: file.last_beat_ms,
            }),
            _ => {
                let doc = InstallDoc {
                    install_id: format!("install_{}", crate::mcp::auth::generate_token()),
                    last_beat_ms: 0,
                };
                self.save_install(&doc)?;
                Ok(doc)
            }
        }
    }

    pub fn save_install(&self, doc: &InstallDoc) -> Result<(), KeresError> {
        #[derive(Serialize)]
        struct InstallFile {
            schema_version: u32,
            install_id: String,
            last_beat_ms: u64,
        }
        self.write_json(
            &self.install_path(),
            &InstallFile {
                schema_version: AUTH_SCHEMA_VERSION,
                install_id: doc.install_id.clone(),
                last_beat_ms: doc.last_beat_ms,
            },
        )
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
            clients_seen: vec!["desktop".to_string()],
            pending: false,
            last_country: String::new(),
        };
        store
            .save_devices("dev_1", std::slice::from_ref(&device))
            .unwrap();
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
