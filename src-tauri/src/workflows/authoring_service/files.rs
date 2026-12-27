//! Sandboxed workspace file tools for MCP workflow authoring (ADR-100).

use std::fs;
use std::io::Read;

use serde_json::{json, Value};

use crate::agent::workspace::resolve_sandboxed;
use crate::errors::{ErrorCategory, KeresError};

use super::support::*;
use super::WorkflowAuthoring;

impl WorkflowAuthoring {
    pub(crate) fn files_list(&self, args: Value) -> Result<Value, KeresError> {
        let dir = args.get("dir").and_then(Value::as_str).unwrap_or("");
        let target = if dir.trim().is_empty() {
            self.storage.ai_files_dir.clone()
        } else {
            resolve_sandboxed(&self.storage.ai_files_dir, dir)
                .map_err(|error| invalid(error.message))?
        };
        let entries = fs::read_dir(&target)
            .map_err(|error| invalid(format!("unable to list '{}': {error}", dir.trim())))?;
        let mut items = Vec::new();
        for entry in entries.flatten().take(500) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let metadata = entry.metadata().ok();
            items.push(json!({
                "name": name,
                "isDir": metadata.as_ref().is_some_and(|meta| meta.is_dir()),
                "size": metadata.as_ref().map(|meta| meta.len()).unwrap_or(0),
            }));
        }
        items.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        Ok(json!({ "dir": dir.trim(), "entries": items }))
    }

    pub(crate) fn files_read(&self, args: Value) -> Result<Value, KeresError> {
        let path = required_str(&args, "path")?;
        let target = resolve_sandboxed(&self.storage.ai_files_dir, path)
            .map_err(|error| invalid(error.message))?;
        if !target.is_file() {
            return Err(invalid(format!(
                "file '{path}' does not exist in the saved-files workspace"
            )));
        }
        let metadata =
            fs::metadata(&target).map_err(|error| invalid(format!("file metadata: {error}")))?;
        if metadata.len() > MAX_FILE_READ_BYTES {
            return Err(invalid(format!(
                "file '{path}' exceeds the {MAX_FILE_READ_BYTES} byte read limit"
            )));
        }
        let mut bytes = Vec::new();
        fs::File::open(&target)
            .map_err(|error| invalid(format!("unable to open '{path}': {error}")))?
            .read_to_end(&mut bytes)
            .map_err(|error| invalid(format!("unable to read '{path}': {error}")))?;
        let text = String::from_utf8(bytes).map_err(|_| {
            invalid(format!(
                "file '{path}' is not UTF-8 text; use workspace_file_list or the Files page"
            ))
        })?;
        Ok(json!({
            "path": path,
            "bytes": metadata.len(),
            "text": text.chars().take(MAX_FILE_READ_BYTES as usize).collect::<String>(),
        }))
    }

    pub(crate) fn files_write(&self, args: Value, ctx: &CallCtx) -> Result<Value, KeresError> {
        let path = required_str(&args, "path")?;
        let content = args
            .get("content")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("content is required"))?;
        if content.len() > MAX_FILE_WRITE_BYTES {
            return Err(invalid(format!(
                "content exceeds the {MAX_FILE_WRITE_BYTES} byte workspace file limit"
            )));
        }
        if ctx.is_mcp && ctx.preset == crate::config::McpAccessPreset::ObserveOnly {
            return Err(KeresError::new(
                "MCP_PERMISSION_DENIED",
                ErrorCategory::Security,
                "workspace writes require Browse & interact or Fully automate access",
            ));
        }
        let target = resolve_sandboxed(&self.storage.ai_files_dir, path)
            .map_err(|error| invalid(error.message))?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| invalid(format!("unable to create folder: {error}")))?;
        }
        fs::write(&target, content)
            .map_err(|error| invalid(format!("unable to write '{path}': {error}")))?;
        Ok(json!({ "path": path, "bytes": content.len(), "written": true }))
    }

    pub(crate) fn files_mkdir(&self, args: Value, _ctx: &CallCtx) -> Result<Value, KeresError> {
        let path = required_str(&args, "path")?;
        let target = resolve_sandboxed(&self.storage.ai_files_dir, path)
            .map_err(|error| invalid(error.message))?;
        fs::create_dir_all(&target)
            .map_err(|error| invalid(format!("unable to create folder '{path}': {error}")))?;
        Ok(json!({ "path": path, "created": true }))
    }

    pub(crate) fn files_delete(&self, args: Value, ctx: &CallCtx) -> Result<Value, KeresError> {
        let path = required_str(&args, "path")?;
        if ctx.is_mcp && ctx.preset != crate::config::McpAccessPreset::FullyAutomate {
            return Err(KeresError::new(
                "MCP_PERMISSION_DENIED",
                ErrorCategory::Security,
                "workspace deletes require Fully automate access",
            ));
        }
        let target = resolve_sandboxed(&self.storage.ai_files_dir, path)
            .map_err(|error| invalid(error.message))?;
        if !target.exists() {
            return Ok(json!({ "path": path, "deleted": false }));
        }
        if target.is_dir() {
            fs::remove_dir_all(&target)
                .map_err(|error| invalid(format!("unable to delete folder '{path}': {error}")))?;
        } else {
            fs::remove_file(&target)
                .map_err(|error| invalid(format!("unable to delete file '{path}': {error}")))?;
        }
        Ok(json!({ "path": path, "deleted": true }))
    }
}
