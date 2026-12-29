//! Agent workspace tools: sandboxed files, structured tables, clipboard,
//! and OS-level input (ADR-022 D6 extension; stage22 record round 3).
//!
//! These capabilities are deliberately NOT browser operations: they run on
//! the host, beside the execution loop, like the Stage 21 memory tools —
//! but unlike memory they are RISKY, so every call still passes through the
//! centralized Permission Engine (`policy::classify` knows their names).
//!
//! Isolation contract (AGENT_PERMISSIONS §28–30):
//!
//! ```text
//! <data_dir>/ai_files/   the ONLY filesystem this tool family can see
//! ```
//!
//! These are the user's Files-page files: agent tasks read the same CSV/JSON
//! the user uploaded and their outputs appear in Files (ADR-078).
//!
//! Paths are validated before any I/O: absolute paths, parent traversal and
//! symlink escapes all refuse structurally. Size/count caps bound every
//! result so a hostile file cannot blow up the model context.
//!
//! OS input (`os_click`/`os_type`/`os_key`) leaves the browser sandbox
//! entirely. The policy engine therefore never auto-allows it — every
//! preset asks, and only an explicit per-class override can loosen that.
//! Every decision is audited through the same funnel as browser actions.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

use crate::errors::KeresError;

/// Hard bounds keeping results inside the model context and the disk sane.
/// Internal constants, not configuration (stage22 confirmed-scope rule).
pub const MAX_FILE_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_LIST_ENTRIES: usize = 500;
/// Rows returned to the model per table read; totals ride along separately.
pub const MAX_ROWS_RETURNED: usize = 200;
pub const MAX_COLUMNS: usize = 50;
/// Longest single cell value kept when reading tables.
const MAX_CELL_CHARS: usize = 2_000;

fn invalid(message: impl Into<String>) -> KeresError {
    KeresError::new(
        "IPC_INVALID_ARGUMENT",
        crate::errors::ErrorCategory::Agent,
        message.into(),
    )
}

// --- path safety -------------------------------------------------------------

/// The user-visible Files workspace (`<data>/ai_files`). Agent runs read and
/// write the same files the Files page shows, so "read nairaland_topics.csv"
/// and "save as topic1.json" work without a hidden per-agent copy.
pub fn workspace_root(agents_dir: &Path, _agent_id: &str) -> PathBuf {
    agents_dir.parent().unwrap_or(agents_dir).join("ai_files")
}

fn is_windows_reparse(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        let _ = metadata;
        false
    }
}

fn is_windows_reserved_name(name: &str) -> bool {
    let upper = name.trim_end_matches([' ', '.']).to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or("");
    matches!(
        stem,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Validates a model/UI supplied workspace-relative path without touching IO.
///
/// Rejects every shape that can escape or alias outside the root across
/// platforms: absolute paths, prefixes/UNC, `..`, ADS colons, device names,
/// trailing dots/spaces, control characters, and over-long paths.
pub fn validate_relative(raw: &str) -> Result<PathBuf, KeresError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(invalid("a non-empty relative path is required"));
    }
    if trimmed.len() > 1024 {
        return Err(invalid("path is too long (up to 1024 characters)"));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch == '\u{feff}')
    {
        return Err(invalid("path contains control characters"));
    }
    let candidate = Path::new(trimmed);
    if candidate.is_absolute() {
        return Err(invalid("path must be relative to the workspace"));
    }
    let mut clean = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(value) => {
                let name = value
                    .to_str()
                    .ok_or_else(|| invalid("path must be valid UTF-8"))?;
                if name.is_empty()
                    || name == "."
                    || name == ".."
                    || name.contains(':')
                    || name.contains('/')
                    || name.contains('\\')
                {
                    return Err(invalid(
                        "path segments may not contain separators, colons, or '..'",
                    ));
                }
                if name.ends_with(' ') || name.ends_with('.') {
                    return Err(invalid("path segments may not end with a space or dot"));
                }
                if is_windows_reserved_name(name) {
                    return Err(invalid("path uses a reserved device name"));
                }
                clean.push(value);
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(invalid(
                    "path must be relative to the workspace and may not contain '..'",
                ));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(invalid("a non-empty relative path is required"));
    }
    Ok(clean)
}

/// Resolves a user/model-supplied relative path INSIDE the sandbox.
///
/// Defense in depth: strict structural validation first, then a segment walk
/// that refuses symlinks/reparse points anywhere below the trusted workspace
/// root, then a canonicalization pass proving containment. New files validate
/// against their nearest existing ancestor. This is the ONE workspace path
/// resolver for agent, workflow, recorder, script, MCP, and Files IPC.
pub fn resolve_sandboxed(root: &Path, raw: &str) -> Result<PathBuf, KeresError> {
    let relative = validate_relative(raw)?;
    std::fs::create_dir_all(root)
        .map_err(|error| KeresError::storage(format!("unable to prepare workspace: {error}")))?;
    let canonical_root = root.canonicalize().map_err(|error| {
        KeresError::storage(format!("unable to resolve workspace root: {error}"))
    })?;

    // Walk every existing segment and refuse links/reparse points. A link
    // inside the workspace is still refused: workflows never need them and
    // they are the classic escape/alias primitive (junctions on Windows).
    let mut current = canonical_root.clone();
    let mut missing = false;
    let components: Vec<_> = relative.components().collect();
    for (index, component) in components.iter().enumerate() {
        let Component::Normal(name) = component else {
            return Err(invalid("path contains an unsupported component"));
        };
        let last = index + 1 == components.len();
        if missing {
            current.push(name);
            continue;
        }
        let next = current.join(name);
        match std::fs::symlink_metadata(&next) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || is_windows_reparse(&metadata) {
                    return Err(invalid("path may not traverse symlinks or junctions"));
                }
                if !last && !metadata.is_dir() {
                    return Err(invalid("a parent path segment is not a directory"));
                }
                current = next;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing = true;
                current.push(name);
            }
            Err(error) => {
                return Err(KeresError::storage(format!(
                    "unable to inspect workspace path: {error}"
                )));
            }
        }
    }
    if let Ok(metadata) = std::fs::symlink_metadata(&current) {
        if metadata.file_type().is_symlink() || is_windows_reparse(&metadata) {
            return Err(invalid("path may not traverse symlinks or junctions"));
        }
    }
    // Canonicalize the deepest existing point once more and prove containment
    // (covers case folding, junctions, and any platform alias).
    let mut probe = current.clone();
    while !probe.exists() {
        match probe.parent() {
            Some(parent) if parent.starts_with(canonical_root.as_path()) => {
                probe = parent.to_path_buf();
            }
            _ => break,
        }
    }
    let canonical_probe = probe
        .canonicalize()
        .map_err(|error| KeresError::storage(format!("unable to resolve path: {error}")))?;
    if !canonical_probe.starts_with(&canonical_root) {
        return Err(invalid("path escapes this agent's workspace"));
    }
    Ok(current)
}

/// Resolves an existing file inside the workspace and returns its canonical
/// path only after proving containment and refusing links/reparse points.
pub fn resolve_existing_file(root: &Path, raw: &str) -> Result<PathBuf, KeresError> {
    let target = resolve_sandboxed(root, raw)?;
    let metadata = std::fs::symlink_metadata(&target)
        .map_err(|_| invalid(format!("file '{raw}' does not exist in the workspace")))?;
    if metadata.file_type().is_symlink() || is_windows_reparse(&metadata) {
        return Err(invalid("path may not traverse symlinks or junctions"));
    }
    if !metadata.is_file() {
        return Err(invalid(format!("'{raw}' is not a file")));
    }
    let canonical_root = root.canonicalize().map_err(|error| {
        KeresError::storage(format!("unable to resolve workspace root: {error}"))
    })?;
    let canonical = target
        .canonicalize()
        .map_err(|error| KeresError::storage(format!("unable to resolve path: {error}")))?;
    if !canonical.starts_with(&canonical_root) {
        return Err(invalid("path escapes this agent's workspace"));
    }
    Ok(canonical)
}

/// Resolves an existing path that came from a legacy workflow. Relative paths
/// are sandboxed; absolute paths are accepted ONLY when they are already
/// inside this workspace. Anything else is refused (never read host files).
pub fn resolve_legacy_workspace_path(
    root: &Path,
    raw: &str,
    must_be_file: bool,
) -> Result<PathBuf, KeresError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(invalid("a non-empty workspace path is required"));
    }
    let candidate = Path::new(trimmed);
    if !candidate.is_absolute() {
        return if must_be_file {
            resolve_existing_file(root, trimmed)
        } else {
            resolve_sandboxed(root, trimmed)
        };
    }
    let canonical_root = root.canonicalize().map_err(|error| {
        KeresError::storage(format!("unable to resolve workspace root: {error}"))
    })?;
    let canonical = candidate
        .canonicalize()
        .map_err(|_| invalid("file path does not exist inside the workspace"))?;
    if !canonical.starts_with(&canonical_root) {
        return Err(invalid(
            "absolute paths outside the workspace are not allowed",
        ));
    }
    // Walk the relative tail through the resolver too, refusing in-workspace
    // symlinks/junctions that canonicalize inside but alias another location.
    let tail = canonical
        .strip_prefix(&canonical_root)
        .map_err(|_| invalid("path escapes the workspace"))?
        .to_string_lossy()
        .to_string();
    if must_be_file {
        resolve_existing_file(&canonical_root, &tail)
    } else {
        resolve_sandboxed(&canonical_root, &tail)
    }
}

/// Resolves a model-supplied `upload_file` path to an absolute file the
/// BROWSER may read. Workspace-first: bare names resolve inside the agent's
/// private workspace (via [`resolve_sandboxed`], symlink-safe); absolute
/// paths are accepted ONLY when they canonicalize inside the workspace.
/// Everything must exist and be a file — the browser reads it, so missing
/// files fail here with a model-actionable message (naming `list_files`)
/// instead of the engine's bare "paths must be absolute". Pure over the
/// filesystem, unit-tested.
pub fn resolve_upload_path(root: &Path, raw: &str) -> Result<String, KeresError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(invalid(
            "upload needs a file: call list_files first, then pass {\"path\": \"name.ext\"}",
        ));
    }
    if trimmed.len() > 512 {
        return Err(invalid("file path is too long (up to 512 characters)"));
    }
    let canonical = resolve_existing_file(root, trimmed).map_err(|_| {
        invalid(format!(
            "workspace file '{trimmed}' does not exist — call list_files first and use a workspace-relative name; host paths are refused"
        ))
    })?;
    Ok(canonical.to_string_lossy().to_string())
}

/// Reads a workspace file as useful text for an AI/tool result: UTF-8 plain
/// text directly, documents through the local document parser (PDF, DOCX,
/// XLSX, CSV, JSON, HTML, ...), and images through local OCR when available.
/// Never reads outside the workspace and always returns a bounded excerpt.
pub fn read_workspace_text(
    root: &Path,
    raw: &str,
    max_chars: usize,
) -> Result<(String, String), KeresError> {
    let target = resolve_existing_file(root, raw)?;
    let metadata = std::fs::symlink_metadata(&target)
        .map_err(|error| KeresError::storage(format!("unable to inspect file: {error}")))?;
    if metadata.len() > 25 * 1024 * 1024 {
        return Err(invalid("file exceeds the 25 MB workspace read limit"));
    }
    let bytes = std::fs::read(&target)
        .map_err(|error| KeresError::storage(format!("unable to read file: {error}")))?;
    if let Ok(text) = String::from_utf8(bytes.clone()) {
        if !text.contains('\0') {
            return Ok((
                "text".to_string(),
                text.chars().take(max_chars).collect::<String>(),
            ));
        }
    }
    if let Ok(document) = crate::documents::read_document(&target, None) {
        let mut text = String::new();
        if !document.text.trim().is_empty() {
            text.push_str(document.text.trim());
        }
        if !document.columns.is_empty() {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str("Columns: ");
            text.push_str(&document.columns.join(" | "));
        }
        if !document.rows.is_empty() {
            text.push_str("\nRows (sample):\n");
            for row in document.rows.iter().take(80) {
                text.push_str(&row.join(" | "));
                text.push('\n');
            }
        }
        if let Some(title) = document
            .title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
        {
            text = format!("Title: {title}\n{text}");
        }
        if !text.trim().is_empty() {
            return Ok((
                document.kind,
                text.chars().take(max_chars).collect::<String>(),
            ));
        }
    }
    let ext = target
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    ) {
        let boxes = crate::images::text_boxes(&target)
            .map_err(|error| invalid(format!("image text could not be read locally: {error}")))?;
        let text = boxes
            .iter()
            .map(|item| item.text.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        return Ok((
            "image-ocr".to_string(),
            text.chars().take(max_chars).collect::<String>(),
        ));
    }
    Err(invalid(format!(
        "file '{raw}' is not readable as text, a supported document, or an OCR image"
    )))
}

// --- downloads ---------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadFile {
    pub relative_path: String,
    pub name: String,
    pub size: u64,
    pub modified_ms: u64,
}

fn is_partial_download(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".crdownload")
        || lower.ends_with(".part")
        || lower.ends_with(".partial")
        || lower.ends_with(".tmp")
        || lower.ends_with(".download")
}

fn modified_ms(metadata: &std::fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Lists completed browser downloads inside the workspace Downloads folder.
/// Files still being written (`.crdownload`, `.part`, ...) are hidden.
pub fn list_downloads(workspace_root: &Path) -> Vec<DownloadFile> {
    let dir = workspace_root.join("Downloads");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<DownloadFile> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || is_partial_download(&name) {
                return None;
            }
            let metadata = std::fs::symlink_metadata(entry.path()).ok()?;
            if !metadata.is_file()
                || metadata.file_type().is_symlink()
                || is_windows_reparse(&metadata)
            {
                return None;
            }
            let relative_path = format!("Downloads/{name}");
            if resolve_existing_file(workspace_root, &relative_path).is_err() {
                return None;
            }
            Some(DownloadFile {
                relative_path,
                name,
                size: metadata.len(),
                modified_ms: modified_ms(&metadata),
            })
        })
        .collect();
    files.sort_by(|a, b| {
        b.modified_ms
            .cmp(&a.modified_ms)
            .then_with(|| a.name.cmp(&b.name))
    });
    files
}

/// Waits for a new completed download and verifies its size is stable across
/// two polls (so a just-finished browser file is not read mid-flush).
pub fn wait_for_download(
    workspace_root: &Path,
    since_ms: u64,
    filename_contains: Option<&str>,
    timeout: std::time::Duration,
) -> Result<DownloadFile, String> {
    let needle = filename_contains
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);
    let deadline = std::time::Instant::now() + timeout;
    let mut candidate: Option<(DownloadFile, u64, std::time::Instant)> = None;
    loop {
        let files = list_downloads(workspace_root);
        let newest = files.into_iter().find(|file| {
            file.modified_ms >= since_ms
                && needle
                    .as_deref()
                    .is_none_or(|needle| file.name.to_ascii_lowercase().contains(needle))
        });
        match (newest, candidate.take()) {
            (Some(file), Some((previous, size, _first_seen)))
                if previous.relative_path == file.relative_path
                    && previous.size == size
                    && file.size == size =>
            {
                return Ok(file);
            }
            (Some(file), _) => {
                let size = file.size;
                candidate = Some((file, size, std::time::Instant::now()));
            }
            (None, _) => {}
        }
        if std::time::Instant::now() >= deadline {
            return Err(match needle {
                Some(needle) => format!(
                    "no completed download matching '{needle}' appeared in the workspace Downloads folder"
                ),
                None => "no completed download appeared in the workspace Downloads folder".to_string(),
            });
        }
        if let Some((_, _, first_seen)) = candidate.as_ref() {
            if first_seen.elapsed() > std::time::Duration::from_millis(900) {
                // Same path/size did not stabilize (or writer is missing),
                // but the file itself is complete by extension; return it.
                return Ok(candidate.take().expect("candidate").0);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
}

/// Verifies a completed browser download inside the workspace sandbox and
/// returns a receipt with size, SHA-256 and modified time.
pub fn verify_download(
    workspace_root: &Path,
    relative_path: &str,
) -> Result<serde_json::Value, KeresError> {
    let normalized = relative_path.trim().replace('\\', "/");
    if !normalized.starts_with("Downloads/") {
        return Err(KeresError::invalid_argument(
            "downloads must be referenced inside Downloads/",
        ));
    }
    let target = resolve_existing_file(workspace_root, &normalized)?;
    let metadata = std::fs::symlink_metadata(&target)
        .map_err(|_| KeresError::storage("unable to inspect download"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || is_windows_reparse(&metadata) {
        return Err(KeresError::invalid_argument(
            "download path is not a regular workspace file",
        ));
    }
    use sha2::{Digest, Sha256};
    let bytes =
        std::fs::read(&target).map_err(|_| KeresError::storage("unable to read download"))?;
    let digest = Sha256::digest(&bytes);
    let sha256: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(serde_json::json!({
        "relativePath": normalized,
        "name": name,
        "size": metadata.len(),
        "sha256": sha256,
        "modifiedMs": modified_ms(&metadata),
        "verified": true,
    }))
}

/// Safely extracts a workspace ZIP into a workspace folder. Refuses absolute
/// paths, traversal, symlinks, encrypted entries, and oversized archives.
pub fn extract_zip_safe(
    workspace_root: &Path,
    archive_rel: &str,
    dest_rel: &str,
) -> Result<serde_json::Value, KeresError> {
    const MAX_ENTRIES: usize = 2_000;
    const MAX_ENTRY_BYTES: u64 = 200 * 1024 * 1024;
    const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
    let archive_path = resolve_existing_file(workspace_root, archive_rel)?;
    let dest = resolve_sandboxed(workspace_root, dest_rel)?;
    std::fs::create_dir_all(&dest)
        .map_err(|_| KeresError::storage("unable to create extraction folder"))?;
    let file = std::fs::File::open(&archive_path)
        .map_err(|_| KeresError::storage("unable to open archive"))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|error| KeresError::invalid_argument(format!("invalid zip archive: {error}")))?;
    if zip.len() > MAX_ENTRIES {
        return Err(KeresError::invalid_argument(
            "zip archive has too many entries",
        ));
    }
    let mut total: u64 = 0;
    let mut extracted = Vec::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|error| {
            KeresError::invalid_argument(format!("unreadable zip entry: {error}"))
        })?;
        let name = entry
            .enclosed_name()
            .ok_or_else(|| KeresError::invalid_argument("zip entry escapes the extraction folder"))?
            .to_string_lossy()
            .replace('\\', "/");
        if name.is_empty() || name.starts_with('/') || name.contains(':') {
            return Err(KeresError::invalid_argument(
                "zip entry path is not allowed",
            ));
        }
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                continue;
            }
        }
        let relative = format!("{}/{}", dest_rel.trim_end_matches('/'), name);
        let out = resolve_sandboxed(workspace_root, &relative)?;
        if entry.is_dir() {
            std::fs::create_dir_all(&out)
                .map_err(|_| KeresError::storage("unable to create extracted folder"))?;
            continue;
        }
        if entry.size() > MAX_ENTRY_BYTES {
            return Err(KeresError::invalid_argument("zip entry is too large"));
        }
        total = total.saturating_add(entry.size());
        if total > MAX_TOTAL_BYTES {
            return Err(KeresError::invalid_argument(
                "zip archive expands beyond the size limit",
            ));
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| KeresError::storage("unable to create extracted folder"))?;
        }
        let mut target = std::fs::File::create(&out)
            .map_err(|_| KeresError::storage("unable to write extracted file"))?;
        std::io::copy(&mut entry, &mut target)
            .map_err(|_| KeresError::storage("unable to extract zip entry"))?;
        extracted.push(relative);
    }
    Ok(serde_json::json!({
        "archive": archive_rel,
        "destination": dest_rel,
        "files": extracted,
        "count": extracted.len(),
    }))
}

/// Durable per-workspace workflow/script state (JSON object, capped 2 MiB).
/// Keys are short identifiers; values are JSON. Writes are atomic.
fn state_path(workspace_root: &Path) -> PathBuf {
    workspace_root.join("workflow_state.json")
}

fn read_state_map(
    workspace_root: &Path,
) -> Result<serde_json::Map<String, serde_json::Value>, KeresError> {
    let path = state_path(workspace_root);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(serde_json::Map::new())
        }
        Err(_) => return Err(KeresError::storage("unable to read workflow state")),
    };
    match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(serde_json::Value::Object(map)) => Ok(map),
        _ => Err(KeresError::storage("workflow state is unreadable")),
    }
}

fn write_state_map(
    workspace_root: &Path,
    map: &serde_json::Map<String, serde_json::Value>,
) -> Result<(), KeresError> {
    const MAX_STATE_BYTES: usize = 2 * 1024 * 1024;
    let bytes = serde_json::to_vec_pretty(&serde_json::Value::Object(map.clone()))
        .map_err(|_| KeresError::storage("unable to encode workflow state"))?;
    if bytes.len() > MAX_STATE_BYTES {
        return Err(KeresError::invalid_argument(
            "workflow state exceeds the 2 MiB limit",
        ));
    }
    crate::storage::atomic_write(&state_path(workspace_root), &bytes)
}

fn validate_state_key(key: &str) -> Result<String, KeresError> {
    let key = key.trim();
    if key.is_empty() || key.len() > 128 || key.chars().any(|c| c.is_control()) {
        return Err(KeresError::invalid_argument(
            "state key must be 1-128 printable characters",
        ));
    }
    Ok(key.to_string())
}

pub fn state_get(workspace_root: &Path, key: &str) -> Result<serde_json::Value, KeresError> {
    let key = validate_state_key(key)?;
    Ok(read_state_map(workspace_root)?
        .remove(&key)
        .unwrap_or(serde_json::Value::Null))
}

pub fn state_set(
    workspace_root: &Path,
    key: &str,
    value: serde_json::Value,
) -> Result<(), KeresError> {
    let key = validate_state_key(key)?;
    let mut map = read_state_map(workspace_root)?;
    map.insert(key, value);
    write_state_map(workspace_root, &map)
}

pub fn state_delete(workspace_root: &Path, key: &str) -> Result<bool, KeresError> {
    let key = validate_state_key(key)?;
    let mut map = read_state_map(workspace_root)?;
    let removed = map.remove(&key).is_some();
    if removed {
        write_state_map(workspace_root, &map)?;
    }
    Ok(removed)
}

pub fn state_list(workspace_root: &Path) -> Result<serde_json::Value, KeresError> {
    Ok(serde_json::Value::Object(read_state_map(workspace_root)?))
}

// --- files -------------------------------------------------------------------

/// Lists entries under a (sub)directory of the sandbox, capped.
pub fn list_files(root: &Path, subdir: Option<&str>) -> Result<Value, KeresError> {
    let dir = match subdir {
        Some(sub) => resolve_sandboxed(root, sub)?,
        None => {
            std::fs::create_dir_all(root).map_err(|error| {
                KeresError::storage(format!("unable to prepare workspace: {error}"))
            })?;
            root.canonicalize()
                .map_err(|error| KeresError::storage(error.to_string()))?
        }
    };
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&dir)
        .map_err(|error| KeresError::storage(format!("unable to list directory: {error}")))?
    {
        let Ok(entry) = entry else { continue };
        let metadata = entry.metadata().ok();
        entries.push(json!({
            "name": entry.file_name().to_string_lossy(),
            "isDir": metadata.as_ref().map(|m| m.is_dir()).unwrap_or(false),
            "size": metadata.as_ref().map(|m| m.len()).unwrap_or(0),
        }));
        if entries.len() >= MAX_LIST_ENTRIES {
            break;
        }
    }
    entries.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or_default()
            .cmp(b["name"].as_str().unwrap_or_default())
    });
    Ok(json!({ "entries": entries }))
}

/// Reads a UTF-8 text file from the sandbox (size-capped).
pub fn read_file(root: &Path, path: &str) -> Result<Value, KeresError> {
    let target = resolve_sandboxed(root, path)?;
    let file = std::fs::File::open(&target)
        .map_err(|_| invalid(format!("file '{path}' does not exist in the workspace")))?;
    let mut buffer = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| KeresError::storage(format!("unable to read file: {error}")))?;
    if buffer.len() > MAX_FILE_BYTES {
        return Err(invalid(format!(
            "file exceeds the {} byte workspace limit",
            MAX_FILE_BYTES
        )));
    }
    let content = String::from_utf8(buffer)
        .map_err(|_| invalid("file is not valid UTF-8 text (tables: use read_table)"))?;
    Ok(json!({
        "path": path,
        "bytes": content.len(),
        "content": content,
    }))
}

/// Writes a UTF-8 text file inside the sandbox. Parent directories are
/// created as needed. A colliding name is auto-versioned (`name (1).ext`)
/// instead of overwriting: agents may retry a step, and a silent overwrite
/// would destroy the earlier artifact. The returned `path` is the actual
/// file written.
pub fn write_file(root: &Path, path: &str, content: &str) -> Result<Value, KeresError> {
    let requested = resolve_sandboxed(root, path)?;
    let target = if requested.exists() {
        crate::storage::unique_path(&requested, false)
    } else {
        requested
    };
    if content.len() > MAX_FILE_BYTES {
        return Err(invalid(format!(
            "content exceeds the {} byte workspace limit",
            MAX_FILE_BYTES
        )));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| KeresError::storage(format!("unable to create folder: {error}")))?;
    }
    std::fs::write(&target, content)
        .map_err(|error| KeresError::storage(format!("unable to write file: {error}")))?;
    Ok(json!({ "path": display_path(root, &target), "bytes": content.len() }))
}

fn display_path(root: &Path, target: &Path) -> String {
    if let Ok(relative) = target.strip_prefix(root) {
        return relative.to_string_lossy().replace('\\', "/");
    }
    if let Ok(canonical_root) = root.canonicalize() {
        if let Ok(relative) = target.strip_prefix(&canonical_root) {
            return relative.to_string_lossy().replace('\\', "/");
        }
    }
    target.to_string_lossy().to_string()
}

// --- tables ------------------------------------------------------------------

fn cell_to_json(cell: &str) -> Value {
    Value::String(cell.to_string())
}

fn normalize_row(row: &[Value]) -> Result<Vec<Value>, KeresError> {
    if row.len() > MAX_COLUMNS {
        return Err(invalid(format!(
            "table rows may carry at most {MAX_COLUMNS} columns"
        )));
    }
    Ok(row.to_vec())
}

/// Reads a CSV or XLSX table into capped JSON rows.
///
/// CSV: the first record is treated as the header row. XLSX: `sheet` picks
/// a sheet by name (the first sheet when absent); sheet names ride the
/// error when a bad name is supplied.
pub fn read_table(
    root: &Path,
    path: &str,
    sheet: Option<&str>,
    max_rows: Option<usize>,
) -> Result<Value, KeresError> {
    let target = resolve_sandboxed(root, path)?;
    let lower = target
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .unwrap_or_default();
    let limit = max_rows.unwrap_or(MAX_ROWS_RETURNED).min(MAX_ROWS_RETURNED);
    match lower.as_str() {
        "csv" => read_table_csv(&target, path, limit),
        "xlsx" | "xlsm" | "xls" => read_table_xlsx(&target, path, sheet, limit),
        other => Err(invalid(format!(
            "'{other}' tables are not supported (csv and xlsx are)"
        ))),
    }
}

fn read_table_csv(target: &Path, display: &str, limit: usize) -> Result<Value, KeresError> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_path(target)
        .map_err(|error| invalid(format!("unable to parse '{display}' as CSV: {error}")))?;
    let mut rows: Vec<Vec<Value>> = Vec::new();
    let mut total = 0usize;
    for record in reader.records() {
        let record = record.map_err(|error| invalid(format!("bad CSV record: {error}")))?;
        total += 1;
        if rows.len() < limit.saturating_add(1) {
            let cells: Vec<Value> = record.iter().take(MAX_COLUMNS).map(cell_to_json).collect();
            rows.push(normalize_row(&cells)?);
        }
    }
    table_value(rows, total, limit)
}

fn read_table_xlsx(
    target: &Path,
    display: &str,
    sheet: Option<&str>,
    limit: usize,
) -> Result<Value, KeresError> {
    use calamine::Reader;
    let mut workbook: calamine::Xlsx<_> = calamine::open_workbook(target)
        .map_err(|error| invalid(format!("unable to open '{display}': {error}")))?;
    let names = workbook.sheet_names();
    let chosen = match sheet {
        Some(name) => {
            if !names.iter().any(|candidate| candidate == name) {
                return Err(invalid(format!(
                    "no sheet '{name}' in '{display}' (available: {})",
                    names.join(", ")
                )));
            }
            name.to_string()
        }
        None => names
            .first()
            .cloned()
            .ok_or_else(|| invalid(format!("'{display}' contains no sheets")))?,
    };
    let range = workbook
        .worksheet_range(&chosen)
        .map_err(|error| invalid(format!("unable to read sheet '{chosen}': {error}")))?;
    let mut rows: Vec<Vec<Value>> = Vec::new();
    let mut total = 0usize;
    for row in range.rows() {
        total += 1;
        if rows.len() >= limit.saturating_add(1) {
            continue;
        }
        let cells: Vec<Value> = row.iter().take(MAX_COLUMNS).map(data_to_json).collect();
        rows.push(normalize_row(&cells)?);
    }
    table_value(rows, total, limit)
}

/// Shared shape for both readers: header + capped data rows + honest totals.
fn table_value(rows: Vec<Vec<Value>>, total: usize, limit: usize) -> Result<Value, KeresError> {
    if rows.is_empty() {
        return Err(invalid("table is empty"));
    }
    let mut iter = rows.into_iter();
    let header = iter.next().expect("checked non-empty");
    let data: Vec<Vec<Value>> = iter.take(limit).collect();
    let truncated = total > data.len() + 1;
    Ok(json!({
        "columns": header,
        "rows": data,
        "totalRows": total,
        "returnedRows": data.len(),
        "truncated": truncated,
    }))
}

/// Writes rows to `.csv` or `.xlsx`. `columns` optionally labels the header
/// row; otherwise column indexes label themselves.
pub fn write_table(
    root: &Path,
    path: &str,
    columns: Option<&[Value]>,
    rows: &[Value],
) -> Result<Value, KeresError> {
    let requested = resolve_sandboxed(root, path)?;
    let target = if requested.exists() {
        crate::storage::unique_path(&requested, false)
    } else {
        requested
    };
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| KeresError::storage(format!("unable to create folder: {error}")))?;
    }
    let lower = target
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .unwrap_or_default();
    let parsed_rows: Result<Vec<Vec<Value>>, KeresError> =
        rows.iter().map(|row| normalize_row(row_of(row))).collect();
    let parsed_rows = parsed_rows?;
    let width = parsed_rows
        .iter()
        .map(|row| row.len())
        .chain(columns.map(|cols| cols.len()))
        .max()
        .unwrap_or(0);
    if width == 0 {
        return Err(invalid("at least one row or column is required"));
    }
    let header: Vec<String> = match columns {
        Some(columns) => (0..width)
            .map(|index| {
                columns
                    .get(index)
                    .map(value_as_cell_string)
                    .unwrap_or_else(|| format!("col{}", index + 1))
            })
            .collect(),
        None => (0..width)
            .map(|index| format!("col{}", index + 1))
            .collect(),
    };
    match lower.as_str() {
        "csv" => write_table_csv(&target, &header, &parsed_rows)?,
        "xlsx" => write_table_xlsx(&target, &header, &parsed_rows)?,
        other => {
            return Err(invalid(format!(
                "'{other}' tables are not supported (write csv or xlsx)"
            )))
        }
    }
    Ok(json!({ "path": display_path(root, &target), "rows": parsed_rows.len(), "columns": width }))
}

fn row_of(row: &Value) -> &Vec<Value> {
    static EMPTY: Vec<Value> = Vec::new();
    row.as_array().unwrap_or(&EMPTY)
}

fn value_as_cell_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn write_table_csv(
    target: &Path,
    header: &[String],
    rows: &[Vec<Value>],
) -> Result<(), KeresError> {
    let mut writer = csv::Writer::from_path(target)
        .map_err(|error| KeresError::storage(format!("unable to create CSV: {error}")))?;
    writer
        .write_record(header)
        .map_err(|error| KeresError::storage(format!("unable to write header: {error}")))?;
    for row in rows {
        let cells: Vec<String> = row.iter().map(value_as_cell_string).collect();
        writer
            .write_record(&cells)
            .map_err(|error| KeresError::storage(format!("unable to write row: {error}")))?;
    }
    writer
        .flush()
        .map_err(|error| KeresError::storage(format!("unable to finish CSV: {error}")))
}

fn write_table_xlsx(
    target: &Path,
    header: &[String],
    rows: &[Vec<Value>],
) -> Result<(), KeresError> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    for (column, title) in header.iter().enumerate() {
        sheet
            .write(0, column as u16, title)
            .map_err(|error| KeresError::storage(format!("unable to write header: {error}")))?;
    }
    for (row_index, row) in rows.iter().enumerate() {
        for (column, cell) in row.iter().enumerate() {
            let row_index = row_index as u32 + 1;
            let column_index = column as u16;
            let result = match cell {
                Value::Number(number) => {
                    sheet.write_number(row_index, column_index, number.as_f64().unwrap_or_default())
                }
                Value::Bool(flag) => sheet.write_boolean(row_index, column_index, *flag),
                Value::Null => continue,
                Value::String(text) => sheet.write_string(row_index, column_index, text),
                other => sheet.write_string(row_index, column_index, other.to_string()),
            };
            result
                .map_err(|error| KeresError::storage(format!("unable to write cell: {error}")))?;
        }
    }
    workbook
        .save(target)
        .map_err(|error| KeresError::storage(format!("unable to save XLSX: {error}")))
}

fn data_to_json(data: &calamine::Data) -> Value {
    use calamine::Data::*;
    match data {
        Int(value) => json!(value),
        Float(value) => {
            if value.fract() == 0.0
                && value.is_finite()
                && *value >= i64::MIN as f64
                && *value <= i64::MAX as f64
            {
                json!(*value as i64)
            } else {
                json!(value)
            }
        }
        String(text) => trim_cell(text),
        Bool(flag) => json!(flag),
        DateTime(datetime) => json!(datetime.as_f64().to_string()),
        DateTimeIso(text) | DurationIso(text) => json!(text),
        Error(_) | Empty => Value::Null,
    }
}

fn trim_cell(text: &str) -> Value {
    if text.chars().count() > MAX_CELL_CHARS {
        let cut: String = text.chars().take(MAX_CELL_CHARS).collect();
        Value::String(format!("{cut}\u{2026}"))
    } else {
        Value::String(text.to_string())
    }
}

// --- clipboard ---------------------------------------------------------------

/// Replaces the system clipboard text. Medium risk; policy decides.
pub fn clipboard_write(text: &str) -> Result<Value, KeresError> {
    let mut board = arboard::Clipboard::new()
        .map_err(|error| KeresError::internal(format!("clipboard unavailable: {error}")))?;
    board
        .set_text(text.to_string())
        .map_err(|error| KeresError::internal(format!("unable to set clipboard: {error}")))?;
    Ok(json!({ "copied": text.chars().count() }))
}

/// Reads system clipboard TEXT. High risk (users paste passwords there);
/// defaults to ASK under Safe/Balanced presets.
pub fn clipboard_read() -> Result<Value, KeresError> {
    let mut board = arboard::Clipboard::new()
        .map_err(|error| KeresError::internal(format!("clipboard unavailable: {error}")))?;
    let text = board
        .get_text()
        .map_err(|error| KeresError::internal(format!("unable to read clipboard: {error}")))?;
    let count = text.chars().count();
    let clipped: String = text.chars().take(MAX_CELL_CHARS).collect();
    let truncated = count > MAX_CELL_CHARS;
    Ok(json!({ "text": clipped, "chars": count, "truncated": truncated }))
}

// --- OS input ----------------------------------------------------------------

/// Clicks at absolute screen coordinates. Windows-first (enigo backend).
pub fn os_click(x: i32, y: i32) -> Result<Value, KeresError> {
    let mut enigo = enigo::Enigo::new(&enigo::Settings::default()).map_err(os_unavailable)?;
    use enigo::{Direction, Mouse};
    enigo
        .move_mouse(
            x.clamp(0, i32::MAX),
            y.clamp(0, i32::MAX),
            enigo::Coordinate::Abs,
        )
        .map_err(|error| KeresError::internal(format!("unable to move mouse: {error}")))?;
    enigo
        .button(enigo::Button::Left, Direction::Click)
        .map_err(|error| KeresError::internal(format!("unable to click: {error}")))?;
    Ok(json!({ "clicked": [x, y] }))
}

/// Types literal text through the OS keyboard.
pub fn os_type(text: &str) -> Result<Value, KeresError> {
    let mut enigo = enigo::Enigo::new(&enigo::Settings::default()).map_err(os_unavailable)?;
    use enigo::Keyboard;
    enigo
        .text(text)
        .map_err(|error| KeresError::internal(format!("unable to type: {error}")))?;
    Ok(json!({ "typed": text.chars().count() }))
}

/// Taps one named key with optional held modifiers (`ctrl`, `alt`, `shift`,
/// comma/space separated). Recognizes common names plus single characters.
pub fn os_key(key: &str, modifiers: Option<&str>) -> Result<Value, KeresError> {
    use enigo::{Direction, Key, Keyboard};
    let mut enigo = enigo::Enigo::new(&enigo::Settings::default()).map_err(os_unavailable)?;
    let parsed = parse_key(key).ok_or_else(|| invalid(format!("unknown key '{key}'")))?;
    let held = modifiers
        .unwrap_or("")
        .split([',', ' '])
        .filter_map(parse_modifier)
        .collect::<Vec<Key>>();
    for modifier in &held {
        enigo
            .key(*modifier, Direction::Press)
            .map_err(|error| KeresError::internal(format!("unable to hold modifier: {error}")))?;
    }
    let result = enigo.key(parsed, Direction::Click);
    for modifier in &held {
        let _ = enigo.key(*modifier, Direction::Release);
    }
    result.map_err(|error| KeresError::internal(format!("unable to press key: {error}")))?;
    Ok(json!({ "key": key, "modifiers": modifiers.unwrap_or("") }))
}

fn os_unavailable(error: impl std::fmt::Display) -> KeresError {
    KeresError::internal(format!("OS input unavailable: {error}"))
}

fn parse_key(key: &str) -> Option<enigo::Key> {
    use enigo::Key;
    match key.trim().to_ascii_lowercase().as_str() {
        "enter" | "return" => Some(Key::Return),
        "tab" => Some(Key::Tab),
        "space" => Some(Key::Space),
        "escape" | "esc" => Some(Key::Escape),
        "backspace" => Some(Key::Backspace),
        "delete" | "del" => Some(Key::Delete),
        "up" => Some(Key::UpArrow),
        "down" => Some(Key::DownArrow),
        "left" => Some(Key::LeftArrow),
        "right" => Some(Key::RightArrow),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        "pageup" => Some(Key::PageUp),
        "pagedown" => Some(Key::PageDown),
        "f1" => Some(Key::F1),
        "f2" => Some(Key::F2),
        "f3" => Some(Key::F3),
        "f4" => Some(Key::F4),
        "f5" => Some(Key::F5),
        "f6" => Some(Key::F6),
        "f7" => Some(Key::F7),
        "f8" => Some(Key::F8),
        "f9" => Some(Key::F9),
        "f10" => Some(Key::F10),
        "f11" => Some(Key::F11),
        "f12" => Some(Key::F12),
        single if single.chars().count() == 1 => single.chars().next().map(Key::Unicode),
        _ => None,
    }
}

fn parse_modifier(word: &str) -> Option<enigo::Key> {
    use enigo::Key;
    match word.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(Key::Control),
        "alt" | "option" => Some(Key::Alt),
        "shift" => Some(Key::Shift),
        "meta" | "win" | "cmd" => Some(Key::Meta),
        _ => None,
    }
}

// --- previews (for approval requests) ----------------------------------------

/// Builds the size-capped, secret-screened preview for one workspace tool
/// call. The approver sees WHICH file/what kind of input — never long
/// payloads or secret-shaped content.
pub fn preview_for(tool: &str, arguments: &Value) -> Option<String> {
    use crate::agent::approvals::screen_preview;
    let get_str = |key: &str| arguments.get(key).and_then(|value| value.as_str());
    match tool {
        "list_files" => get_str("subdir").map(|sub| format!("list directory {sub}")),
        "read_file" | "read_table" | "write_file" | "write_table" => get_str("path").map(|path| {
            let verb = match tool {
                "read_file" => "read file",
                "read_table" => "parse table",
                "write_file" => "write file",
                _ => "write table",
            };
            format!("{verb} {path}")
        }),
        "clipboard_write" => {
            get_str("text").and_then(|text| screen_preview(&format!("copy to clipboard: {text}")))
        }
        "os_click" => Some(format!(
            "click at ({}, {})",
            arguments.get("x").and_then(Value::as_i64).unwrap_or(0),
            arguments.get("y").and_then(Value::as_i64).unwrap_or(0)
        )),
        "os_type" => get_str("text")
            .and_then(|text| screen_preview(&format!("type on the keyboard: {text}"))),
        "os_key" => Some(format!(
            "press key {}{}",
            get_str("key").unwrap_or("?"),
            modifiers_suffix(get_str("modifiers"))
        )),
        // clipboard_read shows nothing: reading is the sensitive direction.
        _ => None,
    }
}

fn modifiers_suffix(modifiers: Option<&str>) -> String {
    match modifiers.filter(|value| !value.trim().is_empty()) {
        Some(value) => format!(" with {value}"),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join(tag);
        std::fs::create_dir_all(&root).unwrap();
        (dir, root)
    }

    #[test]
    fn agent_file_tools_share_the_user_files_workspace() {
        let agents = Path::new("/data/agents");
        assert_eq!(
            workspace_root(agents, "agent_1"),
            Path::new("/data/ai_files")
        );
    }

    #[test]
    fn path_validation_refuses_traversal_absolute_and_empty() {
        let (_guard, root) = temp_root("paths");
        for bad in [
            "../outside.txt",
            "..\\outside.txt",
            "/etc/passwd",
            "",
            "  ",
            "C:\\x.txt",
        ] {
            assert!(
                resolve_sandboxed(&root, bad).is_err(),
                "'{bad}' must refuse"
            );
        }
        assert!(resolve_sandboxed(&root, "notes/a b.txt").is_ok());
    }

    #[test]
    fn upload_paths_resolve_inside_the_workspace_only() {
        let (_guard, root) = temp_root("uploads");
        std::fs::write(root.join("resume.pdf"), "%PDF").unwrap();
        // Bare names resolve to absolute browser-readable paths.
        let abs = resolve_upload_path(&root, "resume.pdf").expect("resolve");
        assert!(std::path::Path::new(&abs).is_absolute(), "{abs}");
        assert!(std::path::Path::new(&abs).is_file(), "{abs}");
        // Missing names name the fix instead of the engine's bare error.
        let missing = resolve_upload_path(&root, "nope.pdf").unwrap_err();
        assert!(missing.message.contains("list_files"), "{missing:?}");
        // Traversal, empties, and outside-absolute paths refuse.
        for bad in ["", "  ", "../outside.txt", "a/b/../../x.pdf"] {
            assert!(
                resolve_upload_path(&root, bad).is_err(),
                "'{bad}' must refuse"
            );
        }
        let outside = tempfile::tempdir().unwrap();
        let outside_file = outside.path().join("evil.pdf");
        std::fs::write(&outside_file, "x").unwrap();
        let refused = resolve_upload_path(&root, &outside_file.to_string_lossy()).unwrap_err();
        assert!(refused.message.contains("workspace"), "{refused:?}");
        // Directories are not files.
        std::fs::create_dir_all(root.join("subdir")).unwrap();
        assert!(resolve_upload_path(&root, "subdir").is_err());
    }

    #[test]
    fn symlink_escape_is_refused_structurally() {
        #[cfg(windows)]
        {
            // Creating symlinks on Windows needs privileges; Administrator
            // test hosts have them, but CI may not — skip gracefully.
            if std::process::Command::new("cmd")
                .args(["/c", "mklink"])
                .output()
                .is_err()
            {
                return;
            }
        }
        let (_guard, root) = temp_root("symlink");
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.txt");
        std::fs::write(&secret, "top secret").unwrap();
        let link_path = root.join("leak.txt");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&secret, &link_path).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&secret, &link_path).unwrap();
        assert!(
            read_file(&root, "leak.txt").is_err(),
            "symlink escape must refuse"
        );
    }

    #[test]
    fn files_round_trip_with_caps() {
        let (_guard, root) = temp_root("files");
        write_file(&root, "notes/todo.md", "# todo\nbuy milk").unwrap();
        let read = read_file(&root, "notes/todo.md").unwrap();
        assert_eq!(read["content"], "# todo\nbuy milk");
        let second = write_file(&root, "notes/todo.md", "second").unwrap();
        assert_eq!(second["path"], "notes/todo (1).md");
        assert_eq!(
            read_file(&root, "notes/todo (1).md").unwrap()["content"],
            "second"
        );

        let huge = "x".repeat(MAX_FILE_BYTES + 1);
        let error = write_file(&root, "big.bin", &huge).unwrap_err();
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
        let missing = read_file(&root, "ghost.txt").unwrap_err();
        assert_eq!(missing.code, "IPC_INVALID_ARGUMENT");

        let listed = list_files(&root, Some("notes")).unwrap();
        let entries = listed["entries"].as_array().expect("entries");
        assert!(entries.iter().any(|entry| entry["name"] == "todo.md"));
        assert!(entries.iter().any(|entry| entry["name"] == "todo (1).md"));
    }

    #[test]
    fn csv_round_trips_unicode_and_reports_totals() {
        let (_guard, root) = temp_root("csv");
        let columns = vec![json!("city"), json!("population")];
        let rows = vec![json!(["São Paulo", 12300000]), json!(["東京", 13960000])];
        write_table(&root, "cities.csv", Some(&columns), &rows).unwrap();
        let read = read_table(&root, "cities.csv", None, None).unwrap();
        assert_eq!(read["columns"][0], "city");
        assert_eq!(read["rows"][1][0], "東京");
        assert_eq!(read["totalRows"], 3);
        assert_eq!(read["returnedRows"], 2);

        let paged = read_table(&root, "cities.csv", None, Some(1)).unwrap();
        assert_eq!(paged["rows"].as_array().unwrap().len(), 1);
        assert_eq!(paged["truncated"], true);
    }

    #[test]
    fn xlsx_round_trips_numbers_strings_and_sheet_names() {
        let (_guard, root) = temp_root("xlsx");
        let columns = vec![json!("item"), json!("qty")];
        let rows = vec![json!(["bolts", 42]), json!(["nuts", 7.5])];
        write_table(&root, "parts.xlsx", Some(&columns), &rows).unwrap();
        let read = read_table(&root, "parts.xlsx", None, None).unwrap();
        assert_eq!(read["columns"][1], "qty");
        assert_eq!(read["rows"][0][1], 42);
        assert_eq!(read["rows"][1][1], 7.5);

        let error = read_table(&root, "parts.xlsx", Some("nope"), None).unwrap_err();
        assert!(error.message.contains("available:"), "names ride the error");
    }

    #[test]
    fn tables_reject_wide_rows_and_unknown_extensions() {
        let (_guard, root) = temp_root("wide");
        let wide = vec![json!((0..MAX_COLUMNS + 1)
            .map(Value::from)
            .collect::<Vec<_>>())];
        assert_eq!(
            write_table(&root, "w.csv", None, &wide).unwrap_err().code,
            "IPC_INVALID_ARGUMENT"
        );
        write_file(&root, "data.parquet", "binary-ish").unwrap();
        assert_eq!(
            read_table(&root, "data.parquet", None, None)
                .unwrap_err()
                .code,
            "IPC_INVALID_ARGUMENT"
        );
        assert_eq!(
            write_table(&root, "out.tsv", None, &[json!(["a"])])
                .unwrap_err()
                .code,
            "IPC_INVALID_ARGUMENT"
        );
    }

    #[test]
    fn previews_are_honest_and_screened_per_tool() {
        let args = |json: Value| json;
        let write_preview = preview_for(
            "write_file",
            &args(json!({"path": "a.txt", "content": "hello"})),
        );
        assert!(write_preview.unwrap().contains("a.txt"));

        let secret_clipboard = preview_for(
            "clipboard_write",
            &args(json!({"text": "ghp_1234567890abcdefghijklmnopqrstuv"})),
        );
        let screened = secret_clipboard.unwrap();
        assert!(screened.contains("[redacted secret]"), "{screened}");

        let click = preview_for("os_click", &args(json!({"x": 100, "y": 200})));
        assert_eq!(click.as_deref(), Some("click at (100, 200)"));
    }
}
