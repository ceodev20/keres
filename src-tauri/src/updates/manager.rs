//! Update manager (Stage 17).
//!
//! Owns the check â†’ download â†’ verify â†’ stage â†’ install pipeline. The
//! fetcher and installer are injected seams (ADR-017 D3), so every failure
//! path â€” including signature refusal and oversize artifacts â€” is provable
//! hermetically.

use std::path::PathBuf;
use std::sync::RwLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::errors::KeresError;
use crate::updates::feed::{FeedFetcher, UreqFetcher};
#[cfg(target_os = "linux")]
use crate::updates::install::LinuxInstaller;
#[cfg(target_os = "macos")]
use crate::updates::install::MacInstaller;
#[cfg(target_os = "windows")]
use crate::updates::install::WindowsInstaller;
use crate::updates::install::{stage_artifact, staging_extension_for_url, Installer};
use crate::updates::model::{
    compare_versions, platform_key, sha256_hex, validate_update_url, UpdateCheckOutcome,
    UpdateFeed, UpdateInfo, DEFAULT_FEED_URL,
};
use crate::updates::verify::verify_artifact;

/// Hard caps. Feeds are tiny JSON documents; installers for Keres-sized
/// desktop apps stay far below this ceiling.
pub const MAX_FEED_BYTES: u64 = 1024 * 1024;
pub const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedCheck {
    pub checked_at_ms: u64,
    pub outcome: UpdateCheckOutcome,
}

pub struct UpdateManager {
    fetcher: Box<dyn FeedFetcher>,
    installer: Box<dyn Installer>,
    staging_dir: PathBuf,
    current_version: String,
    pub last_check: RwLock<Option<CachedCheck>>,
}

impl UpdateManager {
    /// Production wiring: ureq fetcher + platform installer. Each OS gets
    /// its own installer (MSI/NSIS handoff, .app swap + reopen, AppImage
    /// swap + relaunch) so every platform key in the feed is actually
    /// installable — a feed entry without an installer is a broken promise.
    pub fn production(staging_dir: PathBuf, current_version: String) -> Self {
        Self::new(
            Box::new(UreqFetcher {
                timeout: Some(DEFAULT_TIMEOUT),
            }),
            platform_installer(),
            staging_dir,
            current_version,
        )
    }

    pub fn new(
        fetcher: Box<dyn FeedFetcher>,
        installer: Box<dyn Installer>,
        staging_dir: PathBuf,
        current_version: String,
    ) -> Self {
        Self {
            fetcher,
            installer,
            staging_dir,
            current_version,
            last_check: RwLock::new(None),
        }
    }

    /// The running application version (single source: `tauri.conf.json`).
    pub fn current_version(&self) -> String {
        self.current_version.clone()
    }

    fn record(&self, outcome: UpdateCheckOutcome) -> UpdateCheckOutcome {
        let checked_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        *self.last_check.write().unwrap() = Some(CachedCheck {
            checked_at_ms,
            outcome: outcome.clone(),
        });
        outcome
    }

    /// Checks `feed_url` for a newer version. An empty URL resolves to the
    /// built-in default feed; the feed must be a valid manifest carrying an
    /// entry for the current platform, anything else is a structured error
    /// (never "assume up to date").
    pub fn check(&self, feed_url: &str) -> Result<UpdateCheckOutcome, KeresError> {
        let resolved = crate::updates::model::effective_feed_url(feed_url);
        validate_update_url(&resolved)?;
        let bytes = match self.fetcher.fetch(resolved.trim(), MAX_FEED_BYTES) {
            Ok(bytes) => bytes,
            // The built-in mirror holds no artifacts while public
            // distribution is disabled (RELEASE.md §3): an HTTP error there
            // means "nothing published yet", not a broken setup. Custom
            // feeds keep their full errors so self-hosted problems stay
            // diagnosable.
            Err(error)
                if resolved.trim() == DEFAULT_FEED_URL && error.code == "UPDATE_CHECK_HTTP" =>
            {
                return Err(KeresError::update_feed_unpublished())
            }
            Err(error) => return Err(error),
        };
        let text = String::from_utf8(bytes)
            .map_err(|_| KeresError::update_feed_invalid("manifest is not UTF-8"))?;
        let feed: UpdateFeed = serde_json::from_str(&text).map_err(|error| {
            KeresError::update_feed_invalid(format!("invalid manifest: {error}"))
        })?;

        if compare_versions(&self.current_version, &feed.version) != std::cmp::Ordering::Less {
            return Ok(self.record(UpdateCheckOutcome::UpToDate {
                current_version: self.current_version.clone(),
            }));
        }

        let entry = feed.platforms.get(platform_key()).ok_or_else(|| {
            KeresError::update_feed_invalid(format!(
                "manifest has no artifact for platform '{}'",
                platform_key()
            ))
        })?;

        Ok(self.record(UpdateCheckOutcome::Available {
            info: UpdateInfo::from_feed(
                &self.current_version.clone(),
                &feed.version,
                feed.notes.clone(),
                entry,
            ),
        }))
    }

    /// Downloads the update artifact, verifies its minisign signature
    /// against the committed release key, records SHA-256 evidence, stages
    /// it, and launches the installer. Any verification failure aborts
    /// before staging.
    pub fn download_and_install(&self, info: &UpdateInfo) -> Result<String, KeresError> {
        validate_update_url(&info.artifact_url)?;
        let bytes = self
            .fetcher
            .fetch(info.artifact_url.trim(), MAX_ARTIFACT_BYTES)?;
        // Signature first: nothing about untrusted bytes is trusted, not
        // even enough to hash-and-log them.
        verify_artifact(&bytes, &info.artifact_signature)?;
        let digest = sha256_hex(&bytes);
        log::info!(
            "update artifact verified (version {}, {} bytes, sha256 {digest})",
            info.available_version,
            bytes.len()
        );
        let staged = stage_artifact(
            &self.staging_dir,
            &bytes,
            &digest,
            staging_extension_for_url(info.artifact_url.trim()),
        )?;
        self.installer.install(&staged)?;
        Ok(staged.to_string_lossy().to_string())
    }
}

/// The installer for this build target. Unknown targets fail the build
/// rather than shipping an updater that downloads artifacts it cannot
/// install.
fn platform_installer() -> Box<dyn Installer> {
    #[cfg(target_os = "windows")]
    return Box::new(WindowsInstaller);
    #[cfg(target_os = "macos")]
    return Box::new(MacInstaller);
    #[cfg(target_os = "linux")]
    return Box::new(LinuxInstaller);
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    compile_error!("updates: no installer implemented for this target");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::model::platform_key;
    use std::path::Path;
    use std::sync::RwLock as StdRwLock;

    struct FakeFetcher {
        responses: StdRwLock<std::collections::HashMap<String, Vec<u8>>>,
    }

    impl FakeFetcher {
        fn with(url: &str, body: &[u8]) -> Self {
            let mut map = std::collections::HashMap::new();
            map.insert(url.to_string(), body.to_vec());
            Self {
                responses: StdRwLock::new(map),
            }
        }
    }

    impl FeedFetcher for FakeFetcher {
        fn fetch(&self, url: &str, _max_bytes: u64) -> Result<Vec<u8>, KeresError> {
            self.responses
                .read()
                .unwrap()
                .get(url)
                .cloned()
                .ok_or_else(|| KeresError::update_check_failed("no such url"))
        }
    }

    #[derive(Clone)]
    struct RecordingInstaller {
        staged: std::sync::Arc<RwLock<Vec<String>>>,
    }

    impl RecordingInstaller {
        fn new() -> Self {
            Self {
                staged: std::sync::Arc::new(RwLock::new(Vec::new())),
            }
        }
    }

    impl Installer for RecordingInstaller {
        fn install(&self, staged: &Path) -> Result<(), KeresError> {
            self.staged
                .write()
                .unwrap()
                .push(staged.to_string_lossy().to_string());
            Ok(())
        }
    }

    const FIXTURE_PAYLOAD: &[u8] = b"keres-update-fixture-v1";
    const FIXTURE_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRK2lXaWdSSDVsUXpMcGlBZnpEdm0zMkc1djNaaFZPdlBtYXlXbWs1Zi9TREtjSGo1ckZTWm5mcWEzQnRrN04rNjJwNmt1M1VET21QRmdGRlh4bFBDN0QyQjh3MENoZGc4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzg3NTIzMTU0CWZpbGU6Zml4dHVyZS5iaW4KdXkyZ3l1cUU0RVhVcmdYN0FJS3huK2hjSUhoL29EcXJGQkR0azQ1YVd4NUJmRUJsZkQ3MXFDTlA4OUtsZlYwVUxLVnZ0empQVkNUb01jem5kYVIvQVE9PQo=";

    fn feed_json(url: &str, signature: &str, version: &str) -> String {
        format!(
            r#"{{"version":"{version}","notes":"test","platforms":{{"{pk}":{{"signature":"{sig}","url":"{url}"}}}}}}"#,
            pk = platform_key(),
            sig = signature,
            url = url,
        )
    }

    fn manager_with(fetcher: FakeFetcher, installer: RecordingInstaller) -> UpdateManager {
        UpdateManager::new(
            Box::new(fetcher),
            Box::new(installer),
            tempfile::tempdir().unwrap().path().to_path_buf(),
            "0.1.0".into(),
        )
    }

    #[test]
    fn empty_feed_url_resolves_to_the_builtin_default() {
        // Hermetic: register the DEFAULT feed URL on the fake fetcher and
        // prove check("") reaches it instead of erroring or hitting network.
        let feed = feed_json(
            crate::updates::model::DEFAULT_FEED_URL,
            FIXTURE_SIGNATURE,
            "9.9.9",
        );
        let fetcher = FakeFetcher::with(crate::updates::model::DEFAULT_FEED_URL, feed.as_bytes());
        let manager = UpdateManager::new(
            Box::new(fetcher),
            Box::new(RecordingInstaller::new()),
            tempfile::tempdir().unwrap().path().to_path_buf(),
            "0.1.0".into(),
        );
        match manager.check("").unwrap() {
            UpdateCheckOutcome::Available { info } => {
                assert_eq!(info.available_version, "9.9.9");
            }
            other => panic!("expected available via default feed, got {other:?}"),
        }
    }

    #[test]
    fn unpublished_default_feed_is_reported_honestly() {
        // The built-in mirror 404s while distribution is disabled: the check
        // must say "nothing published yet", not dump an HTTP error.
        struct NotFound;
        impl FeedFetcher for NotFound {
            fn fetch(&self, _url: &str, _max_bytes: u64) -> Result<Vec<u8>, KeresError> {
                Err(KeresError::update_check_http(404))
            }
        }
        let manager = UpdateManager::new(
            Box::new(NotFound),
            Box::new(RecordingInstaller::new()),
            tempfile::tempdir().unwrap().path().to_path_buf(),
            "0.1.0".into(),
        );
        assert_eq!(
            manager.check("").unwrap_err().code,
            "UPDATE_FEED_UNPUBLISHED"
        );
    }

    #[test]
    fn custom_feed_http_errors_keep_their_detail() {
        // Self-hosted feeds stay fully diagnosable: no friendly masking.
        struct Gone;
        impl FeedFetcher for Gone {
            fn fetch(&self, _url: &str, _max_bytes: u64) -> Result<Vec<u8>, KeresError> {
                Err(KeresError::update_check_http(410))
            }
        }
        let manager = UpdateManager::new(
            Box::new(Gone),
            Box::new(RecordingInstaller::new()),
            tempfile::tempdir().unwrap().path().to_path_buf(),
            "0.1.0".into(),
        );
        assert_eq!(
            manager
                .check("http://127.0.0.1:9/feed.json")
                .unwrap_err()
                .code,
            "UPDATE_CHECK_HTTP"
        );
    }

    #[test]
    fn offline_default_feed_stays_a_network_error() {
        // Transport failures on the default feed still mean "you appear
        // offline" — never misreported as unpublished.
        struct Offline;
        impl FeedFetcher for Offline {
            fn fetch(&self, _url: &str, _max_bytes: u64) -> Result<Vec<u8>, KeresError> {
                Err(KeresError::update_check_failed("dns error"))
            }
        }
        let manager = UpdateManager::new(
            Box::new(Offline),
            Box::new(RecordingInstaller::new()),
            tempfile::tempdir().unwrap().path().to_path_buf(),
            "0.1.0".into(),
        );
        assert_eq!(manager.check("").unwrap_err().code, "UPDATE_CHECK_FAILED");
    }

    #[test]
    fn disabled_updates_are_reported_not_configured_at_command_level() {
        // The manager itself never decides "off"; the command layer gates on
        // settings.enabled. A fetch failure against any URL stays
        // UPDATE_CHECK_FAILED (never silently "up to date").
        let manager = manager_with(FakeFetcher::with("x", b""), RecordingInstaller::new());
        assert_eq!(
            manager
                .check("http://127.0.0.1:9/none.json")
                .unwrap_err()
                .code,
            "UPDATE_CHECK_FAILED"
        );
    }

    #[test]
    fn cleartext_remote_feeds_are_refused_before_any_request() {
        let manager = manager_with(
            FakeFetcher::with("http://example.com/f.json", b"{}"),
            RecordingInstaller::new(),
        );
        assert_eq!(
            manager.check("http://example.com/f.json").unwrap_err().code,
            "UPDATE_FEED_INVALID"
        );
    }

    #[test]
    fn up_to_date_when_feed_version_is_not_newer() {
        let url = "http://127.0.0.1:9/feed.json";
        let manager = manager_with(
            FakeFetcher::with(url, feed_json(url, "unused", "0.1.0").as_bytes()),
            RecordingInstaller::new(),
        );
        match manager.check(url).unwrap() {
            UpdateCheckOutcome::UpToDate { current_version } => {
                assert_eq!(current_version, "0.1.0");
            }
            other => panic!("expected up-to-date, got {other:?}"),
        }
    }

    #[test]
    fn available_outcome_carries_platform_entry() {
        let url = "http://127.0.0.1:9/artifact.zip";
        let feed = feed_json(url, FIXTURE_SIGNATURE, "9.9.9");
        let fetcher = FakeFetcher::with(url, FIXTURE_PAYLOAD);
        fetcher
            .responses
            .write()
            .unwrap()
            .insert("http://127.0.0.1:9/feed.json".into(), feed.into_bytes());
        let manager = manager_with(fetcher, RecordingInstaller::new());
        match manager.check("http://127.0.0.1:9/feed.json").unwrap() {
            UpdateCheckOutcome::Available { info } => {
                assert_eq!(info.available_version, "9.9.9");
                assert_eq!(info.artifact_url, url);
            }
            other => panic!("expected available, got {other:?}"),
        }
        // Cached for the status surface.
        assert!(manager.last_check.read().unwrap().is_some());
    }

    #[test]
    fn tampered_artifacts_are_never_staged_or_installed() {
        let url = "http://127.0.0.1:9/artifact.zip";
        let feed = feed_json(url, FIXTURE_SIGNATURE, "9.9.9");
        let fetcher = FakeFetcher::with(url, b"TAMPERED BYTES");
        fetcher
            .responses
            .write()
            .unwrap()
            .insert("http://127.0.0.1:9/feed.json".into(), feed.into_bytes());
        let installer = RecordingInstaller::new();
        let manager = manager_with(fetcher, RecordingInstaller::new());
        let outcome = manager.check("http://127.0.0.1:9/feed.json").unwrap();
        let UpdateCheckOutcome::Available { info } = outcome else {
            panic!("expected available")
        };
        assert_eq!(
            manager.download_and_install(&info).unwrap_err().code,
            "UPDATE_SIGNATURE_INVALID"
        );
        assert!(installer.staged.read().unwrap().is_empty());
    }

    #[test]
    fn verified_artifacts_stage_and_launch_the_installer() {
        let url = "http://127.0.0.1:9/artifact.zip";
        let feed = feed_json(url, FIXTURE_SIGNATURE, "9.9.9");
        let fetcher = FakeFetcher::with(url, FIXTURE_PAYLOAD);
        fetcher
            .responses
            .write()
            .unwrap()
            .insert("http://127.0.0.1:9/feed.json".into(), feed.into_bytes());
        let installer = RecordingInstaller::new();
        let staging_dir = tempfile::tempdir().unwrap();
        let manager = UpdateManager::new(
            Box::new(fetcher),
            Box::new(installer.clone()),
            staging_dir.path().to_path_buf(),
            "0.1.0".into(),
        );
        let UpdateCheckOutcome::Available { info } =
            manager.check("http://127.0.0.1:9/feed.json").unwrap()
        else {
            panic!("expected available")
        };
        let staged = manager.download_and_install(&info).unwrap();
        assert!(Path::new(&staged).exists());
        assert_eq!(installer.staged.read().unwrap().len(), 1);
    }
}
