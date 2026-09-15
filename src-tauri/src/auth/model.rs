//! Keres account data model (Stage 26 — Authentication & Licensing).
//!
//! Local-first boundary (STAGES.md v3.0, ADR-031):
//! - The account/session/device/entitlement records below are **Keres
//!   service data**: identity, device registration, subscription state.
//! - They are never workspace data: no profiles, tasks, memory, cookies,
//!   credentials, or files live here or travel to the backend.
//! - Everything serializes camelCase for the IPC boundary. Secrets (refresh
//!   tokens, seal keys) never serialize — they live only in the OS keyring.

use serde::{Deserialize, Serialize};

/// Free profiles before Pro is required (ADR-031 D4, `opencode_input.txt`).
pub const FREE_PROFILE_CAP: usize = 5;
/// Maximum registered devices per account (ADR-031 D4).
pub const MAX_DEVICES: usize = 5;
/// Offline entitlement grace window: 30 days (user-chosen default).
pub const GRACE_PERIOD_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// After 7 days without revalidation the cache is flagged stale (warning,
/// still valid until the grace window ends).
pub const STALE_AFTER_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// Schema version for persisted auth files. Bumped only additively.
pub const AUTH_SCHEMA_VERSION: u32 = 1;
/// Current entitlement plan schema. A future Team tier is additive.
pub const PLAN_VERSION: u32 = 1;

/// Billing plan. Only Free/Pro exist in Stage 26 (ADR-031 D4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Plan {
    Free,
    Pro,
}

impl Plan {
    pub fn as_str(&self) -> &'static str {
        match self {
            Plan::Free => "free",
            Plan::Pro => "pro",
        }
    }
}

/// A Keres account identity. Display label only — never a credential, never
/// a profile/website identity (AUTHENTICATION_ARCHITECTURE.md §22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeresAccount {
    pub id: String,
    pub display_label: String,
    pub created_at_ms: u64,
}

/// One signed-in session on one device. Short-lived access, longer-lived
/// refresh held in the keyring (never serialized here).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthSession {
    pub session_id: String,
    pub account_id: String,
    pub device_id: String,
    pub created_at_ms: u64,
    pub access_expires_at_ms: u64,
    pub refresh_expires_at_ms: u64,
    pub last_activity_ms: u64,
    pub revoked: bool,
}

impl AuthSession {
    /// Short-lived access window. Unenforced locally in Stage 26 (the mock
    /// issues no access tokens); Stage 27 validates it against Supabase JWTs.
    #[allow(dead_code)]
    pub fn is_access_valid(&self, now_ms: u64) -> bool {
        !self.revoked && now_ms < self.access_expires_at_ms
    }

    pub fn is_refresh_valid(&self, now_ms: u64) -> bool {
        !self.revoked && now_ms < self.refresh_expires_at_ms
    }
}

/// A registered device. Revoking one device never revokes the account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub registered_at_ms: u64,
    pub last_seen_ms: u64,
    pub revoked: bool,
}

/// The cached entitlement snapshot. `valid_until_ms` bounds the 30-day
/// offline grace; `stale` is a UX hint, not a denial.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entitlement {
    pub plan: Plan,
    pub plan_version: u32,
    pub profile_cap: Option<usize>,
    pub sync_enabled: bool,
    pub cli_enabled: bool,
    pub cloud_enabled: bool,
    pub cached_at_ms: u64,
    pub valid_until_ms: u64,
    pub stale: bool,
}

impl Entitlement {
    pub fn free(now_ms: u64) -> Self {
        Self {
            plan: Plan::Free,
            plan_version: PLAN_VERSION,
            profile_cap: Some(FREE_PROFILE_CAP),
            sync_enabled: false,
            cli_enabled: false,
            cloud_enabled: false,
            cached_at_ms: now_ms,
            valid_until_ms: now_ms.saturating_add(GRACE_PERIOD_MS),
            stale: false,
        }
    }

    pub fn is_pro(&self) -> bool {
        self.plan == Plan::Pro
    }
}

/// Premium-gated feature keys. Availability (does the build implement it
/// yet?) is separate from entitlement (does the account allow it?).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    UnlimitedProfiles,
    Sync,
    Cli,
    Cloud,
}

impl Feature {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "profiles.unlimited" => Some(Feature::UnlimitedProfiles),
            "sync" => Some(Feature::Sync),
            "cli" => Some(Feature::Cli),
            "cloud" => Some(Feature::Cloud),
            _ => None,
        }
    }

    /// Plain-language name for upgrade prompts (AGENTS.md §39).
    pub fn display_name(&self) -> &'static str {
        match self {
            Feature::UnlimitedProfiles => "unlimited profiles",
            Feature::Sync => "sync across devices",
            Feature::Cli => "CLI access",
            Feature::Cloud => "cloud execution",
        }
    }

    /// Features the current build actually implements. Sync/CLI/cloud are
    /// entitlement-flagged in Stage 26 but arrive in Stages 28/29/31. The
    /// UI layers "coming soon" copy on top; kept public for those stages.
    #[allow(dead_code)]
    pub fn implemented_in_this_build(&self) -> bool {
        matches!(self, Feature::UnlimitedProfiles)
    }
}

/// Sign-in handoff for the browser-link + poll flow (Stage 25 precedent: no
/// local OAuth callback server).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInLink {
    pub link_id: String,
    pub url: String,
    pub expires_at_ms: u64,
}

/// IPC-safe account status. Contains no tokens, no email, no ids beyond the
/// display label and counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatusDto {
    pub signed_in: bool,
    pub display_label: Option<String>,
    pub plan: String,
    pub stale: bool,
    pub device_count: usize,
    pub profile_cap: Option<usize>,
    pub sync_available: bool,
    pub cli_available: bool,
}

/// IPC-safe device row. No secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDto {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub revoked: bool,
    pub last_seen_ms: u64,
    pub is_this_device: bool,
}

impl From<Device> for DeviceDto {
    fn from(device: Device) -> Self {
        Self {
            device_id: device.device_id,
            name: device.name,
            platform: device.platform,
            revoked: device.revoked,
            last_seen_ms: device.last_seen_ms,
            is_this_device: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_entitlement_carries_cap_and_no_premium_flags() {
        let entitlement = Entitlement::free(1_000);
        assert_eq!(entitlement.plan, Plan::Free);
        assert_eq!(entitlement.profile_cap, Some(FREE_PROFILE_CAP));
        assert!(!entitlement.sync_enabled);
        assert!(!entitlement.cli_enabled);
        assert!(!entitlement.cloud_enabled);
        assert_eq!(entitlement.valid_until_ms, 1_000 + GRACE_PERIOD_MS);
    }

    #[test]
    fn session_validity_windows() {
        let session = AuthSession {
            session_id: "s".to_string(),
            account_id: "a".to_string(),
            device_id: "d".to_string(),
            created_at_ms: 1_000,
            access_expires_at_ms: 2_000,
            refresh_expires_at_ms: 3_000,
            last_activity_ms: 1_000,
            revoked: false,
        };
        assert!(session.is_access_valid(1_500));
        assert!(!session.is_access_valid(2_000));
        assert!(session.is_refresh_valid(2_500));
        assert!(!session.is_refresh_valid(3_000));
        let revoked = AuthSession {
            revoked: true,
            ..session
        };
        assert!(!revoked.is_access_valid(1_500));
    }

    #[test]
    fn feature_keys_resolve_and_name_plainly() {
        assert_eq!(
            Feature::from_key("profiles.unlimited"),
            Some(Feature::UnlimitedProfiles)
        );
        assert_eq!(Feature::from_key("nope"), None);
        assert_eq!(
            Feature::UnlimitedProfiles.display_name(),
            "unlimited profiles"
        );
        assert!(Feature::UnlimitedProfiles.implemented_in_this_build());
        assert!(!Feature::Sync.implemented_in_this_build());
    }

    #[test]
    fn status_dto_serializes_camel_case_without_secrets() {
        let dto = AuthStatusDto {
            signed_in: false,
            display_label: None,
            plan: "free".to_string(),
            stale: false,
            device_count: 0,
            profile_cap: Some(5),
            sync_available: false,
            cli_available: false,
        };
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["signedIn"], false);
        assert_eq!(json["profileCap"], 5);
        assert!(json.get("refreshToken").is_none());
        assert!(json.get("email").is_none());
    }
}
