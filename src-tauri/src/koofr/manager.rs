//! Koofr WebDAV backup sync: account, transfer, and listing.
//!
//! Endpoint layout (Koofr WebDAV, HTTP Basic with email + app password):
//!
//! ```text
//! https://app.koofr.net/dav/Koofr/            account root (PROPFIND to verify)
//! https://app.koofr.net/dav/Koofr/Keres%20Backups/   our folder (MKCOL, idempotent)
//! https://app.koofr.net/dav/Koofr/Keres%20Backups/<name>.kbackup
//! ```

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;

use crate::errors::KeresError;
use crate::network::credential_store::CredentialStore;
use crate::storage::{atomic_write, StoragePaths};

/// WebDAV endpoint root for Koofr accounts.
pub const KOOFR_DAV_ROOT: &str = "https://app.koofr.net/dav/Koofr";
/// Folder Keres owns inside the user's Koofr (nothing else is touched).
pub const KOOFR_BACKUP_FOLDER: &str = "Keres Backups";
/// Keyring entry holding `(email, app_password)`.
pub const KOOFR_CREDENTIAL_ID: &str = "koofr::account";
/// Transfer safety cap: files past this are refused with guidance instead of
/// buffering the machine to death.
pub const MAX_TRANSFER_BYTES: u64 = 1024 * 1024 * 1024;

fn connect_timeout() -> Duration {
    Duration::from_secs(30)
}

fn transfer_timeout() -> Duration {
    Duration::from_secs(600)
}

/// Minimal WebDAV surface Keres needs. Production implementation is ureq over
/// the existing dependency; tests inject a hermetic fake.
///
/// Status-code contract (both transports must honor it): idempotent verbs
/// report their real status even when it is an "error" code — MKCOL on an
/// existing collection is 405-means-exists, PROPFIND on a missing path is
/// 404-means-empty. Callers match on those codes, so a transport that
/// converted them to Err first would break folder setup and fresh-account
/// listings. Genuine failures (auth, quota, conflicts) always arrive as Err.
pub trait WebDavTransport: Send + Sync {
    fn propfind(&self, url: &str, depth: &str) -> Result<(u16, String), KeresError>;
    fn mkcol(&self, url: &str) -> Result<u16, KeresError>;
    /// Streams `path` to `url` without buffering it in RAM (backups approach
    /// the 1 GiB cap - loading them fully would thrash small machines).
    fn put_file(&self, url: &str, path: &std::path::Path) -> Result<u16, KeresError>;
    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, KeresError>;
    /// Removes a remote file. A shelf you can fill but never prune is not a
    /// shelf — this is how a user retires an old backup.
    fn delete(&self, _url: &str) -> Result<u16, KeresError> {
        Err(KeresError::koofr_transfer_failed(
            "this storage does not support deleting remote files",
        ))
    }
}

struct AuthedUreq {
    email: String,
    app_password: String,
    timeout: Duration,
}

impl AuthedUreq {
    fn agent(&self) -> ureq::Agent {
        ureq::AgentBuilder::new()
            .user_agent("Keres/backup-sync")
            .timeout(self.timeout)
            .build()
    }

    /// HTTP Basic credentials for WebDAV (`email:app_password`, base64).
    /// Built per request and never stored — the keyring holds the parts.
    fn basic_auth(&self) -> String {
        use base64::Engine as _;
        let raw = format!("{}:{}", self.email, self.app_password);
        format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(raw.as_bytes())
        )
    }

    fn transport_error(error: ureq::Error) -> KeresError {
        match error {
            ureq::Error::Status(status, response) => {
                // ureq reports every 4xx/5xx here (never as Ok), so this is
                // where statuses MUST be translated — the `Ok(401)` arms in
                // the transfer functions below are unreachable for refusals.
                // The code is always named; a bounded peek at the body rides
                // along for the non-obvious ones (quota, locks, conflicts).
                let body = response.into_string().unwrap_or_default();
                Self::status_error(status, &body)
            }
            ureq::Error::Transport(transport) => KeresError::koofr_connection_failed(
                transport.message().unwrap_or("unknown transport error"),
            ),
        }
    }

    /// Translates an HTTP error status with the code attached. Auth-shaped
    /// statuses (expired/revoked app password reads exactly like a wrong
    /// one) point at the fix; everything else names the status plus a
    /// secret-free peek at the server's explanation.
    fn status_error(status: u16, body: &str) -> KeresError {
        if status == 401 || status == 403 || status == 404 {
            return KeresError::koofr_auth_failed();
        }
        let peek = body_snippet(body);
        KeresError::koofr_transfer_failed(format!("HTTP {status}{peek}"))
    }

    fn status_of(response: &ureq::Response) -> u16 {
        response.status()
    }
}

impl WebDavTransport for AuthedUreq {
    fn propfind(&self, url: &str, depth: &str) -> Result<(u16, String), KeresError> {
        match self
            .agent()
            .request("PROPFIND", url)
            .set("Authorization", &self.basic_auth())
            .set("Depth", depth)
            .set("Content-Type", "application/xml")
            .send_string(r#"<?xml version="1.0"?><propfind xmlns="DAV:"><prop><displayname/><getcontentlength/><resourcetype/></prop></propfind>"#)
        {
            Ok(response) => {
                let status = Self::status_of(&response);
                let body = response.into_string().map_err(|error| {
                    KeresError::koofr_transfer_failed(format!("unreadable response: {error}"))
                })?;
                Ok((status, body))
            }
            // Missing path, not failure: the backup folder simply was never
            // created (fresh account). Callers read 404 as "empty".
            Err(ureq::Error::Status(404, _)) => Ok((404, String::new())),
            Err(error) => Err(Self::transport_error(error)),
        }
    }

    fn mkcol(&self, url: &str) -> Result<u16, KeresError> {
        match self
            .agent()
            .request("MKCOL", url)
            .set("Authorization", &self.basic_auth())
            .call()
        {
            Ok(response) => Ok(Self::status_of(&response)),
            // Already exists: MKCOL on a live collection answers 405, which
            // is the idempotent-create success case, not a refusal.
            Err(ureq::Error::Status(405, _)) => Ok(405),
            Err(error) => Err(Self::transport_error(error)),
        }
    }

    fn put_file(&self, url: &str, path: &std::path::Path) -> Result<u16, KeresError> {
        let file = std::fs::File::open(path)
            .map_err(|_| KeresError::backup_not_found(path.display().to_string()))?;
        // Explicit length, not chunked: the bytes stream straight off disk
        // (no RAM-sized buffer) while picky servers still see a plain PUT.
        let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
        let response = self
            .agent()
            .put(url)
            .set("Authorization", &self.basic_auth())
            .set("Content-Length", &len.to_string())
            .send(file)
            .map_err(Self::transport_error)?;
        Ok(Self::status_of(&response))
    }

    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, KeresError> {
        let response = self
            .agent()
            .get(url)
            .set("Authorization", &self.basic_auth())
            .call()
            .map_err(Self::transport_error)?;
        if response.status() != 200 {
            return Err(KeresError::koofr_transfer_failed(format!(
                "download refused: HTTP {}",
                response.status()
            )));
        }
        if let Some(length) = response
            .header("content-length")
            .and_then(|v| v.parse::<u64>().ok())
        {
            if length > max_bytes {
                return Err(KeresError::koofr_too_large(
                    "remote file exceeds the 1 GiB transfer cap",
                ));
            }
        }
        let mut limited = response.into_reader().take(max_bytes.saturating_add(1));
        let mut buffer = Vec::new();
        limited.read_to_end(&mut buffer).map_err(|error| {
            KeresError::koofr_transfer_failed(format!("unreadable response: {error}"))
        })?;
        if buffer.len() as u64 > max_bytes {
            return Err(KeresError::koofr_too_large(
                "remote file exceeds the 1 GiB transfer cap",
            ));
        }
        Ok(buffer)
    }

    fn delete(&self, url: &str) -> Result<u16, KeresError> {
        let response = self
            .agent()
            .delete(url)
            .set("Authorization", &self.basic_auth())
            .call()
            .map_err(Self::transport_error)?;
        Ok(response.status())
    }
}

/// Connection state. The email identifies the account; the app password is
/// never returned anywhere.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KoofrStatus {
    pub connected: bool,
    pub email: Option<String>,
}

/// One remote `.kbackup` in the user's Koofr folder.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KoofrRemoteFile {
    pub name: String,
    pub size: u64,
}

/// Outcome of a PROPFIND health check.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KoofrTestReport {
    pub ok: bool,
    pub remote_files: usize,
}

/// Outcome of an upload.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KoofrUploadResult {
    pub name: String,
    pub bytes: u64,
}

pub struct KoofrManager {
    storage: StoragePaths,
    credentials: Arc<dyn CredentialStore>,
    transport: Option<Arc<dyn WebDavTransport>>,
}

impl KoofrManager {
    pub fn new(storage: StoragePaths, credentials: Arc<dyn CredentialStore>) -> Self {
        Self {
            storage,
            credentials,
            transport: None,
        }
    }

    /// Test seam: hermetic transport.
    #[cfg(test)]
    fn with_transport(
        storage: StoragePaths,
        credentials: Arc<dyn CredentialStore>,
        transport: Arc<dyn WebDavTransport>,
    ) -> Self {
        Self {
            storage,
            credentials,
            transport: Some(transport),
        }
    }

    fn stored(&self) -> Result<Option<(String, String)>, KeresError> {
        self.credentials.get(KOOFR_CREDENTIAL_ID)
    }

    fn require_stored(&self) -> Result<(String, String), KeresError> {
        match self.stored()? {
            Some((email, password)) if !email.is_empty() && !password.is_empty() => {
                Ok((email, password))
            }
            _ => Err(KeresError::koofr_not_connected()),
        }
    }

    fn transport_for(
        &self,
        email: &str,
        app_password: &str,
        timeout: Duration,
    ) -> Arc<dyn WebDavTransport> {
        if let Some(transport) = &self.transport {
            Arc::clone(transport)
        } else {
            Arc::new(AuthedUreq {
                email: email.to_string(),
                app_password: app_password.to_string(),
                timeout,
            })
        }
    }

    fn folder_url() -> String {
        format!("{KOOFR_DAV_ROOT}/{}", encode_segment(KOOFR_BACKUP_FOLDER))
    }

    fn file_url(name: &str) -> String {
        format!("{}/{}", Self::folder_url(), encode_segment(name))
    }

    /// Connection state for Settings. Keyring read only.
    pub fn status(&self) -> Result<KoofrStatus, KeresError> {
        match self.stored()? {
            Some((email, password)) if !email.is_empty() && !password.is_empty() => {
                Ok(KoofrStatus {
                    connected: true,
                    email: Some(email),
                })
            }
            _ => Ok(KoofrStatus {
                connected: false,
                email: None,
            }),
        }
    }

    /// Validates the email + app password against the live WebDAV root and
    /// stores them in the keyring ONLY on success. Nothing is persisted on
    /// failure, so a typo can never brick the saved account.
    pub fn connect(&self, email: &str, app_password: &str) -> Result<KoofrStatus, KeresError> {
        let email = email.trim().to_string();
        let app_password = app_password.trim().to_string();
        if !valid_email(&email) || app_password.is_empty() {
            return Err(KeresError::koofr_invalid_account());
        }
        let transport = self.transport_for(&email, &app_password, connect_timeout());
        let (status, _) = transport.propfind(KOOFR_DAV_ROOT, "0")?;
        if !success(status) {
            return Err(auth_error_for(status));
        }
        self.credentials
            .set(KOOFR_CREDENTIAL_ID, &email, &app_password)?;
        Ok(KoofrStatus {
            connected: true,
            email: Some(email),
        })
    }

    /// Forgets the account. Missing entries are fine (idempotent).
    pub fn disconnect(&self) -> Result<(), KeresError> {
        self.credentials.delete(KOOFR_CREDENTIAL_ID)?;
        Ok(())
    }

    /// Health check against the saved account: reachable + folder readable.
    pub fn test_connection(&self) -> Result<KoofrTestReport, KeresError> {
        let (email, app_password) = self.require_stored()?;
        let transport = self.transport_for(&email, &app_password, connect_timeout());
        let (status, _) = transport.propfind(KOOFR_DAV_ROOT, "0")?;
        if !success(status) {
            return Err(auth_error_for(status));
        }
        let remote_files = self
            .list_backups_inner(&transport)
            .unwrap_or_default()
            .len();
        Ok(KoofrTestReport {
            ok: true,
            remote_files,
        })
    }

    /// Remote `.kbackup` files, newest-name-first (names embed timestamps).
    /// A missing folder means "never uploaded": empty list, not an error.
    pub fn list_backups(&self) -> Result<Vec<KoofrRemoteFile>, KeresError> {
        let (email, app_password) = self.require_stored()?;
        let transport = self.transport_for(&email, &app_password, transfer_timeout());
        self.list_backups_inner(&transport)
    }

    fn list_backups_inner(
        &self,
        transport: &Arc<dyn WebDavTransport>,
    ) -> Result<Vec<KoofrRemoteFile>, KeresError> {
        let (status, body) = transport.propfind(&Self::folder_url(), "1")?;
        if status == 404 {
            return Ok(Vec::new());
        }
        if status == 401 || status == 403 {
            return Err(KeresError::koofr_auth_failed());
        }
        if !success(status) {
            return Err(KeresError::koofr_transfer_failed(format!(
                "listing refused: HTTP {status}"
            )));
        }
        let mut files: Vec<KoofrRemoteFile> = parse_multistatus(&body)
            .into_iter()
            .filter(|entry| !entry.collection)
            .filter_map(|entry| {
                let name = entry.name?;
                if !valid_remote_name(&name) {
                    return None;
                }
                Some(KoofrRemoteFile {
                    name,
                    size: entry.size,
                })
            })
            .collect();
        files.sort_by(|a, b| b.name.cmp(&a.name));
        files.dedup_by(|a, b| a.name == b.name);
        Ok(files)
    }

    /// Uploads a local `.kbackup` into the Koofr folder (created idempotently
    /// on first use). Only `.kbackup` files travel: the folder stays a clean
    /// backup shelf, never a junk drawer.
    pub fn upload_file(
        &self,
        local_path: &std::path::Path,
    ) -> Result<KoofrUploadResult, KeresError> {
        let (email, app_password) = self.require_stored()?;
        let local_name = local_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let name = remote_name_for(local_name).ok_or_else(|| {
            KeresError::invalid_argument(
                "only Keres workspace backups (.kbackup) can be uploaded to Koofr",
            )
        })?;
        // Metadata, not a full read: the size gate must not cost a RAM-sized
        // buffer — the transport streams the file off disk below.
        let size = std::fs::metadata(local_path)
            .map(|meta| meta.len())
            .map_err(|_| KeresError::backup_not_found(local_path.display().to_string()))?;
        if size > MAX_TRANSFER_BYTES {
            return Err(KeresError::koofr_too_large(
                "backup exceeds the 1 GiB Koofr transfer cap — back up fewer profiles or exclude recordings",
            ));
        }
        let transport = self.transport_for(&email, &app_password, transfer_timeout());
        match transport.mkcol(&Self::folder_url()) {
            Ok(status) if success(status) || status == 405 => {}
            Ok(status) if status == 401 || status == 403 => {
                return Err(KeresError::koofr_auth_failed())
            }
            Ok(status) => {
                return Err(KeresError::koofr_transfer_failed(format!(
                    "could not prepare the Koofr folder: HTTP {status}"
                )))
            }
            Err(error) => return Err(error),
        }
        match transport.put_file(&Self::file_url(&name), local_path) {
            Ok(status) if success(status) => Ok(KoofrUploadResult {
                name: name.clone(),
                bytes: size,
            }),
            Ok(401) | Ok(403) => Err(KeresError::koofr_auth_failed()),
            Ok(status) => Err(KeresError::koofr_transfer_failed(format!(
                "upload refused: HTTP {status}"
            ))),
            Err(error) => Err(error),
        }
    }

    /// Removes a remote backup from the shelf. The user owns the shelf, so
    /// retiring an old backup is theirs to do — but only a name that is
    /// actually a backup on the shelf can be removed, and the name is
    /// validated before it ever reaches a URL.
    pub fn delete_backup(&self, name: &str) -> Result<bool, KeresError> {
        if !valid_remote_name(name) {
            return Err(KeresError::invalid_argument("invalid remote backup name"));
        }
        let (email, app_password) = self.require_stored()?;
        let transport = self.transport_for(&email, &app_password, transfer_timeout());
        // Confirm against the live listing first: a typo must not become a
        // silent "not found" after a DELETE.
        let known = self.list_backups_inner(&transport)?;
        if !known.iter().any(|file| file.name == name) {
            return Err(KeresError::koofr_file_not_found(name));
        }
        match transport.delete(&Self::file_url(name)) {
            Ok(status) if success(status) || status == 404 => Ok(true),
            Ok(401) | Ok(403) => Err(KeresError::koofr_auth_failed()),
            Ok(status) => Err(KeresError::koofr_transfer_failed(format!(
                "delete refused: HTTP {status}"
            ))),
            Err(error) => Err(error),
        }
    }

    /// Downloads a remote backup next to the user's chosen destination.
    /// The name comes from the server listing, so it is strictly validated
    /// before it touches a URL or the filesystem.
    pub fn download_file(
        &self,
        name: &str,
        dest: &std::path::Path,
    ) -> Result<std::path::PathBuf, KeresError> {
        if !valid_remote_name(name) {
            return Err(KeresError::invalid_argument("invalid remote backup name"));
        }
        let (email, app_password) = self.require_stored()?;
        let transport = self.transport_for(&email, &app_password, transfer_timeout());
        // Confirm against the live listing first: typos and stale entries get
        // a clear not-found error instead of a mid-transfer failure.
        let known = self.list_backups_inner(&transport)?;
        if !known.iter().any(|file| file.name == name) {
            return Err(KeresError::koofr_file_not_found(name));
        }
        let bytes = transport.get(&Self::file_url(name), MAX_TRANSFER_BYTES)?;
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| KeresError::backup_destination_invalid(error.to_string()))?;
            }
        }
        atomic_write(dest, &bytes)?;
        Ok(dest.to_path_buf())
    }

    /// Temp-file staging root for Koofr uploads (cleaned after each upload).
    pub fn staging_file(&self, name: &str) -> std::path::PathBuf {
        self.storage.temp_dir.join(format!("koofr-{name}"))
    }
}

/// HTTP 2xx (+207 multistatus) success.
fn success(status: u16) -> bool {
    (200..300).contains(&status)
}

/// Bounded, secret-free peek at a server error body: first 200 chars,
/// whitespace-collapsed. WebDAV error documents are server-generated XML
/// (no request headers or credentials ever ride along — auth travels in a
/// header this never reads back, and URLs hold only Keres-generated ids).
fn body_snippet(body: &str) -> String {
    let flat: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut snippet: String = flat.chars().take(200).collect();
    if flat.chars().count() > 200 {
        snippet.push('…');
    }
    if snippet.is_empty() {
        String::new()
    } else {
        format!(" — {snippet}")
    }
}

fn auth_error_for(status: u16) -> KeresError {
    match status {
        401 | 403 | 404 => KeresError::koofr_auth_failed(),
        _ => KeresError::koofr_transfer_failed(format!("unexpected response: HTTP {status}")),
    }
}

fn valid_email(email: &str) -> bool {
    if email.is_empty() || email.len() > 254 || email.contains([' ', '\t', '\n']) {
        return false;
    }
    match email.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty() && domain.contains('.') && !domain.starts_with('.')
        }
        None => false,
    }
}

/// Keres-generated backup names only: timestamped ids plus `.kbackup`.
/// Anything else (nested paths, separators, odd suffixes) is rejected before
/// it can reach a URL or the filesystem.
fn valid_remote_name(name: &str) -> bool {
    if !name.ends_with(".kbackup") || name.len() > 128 {
        return false;
    }
    let stem = &name[..name.len() - ".kbackup".len()];
    !stem.is_empty()
        && stem
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// The remote name for a local backup.
///
/// The WebDAV shelf only accepts lowercase, URL-safe names, but a local
/// file may be named anything ("My Backup.kbackup", "A.kbackup"). Refusing
/// those uploads was a trap: the user had done exactly what the docs said
/// (make a backup, upload it) and got "only .kbackup files can be
/// uploaded" for a file that WAS a .kbackup. So Keres picks a safe remote
/// name instead and reports it; the local file is never renamed.
fn remote_name_for(local_name: &str) -> Option<String> {
    if valid_remote_name(local_name) {
        return Some(local_name.to_string());
    }
    if !local_name.to_ascii_lowercase().ends_with(".kbackup") {
        return None;
    }
    let stem = &local_name[..local_name.len() - ".kbackup".len()];
    let mut sanitized: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    while sanitized.starts_with('_') {
        sanitized.remove(0);
    }
    while sanitized.ends_with('_') {
        sanitized.pop();
    }
    if sanitized.is_empty() {
        sanitized = "keres-backup".to_string();
    }
    // The remote name is capped at 128 characters including the suffix.
    let max_stem = 128 - ".kbackup".len();
    if sanitized.len() > max_stem {
        sanitized = sanitized.chars().take(max_stem).collect();
    }
    Some(format!("{sanitized}.kbackup"))
}

/// Minimal percent-encoder for single URL path segments (RFC 3986
/// unreserved set passes through; everything else, including spaces,
/// is byte-encoded).
fn encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

struct DavEntry {
    name: Option<String>,
    size: u64,
    collection: bool,
}

/// Minimal multistatus parser: extracts one entry per `<response>` block
/// with its `href`, `displayname`, `getcontentlength`, and whether its
/// `resourcetype` contains a collection marker. Namespace prefixes are
/// ignored by suffix-matching local names, and unknown blocks are skipped —
/// never an error, so server variations degrade to fewer rows, not failures.
fn parse_multistatus(body: &str) -> Vec<DavEntry> {
    let mut entries = Vec::new();
    for block in split_tag_blocks(body, "response") {
        let href = tag_content(&block, "href");
        let display = tag_content(&block, "displayname");
        let length = tag_content(&block, "getcontentlength")
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let collection = block.contains("collection");
        // The entry name is the last path segment of the href (percent-decoded);
        // displayname is a fallback when href parsing yields nothing useful.
        let name = href
            .as_deref()
            .and_then(last_segment)
            .filter(|s| {
                !s.is_empty()
                    && *s != encode_segment(KOOFR_BACKUP_FOLDER).as_str()
                    && *s != KOOFR_BACKUP_FOLDER
            })
            .map(str::to_string)
            .or(display)
            .filter(|s| !s.is_empty());
        entries.push(DavEntry {
            name,
            size: length,
            collection,
        });
    }
    entries
}

/// Splits `<prefix:name ...>...</prefix:name>` blocks regardless of prefix.
fn split_tag_blocks(body: &str, local: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut rest = body;
    while let Some((block, remaining)) = next_tag_block(rest, local) {
        blocks.push(block);
        rest = remaining;
    }
    blocks
}

fn next_tag_block<'a>(body: &'a str, local: &str) -> Option<(String, &'a str)> {
    let open_start = find_open_tag(body, local)?;
    let after_open = &body[open_start..];
    let open_end = after_open.find('>')?;
    if after_open[..open_end].trim_end().ends_with('/') {
        return next_tag_block(&after_open[open_end + 1..], local);
    }
    let inner_start = open_start + open_end + 1;
    let end = find_close_tag(&body[inner_start..], local)?;
    Some((
        body[inner_start..inner_start + end].to_string(),
        &body[inner_start + end..],
    ))
}

fn find_open_tag(haystack: &str, local: &str) -> Option<usize> {
    let mut index = 0;
    while let Some(rel) = haystack[index..].find('<') {
        let abs = index + rel;
        let rest = &haystack[abs + 1..];
        if rest.starts_with('/') || rest.starts_with('!') || rest.starts_with('?') {
            index = abs + 1;
            continue;
        }
        let name_end = rest.find([' ', '>', '/']).unwrap_or(rest.len());
        let name = &rest[..name_end];
        if name.rsplit(':').next() == Some(local) {
            // Reject close tags and self-closing handled by caller.
            return Some(abs);
        }
        index = abs + 1;
    }
    None
}

fn is_close_tag_for(candidate: &str, local: &str) -> bool {
    // candidate starts with "</"
    let rest = &candidate[2..];
    let name_end = rest.find('>').unwrap_or(rest.len());
    let name = rest[..name_end].trim();
    name.rsplit(':').next() == Some(local)
}

fn find_close_tag(haystack: &str, local: &str) -> Option<usize> {
    let mut index = 0;
    while let Some(rel) = haystack[index..].find("</") {
        let abs = index + rel;
        if is_close_tag_for(&haystack[abs..], local) {
            // Return the end of the close tag.
            let end = haystack[abs..].find('>')? + 1;
            return Some(abs + end);
        }
        index = abs + 2;
    }
    None
}

/// Inner text of the first `<prefix:local>…</prefix:local>` occurrence.
fn tag_content(block: &str, local: &str) -> Option<String> {
    let open = find_open_tag(block, local)?;
    let after = &block[open..];
    let open_end = after.find('>')? + 1;
    if after[..open_end].trim_end().ends_with("/>") {
        return None;
    }
    let inner = &after[open_end..];
    let close_len = find_close_tag(inner, local)?;
    // find_close_tag returns through the end of the close tag; back up to
    // the start of "</" for the text.
    let text_end = inner[..close_len].rfind("</")?;
    Some(inner[..text_end].trim().to_string())
}

/// Last `/`-separated segment of an href, percent-decoded, query-stripped.
fn last_segment(href: &str) -> Option<&str> {
    let path = href.split(['?', '#']).next().unwrap_or(href);
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    trimmed.rsplit('/').next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::credential_store::CredentialStore;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemoryCredentials {
        entries: Mutex<HashMap<String, (String, String)>>,
    }

    impl CredentialStore for MemoryCredentials {
        fn set(&self, id: &str, username: &str, password: &str) -> Result<(), KeresError> {
            self.entries
                .lock()
                .expect("lock poisoned")
                .insert(id.to_string(), (username.to_string(), password.to_string()));
            Ok(())
        }

        fn get(&self, id: &str) -> Result<Option<(String, String)>, KeresError> {
            Ok(self.entries.lock().expect("lock poisoned").get(id).cloned())
        }

        fn delete(&self, id: &str) -> Result<(), KeresError> {
            self.entries.lock().expect("lock poisoned").remove(id);
            Ok(())
        }
    }

    struct FakeTransport {
        propfind: Mutex<HashMap<String, (u16, String)>>,
        puts: Mutex<Vec<(String, usize)>>,
        gets: Mutex<HashMap<String, Vec<u8>>>,
        deletes: Arc<Mutex<Vec<String>>>,
        put_status: u16,
        mkcol_status: u16,
    }

    impl FakeTransport {
        fn ok_root() -> Self {
            let mut propfind = HashMap::new();
            propfind.insert(
                KOOFR_DAV_ROOT.to_string(),
                (207, "<?xml version=\"1.0\"?><multistatus/>".to_string()),
            );
            Self {
                propfind: Mutex::new(propfind),
                puts: Mutex::new(Vec::new()),
                gets: Mutex::new(HashMap::new()),
                deletes: Arc::new(Mutex::new(Vec::new())),
                put_status: 201,
                mkcol_status: 201,
            }
        }
    }

    impl WebDavTransport for FakeTransport {
        fn propfind(&self, url: &str, _depth: &str) -> Result<(u16, String), KeresError> {
            self.propfind
                .lock()
                .expect("lock poisoned")
                .get(url)
                .cloned()
                .ok_or_else(|| KeresError::koofr_transfer_failed("unexpected response: HTTP 404"))
        }

        fn mkcol(&self, _url: &str) -> Result<u16, KeresError> {
            Ok(self.mkcol_status)
        }

        fn put_file(&self, url: &str, path: &std::path::Path) -> Result<u16, KeresError> {
            // Test fixtures are bytes, not gigabytes: read to record the
            // length (production streams — see AuthedUreq::put_file).
            let bytes = std::fs::read(path).unwrap_or_default();
            self.puts
                .lock()
                .expect("lock poisoned")
                .push((url.to_string(), bytes.len()));
            Ok(self.put_status)
        }

        fn get(&self, url: &str, _max_bytes: u64) -> Result<Vec<u8>, KeresError> {
            self.gets
                .lock()
                .expect("lock poisoned")
                .get(url)
                .cloned()
                .ok_or_else(|| KeresError::koofr_transfer_failed("unexpected response: HTTP 404"))
        }

        fn delete(&self, url: &str) -> Result<u16, KeresError> {
            self.deletes
                .lock()
                .expect("lock poisoned")
                .push(url.to_string());
            Ok(204)
        }
    }

    fn test_storage() -> (tempfile::TempDir, StoragePaths) {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StoragePaths::from_base(
            tmp.path().join("data"),
            tmp.path().join("cache"),
            tmp.path().join("logs"),
            tmp.path().join("temp"),
        );
        storage.ensure_dirs().unwrap();
        (tmp, storage)
    }

    fn manager_with(
        storage: StoragePaths,
        transport: FakeTransport,
    ) -> (KoofrManager, Arc<MemoryCredentials>) {
        let credentials = Arc::new(MemoryCredentials::default());
        let manager = KoofrManager::with_transport(
            storage,
            Arc::clone(&credentials) as Arc<dyn CredentialStore>,
            Arc::new(transport),
        );
        (manager, credentials)
    }

    const LISTING: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:multistatus xmlns:d="DAV:">
  <d:response>
    <d:href>/dav/Koofr/Keres%20Backups/</d:href>
    <d:propstat><d:prop><d:displayname>Keres Backups</d:displayname>
    <d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat>
  </d:response>
  <d:response>
    <d:href>/dav/Koofr/Keres%20Backups/bk_1700000000000_a1b2c3.kbackup</d:href>
    <d:propstat><d:prop><d:displayname>bk_1700000000000_a1b2c3.kbackup</d:displayname>
    <d:getcontentlength>12345</d:getcontentlength>
    <d:resourcetype/></d:prop></d:propstat>
  </d:response>
  <d:response>
    <d:href>/dav/Koofr/Keres%20Backups/notes.txt</d:href>
    <d:propstat><d:prop><d:displayname>notes.txt</d:displayname>
    <d:getcontentlength>9</d:getcontentlength></d:prop></d:propstat>
  </d:response>
</d:multistatus>"#;

    #[test]
    fn connect_stores_only_on_success() {
        let (_tmp, storage) = test_storage();
        let (manager, credentials) = manager_with(storage, FakeTransport::ok_root());
        assert!(!manager.status().unwrap().connected);
        let status = manager
            .connect("user@example.com", "app-password-1")
            .unwrap();
        assert!(status.connected);
        assert_eq!(status.email.as_deref(), Some("user@example.com"));
        let stored = credentials.get(KOOFR_CREDENTIAL_ID).unwrap().unwrap();
        assert_eq!(stored.0, "user@example.com");

        // Bad email never touches the keyring write path.
        assert_eq!(
            manager.connect("not-an-email", "x").unwrap_err().code,
            "KOOFR_INVALID_ACCOUNT"
        );
        manager.disconnect().unwrap();
        assert!(!manager.status().unwrap().connected);
    }

    #[test]
    fn connect_rejects_wrong_password_without_storing() {
        let (_tmp, storage) = test_storage();
        let transport = FakeTransport::ok_root();
        transport.propfind.lock().expect("lock poisoned").insert(
            KOOFR_DAV_ROOT.to_string(),
            (401, "unauthorized".to_string()),
        );
        let (manager, credentials) = manager_with(storage, transport);
        assert_eq!(
            manager
                .connect("user@example.com", "wrong")
                .unwrap_err()
                .code,
            "KOOFR_AUTH_FAILED"
        );
        assert!(credentials.get(KOOFR_CREDENTIAL_ID).unwrap().is_none());
        assert!(!manager.status().unwrap().connected);
    }

    #[test]
    fn listing_filters_to_backup_names() {
        let (_tmp, storage) = test_storage();
        let transport = FakeTransport::ok_root();
        transport
            .propfind
            .lock()
            .expect("lock poisoned")
            .insert(KoofrManager::folder_url(), (207, LISTING.to_string()));
        let (manager, _) = manager_with(storage, transport);
        manager.connect("user@example.com", "pw").unwrap();
        let files = manager.list_backups().unwrap();
        // notes.txt is filtered out; the folder entry itself is skipped.
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "bk_1700000000000_a1b2c3.kbackup");
        assert_eq!(files[0].size, 12345);
    }

    #[test]
    fn missing_folder_lists_empty() {
        let (_tmp, storage) = test_storage();
        let transport = FakeTransport::ok_root();
        transport
            .propfind
            .lock()
            .expect("lock poisoned")
            .insert(KoofrManager::folder_url(), (404, "not found".to_string()));
        let (manager, _) = manager_with(storage, transport);
        manager.connect("user@example.com", "pw").unwrap();
        assert!(manager.list_backups().unwrap().is_empty());
    }

    #[test]
    fn upload_puts_under_the_backup_folder() {
        let (_tmp, storage) = test_storage();
        let (manager, _) = manager_with(storage, FakeTransport::ok_root());
        manager.connect("user@example.com", "pw").unwrap();
        let local = manager.staging_file("bk_1.kbackup");
        // `ensure_dirs` never creates the temp root (in production it is the
        // OS temp dir, which always exists); the test harness owns its temp
        // root, so it creates the parent explicitly.
        std::fs::create_dir_all(local.parent().expect("staging file has a parent")).unwrap();
        std::fs::write(&local, b"backup-bytes").unwrap();
        let result = manager.upload_file(&local).unwrap();
        assert_eq!(result.name, "koofr-bk_1.kbackup");
        assert_eq!(result.bytes, 12);
    }

    #[test]
    fn upload_rejects_non_backup_files() {
        let (_tmp, storage) = test_storage();
        let (manager, _) = manager_with(storage, FakeTransport::ok_root());
        manager.connect("user@example.com", "pw").unwrap();
        let local = manager.staging_file("notes.txt");
        std::fs::create_dir_all(local.parent().expect("staging file has a parent")).unwrap();
        std::fs::write(&local, b"x").unwrap();
        assert!(manager.upload_file(&local).is_err());
    }

    #[test]
    fn a_local_name_that_is_not_remote_safe_gets_a_safe_remote_name() {
        // The trap this fixes: `backup workspace --output "My Backup.kbackup"`
        // then `koofr upload` used to fail with "only .kbackup files can be
        // uploaded" for a file that WAS a .kbackup.
        assert_eq!(
            remote_name_for("keres-backup-1700000000000_ab12cd.kbackup"),
            Some("keres-backup-1700000000000_ab12cd.kbackup".to_string())
        );
        assert_eq!(remote_name_for("A.kbackup"), Some("a.kbackup".to_string()));
        assert_eq!(
            remote_name_for("My Backup.kbackup"),
            Some("my_backup.kbackup".to_string())
        );
        assert_eq!(remote_name_for("notes.txt"), None);
    }

    #[test]
    fn download_validates_names_and_writes_atomically() {
        let (_tmp, storage) = test_storage();
        let transport = FakeTransport::ok_root();
        transport
            .propfind
            .lock()
            .expect("lock poisoned")
            .insert(KoofrManager::folder_url(), (207, LISTING.to_string()));
        transport.gets.lock().expect("lock poisoned").insert(
            KoofrManager::file_url("bk_1700000000000_a1b2c3.kbackup"),
            b"remote-bytes".to_vec(),
        );
        let (manager, _) = manager_with(storage, transport);
        manager.connect("user@example.com", "pw").unwrap();
        // Traversal names never reach the transport.
        assert!(manager
            .download_file("../evil.kbackup", std::path::Path::new("x"))
            .is_err());
        // Names absent from the live listing get a clear not-found error.
        assert_eq!(
            manager
                .download_file("bk_9.kbackup", std::path::Path::new("x"))
                .unwrap_err()
                .code,
            "KOOFR_FILE_NOT_FOUND"
        );
        // Listed names download and land atomically at the destination.
        let dest = manager.staging_file("dl.kbackup");
        manager
            .download_file("bk_1700000000000_a1b2c3.kbackup", &dest)
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"remote-bytes");
    }

    #[test]
    fn a_remote_backup_can_be_removed_from_the_shelf() {
        let (_tmp, storage) = test_storage();
        let transport = FakeTransport::ok_root();
        transport
            .propfind
            .lock()
            .expect("lock poisoned")
            .insert(KoofrManager::folder_url(), (207, LISTING.to_string()));
        let deletes = Arc::clone(&transport.deletes);
        let (manager, _) = manager_with(storage, transport);
        manager.connect("user@example.com", "pw").unwrap();
        // Only a name that is really on the shelf can be removed.
        assert!(manager.delete_backup("bk_9.kbackup").is_err());
        assert!(manager.delete_backup("../evil.kbackup").is_err());
        assert!(manager
            .delete_backup("bk_1700000000000_a1b2c3.kbackup")
            .unwrap());
        assert_eq!(
            deletes.lock().expect("lock poisoned").len(),
            1,
            "exactly one DELETE must reach the transport"
        );
    }

    #[test]
    fn helpers_behave() {
        assert!(valid_email("user@example.com"));
        assert!(!valid_email("not-an-email"));
        assert!(!valid_email("a@b"));
        assert!(valid_remote_name("bk_1700000000000_a1b2c3.kbackup"));
        assert!(!valid_remote_name("notes.txt"));
        assert!(!valid_remote_name("../x.kbackup"));
        assert_eq!(encode_segment("Keres Backups"), "Keres%20Backups");
        // Parser tolerates prefix-less XML too.
        let bare = "<multistatus><response><href>/dav/f/bk_2.kbackup</href>\
            <propstat><prop><getcontentlength>7</getcontentlength></prop></propstat>\
            </response></multistatus>";
        let entries = parse_multistatus(bare);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].size, 7);
    }

    #[test]
    fn status_errors_name_the_code_instead_of_swallowing_it() {
        // Auth-shaped statuses point at the fix (an expired app password
        // reads exactly like a wrong one) — this is the translation the
        // real transport must apply, since ureq surfaces 4xx/5xx as
        // Err(Status) and never as Ok(status).
        for status in [401, 403, 404] {
            let error = AuthedUreq::status_error(status, "unauthorized");
            assert_eq!(error.code, "KOOFR_AUTH_FAILED", "status {status}");
            assert!(error.message.contains("app password"), "status {status}");
        }
        // Anything else names the status plus a peek at the server's reason
        // — never a bare "unexpected response".
        let error =
            AuthedUreq::status_error(507, "<error><insufficient-storage/>quota exceeded</error>");
        assert_eq!(error.code, "KOOFR_TRANSFER_FAILED");
        assert!(error.message.contains("HTTP 507"), "{}", error.message);
        assert!(
            error.message.contains("quota exceeded"),
            "{}",
            error.message
        );
        assert!(
            !error.message.contains("unexpected response"),
            "{}",
            error.message
        );
        // Empty bodies degrade to the code alone, not a dangling dash.
        let bare = AuthedUreq::status_error(423, "");
        assert!(bare.message.contains("HTTP 423"), "{}", bare.message);
        assert!(!bare.message.trim_end().ends_with('—'), "{}", bare.message);
    }

    #[test]
    fn body_snippets_are_bounded_and_secret_free() {
        assert_eq!(body_snippet(""), String::new());
        assert_eq!(body_snippet("  <a>\n  <b/>  </a>  "), " — <a> <b/> </a>");
        let long = "x".repeat(500);
        let snippet = body_snippet(&long);
        assert!(snippet.ends_with('…'), "{snippet}");
        assert!(snippet.len() < 250, "{snippet}");
    }

    #[test]
    fn upload_tolerates_an_existing_folder() {
        // Second-and-later uploads: the folder is already there. The fake
        // answers MKCOL the way Koofr does (405) and the upload must still
        // succeed — this is the regression that broke every repeat backup.
        let (_tmp, storage) = test_storage();
        let mut transport = FakeTransport::ok_root();
        transport.mkcol_status = 405;
        let (manager, _) = manager_with(storage, transport);
        manager.connect("user@example.com", "pw").unwrap();
        let local = manager.staging_file("bk_9.kbackup");
        std::fs::create_dir_all(local.parent().expect("staging file has a parent")).unwrap();
        std::fs::write(&local, b"backup-bytes").unwrap();
        let result = manager.upload_file(&local).unwrap();
        assert_eq!(result.name, "koofr-bk_9.kbackup");
        assert_eq!(result.bytes, 12);
    }

    /// Canned-status HTTP server on loopback: exercises the REAL ureq
    /// transport (status mapping lives there, not in the fake).
    /// A one-shot HTTP server on loopback.
    ///
    /// It reads the WHOLE request - headers AND body - before answering,
    /// and closes the write side cleanly afterwards. A server that answers
    /// while the client is still sending makes the kernel reset the
    /// connection, and the client then sees a transport error instead of
    /// the status under test (a race that only bites on fast machines).
    /// Real servers behave the way this one does.
    fn serve_once(status_line: &'static str, body: &'static str) -> u16 {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("loopback binds");
        let port = listener.local_addr().expect("local addr").port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("one client");
            let mut request: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 4096];
            // Headers first: read until the blank line that ends them.
            let headers_end = loop {
                if let Some(index) = request.windows(4).position(|window| window == b"\r\n\r\n") {
                    break index + 4;
                }
                let read = stream.read(&mut chunk).expect("request headers");
                if read == 0 {
                    return;
                }
                request.extend_from_slice(&chunk[..read]);
            };
            // Then the body the Content-Length header promises.
            let headers = String::from_utf8_lossy(&request[..headers_end]).to_string();
            let length = headers
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            while request.len() - headers_end < length {
                let read = stream.read(&mut chunk).expect("request body");
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..read]);
            }
            let response = format!(
                "HTTP/1.1 {status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
            // A clean FIN, not a reset: the client must see the end of the
            // response, not a broken pipe.
            let _ = stream.shutdown(std::net::Shutdown::Write);
        });
        port
    }

    fn live_transport() -> AuthedUreq {
        AuthedUreq {
            email: "user@example.com".to_string(),
            app_password: "pw".to_string(),
            timeout: std::time::Duration::from_secs(10),
        }
    }

    #[test]
    fn live_transport_maps_idempotent_statuses() {
        let transport = live_transport();
        // MKCOL 405 = already exists → success, not failure.
        let port = serve_once("405 Method Not Allowed", "");
        assert_eq!(
            transport
                .mkcol(&format!("http://127.0.0.1:{port}/folder"))
                .unwrap(),
            405
        );
        // PROPFIND 404 = missing path → empty, not failure.
        let port = serve_once("404 Not Found", "");
        assert_eq!(
            transport
                .propfind(&format!("http://127.0.0.1:{port}/missing"), "1")
                .unwrap(),
            (404, String::new())
        );
        // Genuine refusals still fail with the code attached.
        let port = serve_once("507 Insufficient Storage", "quota exceeded");
        let error = transport
            .mkcol(&format!("http://127.0.0.1:{port}/folder"))
            .unwrap_err();
        assert_eq!(error.code, "KOOFR_TRANSFER_FAILED");
        assert!(error.message.contains("HTTP 507"), "{}", error.message);
        assert!(
            error.message.contains("quota exceeded"),
            "{}",
            error.message
        );
        // Auth-shaped statuses point at the credentials.
        let port = serve_once("401 Unauthorized", "");
        let error = transport
            .mkcol(&format!("http://127.0.0.1:{port}/folder"))
            .unwrap_err();
        assert_eq!(error.code, "KOOFR_AUTH_FAILED");
    }
}
