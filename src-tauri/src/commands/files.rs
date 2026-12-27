//! Saved-files browser IPC: one rooted tree (the AI workspace) with plain
//! operations — list, new folder, rename, delete, read text. The frontend
//! never sends absolute paths: it sends a root-relative `rel`, and every
//! command canonicalizes and proves containment before touching disk, so
//! `..` escapes and symlinks can never leave the workspace.

use std::io::Read;
use std::path::{Path, PathBuf};

use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;
use crate::storage::unique_path;

/// AI workspace root: every file the recorder, the AI, uploads, and Script
/// steps manage. One authoritative root (`StoragePaths::ai_files_dir`) so a
/// file a script writes is the same file the user sees on the Files page.
fn workspace_root(state: &State<'_, AppState>) -> Result<PathBuf, KeresErrorDto> {
    let root = state.workspace().storage.ai_files_dir.clone();
    std::fs::create_dir_all(&root).map_err(|e| {
        KeresErrorDto::from(KeresError::storage(format!(
            "unable to open the saved-files workspace: {e}"
        )))
    })?;
    Ok(root)
}

/// Joins a frontend-supplied relative path onto the root and proves the
/// canonical result stays inside (or is) the canonical root. Absolute
/// `rel`s are refused outright — the frontend has no business naming disk
/// locations. Pure filesystem checks, no writes except root creation above.
fn resolve_in_root(root: &Path, rel: &str) -> Result<PathBuf, KeresErrorDto> {
    std::fs::create_dir_all(root).map_err(|error| {
        KeresErrorDto::from(KeresError::storage(format!(
            "unable to open the saved-files workspace: {error}"
        )))
    })?;
    if rel.trim().is_empty() {
        return root
            .canonicalize()
            .map_err(|_| KeresErrorDto::from(KeresError::internal("workspace unavailable")));
    }
    // Delegate to the single hardened resolver used by workflows, scripts,
    // AI steps, and MCP. No second weaker path implementation here.
    crate::agent::workspace::resolve_sandboxed(root, rel).map_err(KeresErrorDto::from)
}

/// Validates a single file/folder name: no separators, no dot-names, sane
/// length. Pure.
fn check_name(name: &str) -> Result<String, KeresErrorDto> {
    let trimmed = name.trim().to_string();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "name must be 1–128 characters",
        )));
    }
    if trimmed == "."
        || trimmed == ".."
        || trimmed.contains(['/', '\\'])
        || trimmed.contains(':')
        || trimmed.chars().any(char::is_control)
        || trimmed.ends_with(' ')
        || trimmed.ends_with('.')
    {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "name contains characters that are not allowed in the workspace",
        )));
    }
    if trimmed
        .to_ascii_uppercase()
        .split('.')
        .next()
        .is_some_and(|stem| {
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
        })
    {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "name is reserved by the operating system",
        )));
    }
    Ok(trimmed)
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntryDto {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_ms: u64,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesListDto {
    /// Canonical display path, root-relative (`""` = workspace root).
    pub rel: String,
    pub entries: Vec<FileEntryDto>,
}

fn modified_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn human_files_list(
    state: State<'_, AppState>,
    rel: Option<String>,
) -> Result<FilesListDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let rel = rel.unwrap_or_default();
    let dir = resolve_in_root(&root, &rel)?;
    if !dir.is_dir() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "not a folder",
        )));
    }
    let mut entries: Vec<FileEntryDto> = Vec::new();
    let listing = std::fs::read_dir(&dir).map_err(|e| {
        KeresErrorDto::from(KeresError::storage(format!("cannot list folder: {e}")))
    })?;
    for entry in listing.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let meta = entry.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        entries.push(FileEntryDto {
            name,
            is_dir,
            size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
            modified_ms: meta.as_ref().map(modified_ms).unwrap_or(0),
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    // Display rel: recompute from the canonical dir so `a/../b` inputs
    // echo back clean.
    let root_canon = root
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::internal("workspace unavailable")))?;
    let dir_canon = dir
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::internal("folder unavailable")))?;
    let display = dir_canon
        .strip_prefix(&root_canon)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    Ok(FilesListDto {
        rel: display,
        entries,
    })
}

#[tauri::command]
pub fn human_files_mkdir(
    state: State<'_, AppState>,
    rel: Option<String>,
    name: String,
) -> Result<FilesListDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let parent = resolve_in_root(&root, rel.as_deref().unwrap_or(""))?;
    let name = check_name(&name)?;
    // Contained by construction: `parent` is proven inside, and `name`
    // cannot hold separators or dot-hops.
    let dir = parent.join(&name);
    std::fs::create_dir_all(&dir).map_err(|e| {
        KeresErrorDto::from(KeresError::storage(format!("cannot create folder: {e}")))
    })?;
    let root_canon = root
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::internal("workspace unavailable")))?;
    let display = parent
        .canonicalize()
        .ok()
        .and_then(|p| p.strip_prefix(&root_canon).ok().map(|s| s.to_path_buf()))
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    human_files_list(state, Some(display))
}

#[tauri::command]
pub fn human_files_rename(
    state: State<'_, AppState>,
    rel: String,
    new_name: String,
) -> Result<FilesListDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    if !target.exists() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "file not found",
        )));
    }
    let new_name = check_name(&new_name)?;
    let parent = target
        .parent()
        .ok_or_else(|| KeresErrorDto::from(KeresError::internal("cannot rename workspace root")))?;
    let requested = parent.join(&new_name);
    let dest = if requested == target {
        requested
    } else {
        unique_path(&requested, target.is_dir())
    };
    std::fs::rename(&target, &dest)
        .map_err(|e| KeresErrorDto::from(KeresError::storage(format!("cannot rename: {e}"))))?;
    let root_canon = root
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::internal("workspace unavailable")))?;
    let display = parent
        .canonicalize()
        .ok()
        .and_then(|p| p.strip_prefix(&root_canon).ok().map(|s| s.to_path_buf()))
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    human_files_list(state, Some(display))
}

#[tauri::command]
pub fn human_files_delete(
    state: State<'_, AppState>,
    rel: String,
) -> Result<FilesListDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    let root_canon = root
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::internal("workspace unavailable")))?;
    let target_canon = target
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::invalid_argument("file not found")))?;
    if target_canon == root_canon {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "cannot delete the workspace itself",
        )));
    }
    if target_canon.is_dir() {
        std::fs::remove_dir_all(&target_canon).map_err(|e| {
            KeresErrorDto::from(KeresError::storage(format!("cannot delete folder: {e}")))
        })?;
    } else {
        std::fs::remove_file(&target_canon).map_err(|e| {
            KeresErrorDto::from(KeresError::storage(format!("cannot delete file: {e}")))
        })?;
    }
    let display = target_canon
        .parent()
        .and_then(|p| p.strip_prefix(&root_canon).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    human_files_list(state, Some(display))
}

/// Copies one file into another workspace folder (`dest_dir` is
/// root-relative, `""` = workspace root). Files only — folders move instead
/// of copying, so a copy never silently duplicates a whole tree. Name
/// collisions are refused honestly instead of overwriting. Pure filesystem
/// work on an explicit root, unit-tested.
fn copy_file_in_root(
    root: &Path,
    src_rel: &str,
    dest_dir_rel: &str,
) -> Result<PathBuf, KeresError> {
    let src = resolve_in_root_dto(root, src_rel)?;
    if !src.is_file() {
        return Err(KeresError::invalid_argument(
            "only files can be copied — move folders instead",
        ));
    }
    let dest_dir = resolve_in_root_dto(root, dest_dir_rel)?;
    if !dest_dir.is_dir() {
        return Err(KeresError::invalid_argument("destination is not a folder"));
    }
    let name = src
        .file_name()
        .ok_or_else(|| KeresError::internal("cannot copy the workspace itself"))?;
    let dest = unique_path(&dest_dir.join(name), false);
    std::fs::copy(&src, &dest)
        .map_err(|e| KeresError::storage(format!("cannot copy file: {e}")))?;
    Ok(dest)
}

/// Moves a file or folder into another workspace folder. Moving a folder
/// into itself or one of its children is refused. Pure filesystem work on
/// an explicit root, unit-tested.
fn move_in_root(root: &Path, src_rel: &str, dest_dir_rel: &str) -> Result<PathBuf, KeresError> {
    let src = resolve_in_root_dto(root, src_rel)?;
    if !src.exists() {
        return Err(KeresError::invalid_argument("file not found"));
    }
    let dest_dir = resolve_in_root_dto(root, dest_dir_rel)?;
    if !dest_dir.is_dir() {
        return Err(KeresError::invalid_argument("destination is not a folder"));
    }
    let name = src
        .file_name()
        .ok_or_else(|| KeresError::internal("cannot move the workspace itself"))?;
    let dest = dest_dir.join(name);
    if dest == src || dest.starts_with(&src) {
        return Err(KeresError::invalid_argument(
            "cannot move a folder into itself",
        ));
    }
    let dest = unique_path(&dest, src.is_dir());
    std::fs::rename(&src, &dest).map_err(|e| KeresError::storage(format!("cannot move: {e}")))?;
    Ok(dest)
}

/// `resolve_in_root` for pure-fs helpers: same containment proof, but
/// `KeresError` instead of the DTO (commands map it at the boundary).
fn resolve_in_root_dto(root: &Path, rel: &str) -> Result<PathBuf, KeresError> {
    resolve_in_root(root, rel).map_err(|dto| KeresError::invalid_argument(dto.message.clone()))
}

/// Copies one saved file into another saved folder. Returns the refreshed
/// listing of the destination folder. Sandboxed like everything else here.
#[tauri::command]
pub fn human_files_copy(
    state: State<'_, AppState>,
    rel: String,
    dest_dir: String,
) -> Result<FilesListDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    copy_file_in_root(&root, &rel, &dest_dir).map_err(KeresErrorDto::from)?;
    human_files_list(state, Some(dest_dir))
}

/// Moves one saved file or folder into another saved folder. Returns the
/// refreshed listing of the destination folder. Sandboxed like everything
/// else here.
#[tauri::command]
pub fn human_files_move(
    state: State<'_, AppState>,
    rel: String,
    dest_dir: String,
) -> Result<FilesListDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    move_in_root(&root, &rel, &dest_dir).map_err(KeresErrorDto::from)?;
    human_files_list(state, Some(dest_dir))
}

/// Resolves a workspace-relative path to its absolute form for recorder
/// steps (which store absolute file paths, like the OS picker produces).
/// Still sandboxed: only inside-workspace paths resolve.
#[tauri::command]
pub fn human_files_abspath(
    state: State<'_, AppState>,
    rel: String,
) -> Result<String, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    if !target.exists() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "file not found",
        )));
    }
    Ok(target.to_string_lossy().to_string())
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTextDto {
    pub content: String,
    pub truncated: bool,
}

/// Guesses a browser-renderable MIME type from the extension. `None` means
/// Keres has no inline viewer for it (still downloadable/usable by steps).
fn inline_mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "pdf" => "application/pdf",
        _ => return None,
    })
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileBytesDto {
    pub mime: String,
    pub base64: String,
}

/// Reads a media/PDF file as base64 so the Files page can show it inline
/// (images, audio, video, PDFs). Capped at 12 MB — bigger files stay usable
/// by recorder/AI steps, just not inline-viewable.
#[tauri::command]
pub fn human_files_read_bytes(
    state: State<'_, AppState>,
    rel: String,
) -> Result<FileBytesDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    let canonical = target
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::invalid_argument("file not found")))?;
    if !canonical.is_file() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "not a file",
        )));
    }
    const MAX_BYTES: u64 = 12 * 1024 * 1024;
    if canonical
        .metadata()
        .map(|m| m.len() > MAX_BYTES)
        .unwrap_or(false)
    {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "file is too large to view inline (over 12 MB)",
        )));
    }
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = inline_mime(&ext).ok_or_else(|| {
        KeresErrorDto::from(KeresError::invalid_argument(
            "this file type cannot be viewed inline",
        ))
    })?;
    let bytes = std::fs::read(&canonical)
        .map_err(|e| KeresErrorDto::from(KeresError::storage(format!("cannot read file: {e}"))))?;
    Ok(FileBytesDto {
        mime: mime.to_string(),
        base64: base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes),
    })
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetPreviewDto {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total_rows: usize,
    pub truncated: bool,
}

/// Reads the first grid of a spreadsheet (xlsx/xls/ods) or csv for the
/// Files page table preview. Capped at 200 rows × 40 cols — the file
/// itself stays fully usable by recorder/AI steps.
#[tauri::command]
pub fn human_files_sheet_preview(
    state: State<'_, AppState>,
    rel: String,
) -> Result<SheetPreviewDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    let canonical = target
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::invalid_argument("file not found")))?;
    if !canonical.is_file() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "not a file",
        )));
    }
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut grid: Vec<Vec<String>> = Vec::new();
    if ext == "csv" || ext == "tsv" {
        let mut rdr = csv::ReaderBuilder::new()
            .has_headers(false)
            .from_path(&canonical)
            .map_err(|e| {
                KeresErrorDto::from(KeresError::storage(format!("cannot read sheet: {e}")))
            })?;
        for rec in rdr.records().take(201).flatten() {
            grid.push(rec.iter().take(40).map(|f| f.to_string()).collect());
        }
    } else if ext == "xlsx" || ext == "xls" || ext == "ods" {
        use calamine::Reader as _;
        let mut wb = calamine::open_workbook_auto(&canonical).map_err(|e| {
            KeresErrorDto::from(KeresError::storage(format!("cannot read sheet: {e}")))
        })?;
        if let Some(Ok(range)) = wb.worksheet_range_at(0) {
            for row in range.rows().take(201) {
                grid.push(row.iter().take(40).map(|c| c.to_string()).collect());
            }
        }
    } else {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "not a spreadsheet (xlsx, xls, ods, csv)",
        )));
    }
    let total_rows = grid.len();
    let truncated = total_rows > 200;
    if truncated {
        grid.truncate(200);
    }
    let headers = if grid.is_empty() {
        Vec::new()
    } else {
        grid.remove(0)
    };
    Ok(SheetPreviewDto {
        headers,
        rows: grid,
        total_rows,
        truncated,
    })
}

/// Pulls readable text out of a .docx (word/document.xml runs joined into
/// paragraphs). Legacy .doc binaries have no parser — refused honestly.
/// Pure over bytes, unit-tested.
fn docx_text(bytes: &[u8]) -> Result<String, String> {
    let reader = std::io::Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(reader).map_err(|e| format!("not a docx file: {e}"))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|_| "not a docx file (no document)".to_string())?
        .read_to_string(&mut xml)
        .map_err(|e| format!("cannot read document: {e}"))?;
    let mut out = String::new();
    let mut rest = xml.as_str();
    while let Some(tag) = rest.find('<') {
        rest = &rest[tag..];
        if rest.starts_with("<w:p ") || rest.starts_with("<w:p>") {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            rest = &rest[4..];
        } else if rest.starts_with("<w:t") {
            if let Some(end_tag) = rest.find('>') {
                let after = &rest[end_tag + 1..];
                if let Some(end) = after.find("</w:t>") {
                    let mut text = after[..end]
                        .replace("&amp;", "&")
                        .replace("&lt;", "<")
                        .replace("&gt;", ">")
                        .replace("&quot;", "\"")
                        .replace("&apos;", "'");
                    // Strip any nested markup that slipped in.
                    while let Some(s) = text.find('<') {
                        if let Some(e) = text[s..].find('>') {
                            text.replace_range(s..s + e + 1, "");
                        } else {
                            break;
                        }
                    }
                    out.push_str(&text);
                    rest = &after[end + 6..];
                } else {
                    break;
                }
            } else {
                break;
            }
        } else if let Some(end_tag) = rest.find('>') {
            rest = &rest[end_tag + 1..];
        } else {
            break;
        }
        if out.chars().count() > 30_000 {
            break;
        }
    }
    Ok(out)
}

/// Reads a .docx as plain text for preview (also what AI file reads see).
/// Capped like text previews; legacy .doc is refused honestly.
#[tauri::command]
pub fn human_files_docx_text(
    state: State<'_, AppState>,
    rel: String,
) -> Result<FileTextDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    let canonical = target
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::invalid_argument("file not found")))?;
    if !canonical.is_file() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "not a file",
        )));
    }
    const MAX_BYTES: u64 = 25 * 1024 * 1024;
    if canonical
        .metadata()
        .map(|m| m.len() > MAX_BYTES)
        .unwrap_or(false)
    {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "file is too large to preview (over 25 MB)",
        )));
    }
    let bytes = std::fs::read(&canonical)
        .map_err(|e| KeresErrorDto::from(KeresError::storage(format!("cannot read file: {e}"))))?;
    let text =
        docx_text(&bytes).map_err(|m| KeresErrorDto::from(KeresError::invalid_argument(m)))?;
    const LIMIT: usize = 30_000;
    let truncated = text.chars().count() > LIMIT;
    Ok(FileTextDto {
        content: text.chars().take(LIMIT).collect(),
        truncated,
    })
}

#[tauri::command]
pub fn human_files_read_text(
    state: State<'_, AppState>,
    rel: String,
) -> Result<FileTextDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    let canonical = target
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::invalid_argument("file not found")))?;
    if !canonical.is_file() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "not a file",
        )));
    }
    if canonical
        .metadata()
        .map(|m| m.len() > 2_000_000)
        .unwrap_or(false)
    {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "file is too large to preview (over 2 MB)",
        )));
    }
    let content = std::fs::read(&canonical)
        .map_err(|e| KeresErrorDto::from(KeresError::storage(format!("cannot read file: {e}"))))?;
    // Text preview only: binary content is refused instead of garbled.
    if content.contains(&0u8) {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "binary files cannot be previewed as text",
        )));
    }
    let text = String::from_utf8_lossy(&content).into_owned();
    const LIMIT: usize = 30_000;
    let truncated = text.chars().count() > LIMIT;
    Ok(FileTextDto {
        content: text.chars().take(LIMIT).collect(),
        truncated,
    })
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePdfDto {
    pub pages: usize,
    pub content: String,
    pub truncated: bool,
}

/// Extracts PDF text for the Files preview. WebView2 cannot render an
/// embedded PDF, so the preview reads the same text a Script step would see
/// and offers an explicit "open in the system viewer" action for the real
/// pages. Extraction is capped; a scanned/empty PDF still opens externally.
#[tauri::command]
pub fn human_files_pdf_text(
    state: State<'_, AppState>,
    rel: String,
) -> Result<FilePdfDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    let canonical = target
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::invalid_argument("file not found")))?;
    if !canonical.is_file() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "not a file",
        )));
    }
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != "pdf" {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "not a PDF",
        )));
    }
    let doc = crate::documents::read_document(&canonical, None).map_err(KeresErrorDto::from)?;
    const LIMIT: usize = 30_000;
    let truncated = doc.text.chars().count() > LIMIT;
    Ok(FilePdfDto {
        pages: doc.pages.unwrap_or(0),
        content: doc.text.chars().take(LIMIT).collect(),
        truncated,
    })
}

/// Opens a workspace PDF in the system viewer. Only PDFs are allowed: the
/// workspace also holds arbitrary uploads, and blindly launching those would
/// turn a preview click into an execution primitive.
#[tauri::command]
pub fn human_files_open_pdf(state: State<'_, AppState>, rel: String) -> Result<(), KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    let canonical = target
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::invalid_argument("file not found")))?;
    if !canonical.is_file() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "not a file",
        )));
    }
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != "pdf" {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "only PDF files can be opened this way",
        )));
    }
    tauri_plugin_opener::open_path(&canonical, None::<&str>).map_err(|e| {
        KeresErrorDto::from(KeresError::internal(format!("unable to open the PDF: {e}")))
    })
}

/// Writes raw/base64 bytes into the saved-files workspace. Used by the
/// Screenshot console and any tool that already holds bytes (the script
/// engine has its own sandboxed writer). New files only by default; callers
/// must opt in to replacing an existing file.
#[tauri::command]
pub fn human_files_write_bytes(
    state: State<'_, AppState>,
    rel: String,
    base64: String,
    overwrite: Option<bool>,
) -> Result<String, KeresErrorDto> {
    use base64::Engine;
    let root = workspace_root(&state)?;
    let requested = resolve_in_root(&root, &rel)?;
    let target = if requested.exists() && !overwrite.unwrap_or(false) {
        unique_path(&requested, requested.is_dir())
    } else {
        requested
    };
    const MAX_BYTES: usize = 25 * 1024 * 1024;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64.as_bytes())
        .map_err(|_| {
            KeresErrorDto::from(KeresError::invalid_argument("bytes were not valid base64"))
        })?;
    if bytes.len() > MAX_BYTES {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "file is larger than the 25 MB saved-files limit",
        )));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            KeresErrorDto::from(KeresError::storage(format!(
                "unable to create the file folder: {error}"
            )))
        })?;
    }
    crate::storage::atomic_write(&target, &bytes).map_err(KeresErrorDto::from)?;
    let root_canon = root
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::internal("workspace unavailable")))?;
    let target_canon = target
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::internal("file unavailable")))?;
    Ok(target_canon
        .strip_prefix(&root_canon)
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .unwrap_or(rel))
}

/// Copies one saved file to a user-selected absolute destination. The source
/// is still sandboxed; the destination is the OS picker's choice, never a
/// frontend-invented path for a different source.
#[tauri::command]
pub fn human_files_export(
    state: State<'_, AppState>,
    rel: String,
    destination: String,
    overwrite: Option<bool>,
) -> Result<(), KeresErrorDto> {
    let root = workspace_root(&state)?;
    let source = resolve_in_root(&root, &rel)?;
    let source = source.canonicalize().map_err(|_| {
        KeresErrorDto::from(KeresError::invalid_argument(
            "file not found in saved files",
        ))
    })?;
    if !source.is_file() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "only files can be exported",
        )));
    }
    let destination = PathBuf::from(destination.trim());
    if !destination.is_absolute() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "choose a destination folder",
        )));
    }
    if destination.exists() && !overwrite.unwrap_or(false) {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "that destination already exists - choose another path or confirm overwrite",
        )));
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            KeresErrorDto::from(KeresError::storage(format!(
                "unable to create the destination folder: {error}"
            )))
        })?;
    }
    std::fs::copy(&source, &destination).map_err(|error| {
        KeresErrorDto::from(KeresError::storage(format!(
            "unable to export the file: {error}"
        )))
    })?;
    Ok(())
}

/// Opens the containing folder for a saved file so the user can find it in
/// the OS file explorer. The path is still resolved inside the workspace.
#[tauri::command]
pub fn human_files_reveal(state: State<'_, AppState>, rel: String) -> Result<(), KeresErrorDto> {
    let root = workspace_root(&state)?;
    let target = resolve_in_root(&root, &rel)?;
    let target = if target.is_dir() {
        target
    } else {
        target.parent().unwrap_or(&target).to_path_buf()
    };
    tauri_plugin_opener::open_path(&target, None::<&str>).map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "unable to open the file location: {error}"
        )))
    })
}

// --- OS -> workspace import --------------------------------------------------

const IMPORT_MAX_FILES: usize = 500;
const IMPORT_MAX_DEPTH: usize = 12;
const IMPORT_MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;
const IMPORT_MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportItemDto {
    pub name: String,
    pub source_kind: String,
    pub size: u64,
    pub target_rel: String,
    pub conflict: bool,
    pub action: String,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSkippedDto {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlanDto {
    pub destination: String,
    pub total_files: usize,
    pub total_bytes: u64,
    pub items: Vec<ImportItemDto>,
    pub skipped: Vec<ImportSkippedDto>,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResultItemDto {
    pub target_rel: String,
    pub status: String,
    pub size: u64,
    pub error: Option<String>,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportApplyDto {
    pub destination: String,
    pub imported: usize,
    pub skipped: usize,
    pub failed: usize,
    pub items: Vec<ImportResultItemDto>,
}

struct ImportSource {
    source: PathBuf,
    relative: String,
    size: u64,
    kind: &'static str,
    name: String,
}

fn import_reparse(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = metadata;
        false
    }
}

fn sanitize_import_component(raw: &str) -> String {
    let mut name: String = raw
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            {
                '_'
            } else {
                ch
            }
        })
        .collect();
    while name.ends_with(' ') || name.ends_with('.') {
        name.pop();
    }
    if name.is_empty() {
        name = "file".to_string();
    }
    let upper = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.'])
        .to_ascii_uppercase();
    if matches!(
        upper.as_str(),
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
    ) {
        name = format!("_{name}");
    }
    name.chars().take(180).collect()
}

fn collect_import_dir(
    dir: &Path,
    prefix: &str,
    depth: usize,
    out: &mut Vec<ImportSource>,
    skipped: &mut Vec<ImportSkippedDto>,
) {
    if depth > IMPORT_MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        skipped.push(ImportSkippedDto {
            name: prefix.to_string(),
            reason: "folder could not be read".to_string(),
        });
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= IMPORT_MAX_FILES {
            skipped.push(ImportSkippedDto {
                name: prefix.to_string(),
                reason: format!("import is capped at {IMPORT_MAX_FILES} files"),
            });
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink() || import_reparse(&metadata) {
            skipped.push(ImportSkippedDto {
                name: format!("{prefix}/{name}"),
                reason: "links and junctions are not imported".to_string(),
            });
            continue;
        }
        let relative = format!("{prefix}/{}", sanitize_import_component(&name));
        if metadata.is_dir() {
            collect_import_dir(&path, &relative, depth + 1, out, skipped);
        } else if metadata.is_file() {
            if metadata.len() > IMPORT_MAX_FILE_BYTES {
                skipped.push(ImportSkippedDto {
                    name: relative,
                    reason: "file is larger than the 200 MB import limit".to_string(),
                });
                continue;
            }
            out.push(ImportSource {
                source: path,
                name,
                relative,
                size: metadata.len(),
                kind: "file",
            });
        }
    }
}

fn collect_import_sources(
    paths: &[String],
    skipped: &mut Vec<ImportSkippedDto>,
) -> Result<Vec<ImportSource>, KeresErrorDto> {
    let mut out = Vec::new();
    let mut total = 0u64;
    for raw in paths {
        let path = PathBuf::from(raw.trim());
        if raw.trim().is_empty() || !path.is_absolute() {
            skipped.push(ImportSkippedDto {
                name: raw.clone(),
                reason: "choose files with the system file picker".to_string(),
            });
            continue;
        }
        let metadata = std::fs::symlink_metadata(&path).map_err(|_| {
            KeresErrorDto::from(KeresError::invalid_argument(format!(
                "import source does not exist: {}",
                path.display()
            )))
        })?;
        if metadata.file_type().is_symlink() || import_reparse(&metadata) {
            skipped.push(ImportSkippedDto {
                name: path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| raw.clone()),
                reason: "links and junctions are not imported".to_string(),
            });
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".to_string());
        if metadata.is_dir() {
            let prefix = sanitize_import_component(&name);
            collect_import_dir(&path, &prefix, 0, &mut out, skipped);
        } else if metadata.is_file() {
            if metadata.len() > IMPORT_MAX_FILE_BYTES {
                skipped.push(ImportSkippedDto {
                    name,
                    reason: "file is larger than the 200 MB import limit".to_string(),
                });
                continue;
            }
            out.push(ImportSource {
                relative: sanitize_import_component(&name),
                name,
                source: path,
                size: metadata.len(),
                kind: "file",
            });
        } else {
            skipped.push(ImportSkippedDto {
                name,
                reason: "not a regular file or folder".to_string(),
            });
        }
        for item in &out {
            total = total.saturating_add(item.size);
        }
        if total > IMPORT_MAX_TOTAL_BYTES {
            return Err(KeresErrorDto::from(KeresError::invalid_argument(
                "import is larger than the 1 GB total limit",
            )));
        }
    }
    Ok(out)
}

fn import_conflict_mode(conflict: Option<&str>) -> &'static str {
    match conflict.map(str::trim).unwrap_or("keep_both") {
        "replace" => "replace",
        "skip" => "skip",
        _ => "keep_both",
    }
}

type PlannedImport = (ImportPlanDto, Vec<ResolvedImport>);

fn plan_import(
    root: &Path,
    paths: &[String],
    dest_dir: Option<&str>,
    conflict: Option<&str>,
) -> Result<PlannedImport, KeresErrorDto> {
    let dest_rel = dest_dir.unwrap_or("").trim().trim_matches('/').to_string();
    let dest_abs = resolve_in_root(root, &dest_rel)?;
    if !dest_abs.is_dir() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "import destination is not a folder",
        )));
    }
    let mode = import_conflict_mode(conflict);
    let mut skipped = Vec::new();
    let sources = collect_import_sources(paths, &mut skipped)?;
    let mut items = Vec::new();
    let mut resolved = Vec::new();
    let mut total_bytes = 0u64;
    for source in sources {
        let combined = if dest_rel.is_empty() {
            source.relative.clone()
        } else {
            format!("{dest_rel}/{}", source.relative)
        };
        let target_abs = resolve_in_root(root, &combined)?;
        let conflict = target_abs.exists();
        let (target_rel, action) = if !conflict {
            (combined.clone(), "import")
        } else if mode == "skip" {
            (combined.clone(), "skip")
        } else if mode == "replace" {
            (combined.clone(), "replace")
        } else {
            let unique = unique_path(&target_abs, false);
            let root_canon = root
                .canonicalize()
                .map_err(|_| KeresErrorDto::from(KeresError::internal("workspace unavailable")))?;
            let rel = unique
                .strip_prefix(&root_canon)
                .map(|path| path.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| combined.clone());
            (rel, "import")
        };
        total_bytes = total_bytes.saturating_add(source.size);
        items.push(ImportItemDto {
            name: source.name.clone(),
            source_kind: source.kind.to_string(),
            size: source.size,
            target_rel: target_rel.clone(),
            conflict,
            action: action.to_string(),
        });
        resolved.push((source, target_abs, action));
    }
    // Recompute planned targets for keep_both against resolved paths so the
    // plan/apply result is deterministic under the same workspace state.
    let mut used_targets: Vec<String> = Vec::new();
    for (item, (source, _, _)) in items.iter_mut().zip(resolved.iter()) {
        if item.action != "import" || !item.conflict {
            used_targets.push(item.target_rel.clone());
            continue;
        }
        let combined = if dest_rel.is_empty() {
            source.relative.clone()
        } else {
            format!("{dest_rel}/{}", source.relative)
        };
        let original = resolve_in_root(root, &combined)?;
        let parent = original.parent().unwrap_or(root);
        let stem = original
            .file_stem()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".to_string());
        let ext = original
            .extension()
            .map(|value| value.to_string_lossy().to_string());
        let root_canon = root
            .canonicalize()
            .map_err(|_| KeresErrorDto::from(KeresError::internal("workspace unavailable")))?;
        let mut bump = 1;
        let mut rel = item.target_rel.clone();
        loop {
            let name = match ext.as_deref() {
                Some(ext) if !ext.is_empty() => format!("{stem} ({bump}).{ext}"),
                _ => format!("{stem} ({bump})"),
            };
            let candidate = parent.join(name);
            rel = candidate
                .strip_prefix(&root_canon)
                .map(|path| path.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| rel.clone());
            if !used_targets
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&rel))
                && !resolve_in_root(root, &rel)?.exists()
            {
                break;
            }
            bump += 1;
        }
        item.target_rel = rel.clone();
        used_targets.push(rel);
    }
    let plan = ImportPlanDto {
        destination: dest_rel,
        total_files: items.len(),
        total_bytes,
        items,
        skipped,
    };
    Ok((plan, resolved))
}

#[tauri::command]
pub fn human_files_import_plan(
    state: State<'_, AppState>,
    paths: Vec<String>,
    dest_dir: Option<String>,
    conflict: Option<String>,
) -> Result<ImportPlanDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let (plan, _) = plan_import(&root, &paths, dest_dir.as_deref(), conflict.as_deref())?;
    Ok(plan)
}

#[tauri::command]
pub fn human_files_import_apply(
    state: State<'_, AppState>,
    paths: Vec<String>,
    dest_dir: Option<String>,
    conflict: Option<String>,
) -> Result<ImportApplyDto, KeresErrorDto> {
    let root = workspace_root(&state)?;
    let (plan, resolved) = plan_import(&root, &paths, dest_dir.as_deref(), conflict.as_deref())?;
    apply_import_plan(&root, &plan, &resolved)
}

type ResolvedImport = (ImportSource, PathBuf, &'static str);

fn apply_import_plan(
    root: &Path,
    plan: &ImportPlanDto,
    resolved: &[ResolvedImport],
) -> Result<ImportApplyDto, KeresErrorDto> {
    let root_canon = root
        .canonicalize()
        .map_err(|_| KeresErrorDto::from(KeresError::internal("workspace unavailable")))?;
    let mut items = Vec::new();
    let mut imported = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    for (item, (source, _, _)) in plan.items.iter().zip(resolved.iter()) {
        if item.action == "skip" {
            skipped += 1;
            items.push(ImportResultItemDto {
                target_rel: item.target_rel.clone(),
                status: "skipped".to_string(),
                size: item.size,
                error: None,
            });
            continue;
        }
        let target = resolve_in_root(&root_canon, &item.target_rel);
        let result: Result<(), String> = (|| {
            let target = target.map_err(|error| error.message.clone())?;
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|error| format!("{error}"))?;
            }
            let suffix = format!(
                ".keres-import-{}-{}.part",
                std::process::id(),
                rand::random::<u32>()
            );
            let temp = target.with_extension(format!(
                "{}{}",
                target
                    .extension()
                    .map(|e| e.to_string_lossy().to_string())
                    .unwrap_or_default(),
                suffix
            ));
            let temp = if temp == target {
                target.with_file_name(format!(
                    ".keres-import-{}-{}.part",
                    std::process::id(),
                    rand::random::<u32>()
                ))
            } else {
                temp
            };
            let copy = (|| -> Result<u64, String> {
                let mut reader = std::fs::File::open(&source.source)
                    .map_err(|error| format!("cannot read source: {error}"))?;
                let mut writer = std::fs::File::create(&temp)
                    .map_err(|error| format!("cannot create import temp file: {error}"))?;
                let copied = std::io::copy(&mut reader, &mut writer)
                    .map_err(|error| format!("copy failed: {error}"))?;
                writer
                    .sync_all()
                    .map_err(|error| format!("flush failed: {error}"))?;
                Ok(copied)
            })();
            let copied = match copy {
                Ok(copied) => copied,
                Err(error) => {
                    let _ = std::fs::remove_file(&temp);
                    return Err(error);
                }
            };
            if copied != source.size {
                let _ = std::fs::remove_file(&temp);
                return Err("source changed while importing".to_string());
            }
            if target.exists() {
                if item.conflict && item.action == "replace" {
                    std::fs::remove_file(&target)
                        .map_err(|error| format!("cannot replace existing file: {error}"))?;
                } else {
                    let _ = std::fs::remove_file(&temp);
                    return Err("destination already exists".to_string());
                }
            }
            std::fs::rename(&temp, &target).map_err(|error| {
                let _ = std::fs::remove_file(&temp);
                format!("cannot finalize import: {error}")
            })?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                imported += 1;
                items.push(ImportResultItemDto {
                    target_rel: item.target_rel.clone(),
                    status: "imported".to_string(),
                    size: item.size,
                    error: None,
                });
            }
            Err(error) => {
                failed += 1;
                items.push(ImportResultItemDto {
                    target_rel: item.target_rel.clone(),
                    status: "failed".to_string(),
                    size: item.size,
                    error: Some(error),
                });
            }
        }
    }
    // Include whole-source skips (links, oversized files) in the summary.
    Ok(ImportApplyDto {
        destination: plan.destination.clone(),
        imported,
        skipped: skipped + plan.skipped.len(),
        failed,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("keres-files-test-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("docs")).expect("temp root");
        std::fs::write(root.join("docs").join("a.txt"), "hello").expect("temp file");
        root
    }

    #[test]
    fn rel_resolution_blocks_escapes() {
        let root = temp_root("escapes");
        let root_canon = root.canonicalize().expect("root");
        // Plain descent works.
        let inside = resolve_in_root(&root, "docs/a.txt").expect("inside");
        assert!(inside.ends_with("a.txt"));
        // `..` past the root is refused even though the leaf is missing.
        assert!(resolve_in_root(&root, "../outside.txt").is_err());
        assert!(resolve_in_root(&root, "docs/../../outside.txt").is_err());
        // Absolute frontend paths are refused outright.
        let abs = root_canon.join("docs").join("a.txt");
        assert!(resolve_in_root(&root, abs.to_string_lossy().as_ref()).is_err());
        // Missing leaf under an existing dir still resolves (for creates).
        let fresh = resolve_in_root(&root, "docs/new.txt").expect("fresh leaf");
        assert!(fresh.ends_with("new.txt"));
        let _ = std::fs::remove_dir_all(&root);
    }

    fn copy_move_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("keres-files-test-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("docs")).expect("temp root");
        std::fs::create_dir_all(root.join("pics")).expect("temp root");
        std::fs::write(root.join("docs").join("a.txt"), "hello").expect("temp file");
        root
    }

    #[test]
    fn copy_duplicates_files_without_overwriting() {
        let root = copy_move_root("copy");
        let dest = copy_file_in_root(&root, "docs/a.txt", "pics").expect("copy");
        assert!(dest.ends_with("a.txt"));
        assert_eq!(std::fs::read_to_string(&dest).expect("read"), "hello");
        // Original stays, second copy is auto-versioned (no silent overwrite).
        assert!(root.join("docs").join("a.txt").exists());
        let second = copy_file_in_root(&root, "docs/a.txt", "pics").expect("second copy");
        assert!(second.ends_with("a (1).txt"));
        assert_eq!(std::fs::read_to_string(&second).expect("read"), "hello");
        // Folders copy never: move them instead.
        assert!(copy_file_in_root(&root, "docs", "pics").is_err());
        // Escapes refused.
        assert!(copy_file_in_root(&root, "docs/a.txt", "../out").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn move_relocates_files_and_folders_safely() {
        let root = copy_move_root("move");
        std::fs::write(root.join("pics").join("a.txt"), "existing").expect("existing");
        let dest = move_in_root(&root, "docs/a.txt", "pics").expect("move");
        assert!(dest.ends_with("a (1).txt"));
        assert_eq!(std::fs::read_to_string(&dest).expect("read"), "hello");
        assert!(!root.join("docs").join("a.txt").exists());
        // A folder cannot move into itself.
        assert!(move_in_root(&root, "docs", "docs").is_err());
        assert!(move_in_root(&root, "", "pics").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn inline_mime_covers_viewable_types() {
        assert_eq!(inline_mime("png"), Some("image/png"));
        assert_eq!(inline_mime("mp4"), Some("video/mp4"));
        assert_eq!(inline_mime("pdf"), Some("application/pdf"));
        assert_eq!(inline_mime("docx"), None);
        assert_eq!(inline_mime("txt"), None);
    }

    #[test]
    fn docx_text_reads_paragraphs_and_rejects_junk() {
        use std::io::Write;
        // Minimal docx: zip with word/document.xml.
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            zip.start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .expect("zip entry");
            zip.write_all(
                br#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body><w:p><w:r><w:t>Hello</w:t></w:r><w:r><w:t> world &amp; friends</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p></w:body></w:document>"#,
            )
            .expect("zip write");
            zip.finish().expect("zip finish");
        }
        let text = docx_text(buf.get_ref()).expect("docx text");
        assert!(text.contains("Hello world & friends"), "got: {text}");
        assert!(text.contains('\n'), "paragraphs break lines: {text:?}");
        assert!(docx_text(b"not a zip at all").is_err());
    }

    #[test]
    fn import_plan_apply_copies_files_and_resolves_conflicts() {
        let ws = temp_root("import-ws");
        let source_root =
            std::env::temp_dir().join(format!("keres-files-import-src-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&source_root);
        std::fs::create_dir_all(source_root.join("src").join("sub")).unwrap();
        std::fs::write(source_root.join("src").join("Report.txt"), "fresh").unwrap();
        std::fs::write(source_root.join("src").join("sub").join("a.txt"), "nested").unwrap();
        let paths = vec![source_root.join("src").to_string_lossy().to_string()];

        let (plan, resolved) = plan_import(&ws, &paths, Some("docs"), None).expect("plan");
        assert_eq!(plan.total_files, 2);
        assert!(plan
            .items
            .iter()
            .any(|item| item.target_rel == "docs/src/Report.txt"));
        assert!(plan
            .items
            .iter()
            .any(|item| item.target_rel == "docs/src/sub/a.txt"));
        let applied = apply_import_plan(&ws, &plan, &resolved).expect("apply");
        assert_eq!(applied.imported, 2);
        assert_eq!(applied.failed, 0);
        assert_eq!(
            std::fs::read_to_string(ws.join("docs/src/Report.txt")).unwrap(),
            "fresh"
        );

        std::fs::write(ws.join("docs/src/Report.txt"), "existing").unwrap();
        let (conflict_plan, conflict_resolved) =
            plan_import(&ws, &paths, Some("docs"), None).expect("conflict plan");
        let report = conflict_plan
            .items
            .iter()
            .find(|item| item.name == "Report.txt")
            .expect("report item");
        assert!(report.conflict);
        assert_eq!(report.action, "import");
        assert_eq!(report.target_rel, "docs/src/Report (1).txt");
        let applied = apply_import_plan(&ws, &conflict_plan, &conflict_resolved).expect("apply");
        assert_eq!(applied.imported, 2);
        assert_eq!(
            std::fs::read_to_string(ws.join("docs/src/Report.txt")).unwrap(),
            "existing"
        );
        assert_eq!(
            std::fs::read_to_string(ws.join("docs/src/Report (1).txt")).unwrap(),
            "fresh"
        );

        let (skip_plan, skip_resolved) =
            plan_import(&ws, &paths, Some("docs"), Some("skip")).expect("skip plan");
        assert!(skip_plan.items.iter().all(|item| item.action == "skip"));
        let skipped = apply_import_plan(&ws, &skip_plan, &skip_resolved).expect("skip apply");
        assert_eq!(skipped.imported, 0);
        assert_eq!(skipped.skipped, 2);

        let (replace_plan, replace_resolved) =
            plan_import(&ws, &paths, Some("docs"), Some("replace")).expect("replace plan");
        let replaced = apply_import_plan(&ws, &replace_plan, &replace_resolved).expect("replace");
        assert_eq!(replaced.imported, 2);
        assert_eq!(
            std::fs::read_to_string(ws.join("docs/src/Report.txt")).unwrap(),
            "fresh"
        );
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&source_root);
    }

    #[test]
    fn import_rejects_non_absolute_sources_and_destination_escapes() {
        let ws = temp_root("import-guards");
        let (plan, _) = plan_import(&ws, &["relative.txt".to_string()], None, None).unwrap();
        assert_eq!(plan.total_files, 0);
        assert_eq!(plan.skipped.len(), 1);
        let source = tempfile::NamedTempFile::new().unwrap();
        let paths = vec![source.path().to_string_lossy().to_string()];
        assert!(plan_import(&ws, &paths, Some("../outside"), None).is_err());
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn names_reject_separators_and_dots() {
        assert!(check_name("notes").is_ok());
        assert!(check_name("my file (1).csv").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name(".").is_err());
        assert!(check_name("..").is_err());
        assert!(check_name("a/b").is_err());
        assert!(check_name("a\\b").is_err());
        assert!(check_name(&"x".repeat(129)).is_err());
    }
}
