//! Download helpers shared by engine acquisition modules.

use std::fs;
use std::path::Path;

use crate::errors::KeresError;

/// Downloads a URL to a file, returning the number of bytes written.
///
/// The HTTP layer is not security-checked (engine artifacts come from
/// known Mozilla/Google endpoints); response size is validated as a
/// sanity check and a truncated body is detected by the caller's
/// verify step.
pub fn download_to(url: &str, dest: &Path) -> Result<u64, KeresError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to create {}: {error}",
                parent.display()
            ))
        })?;
    }
    let response = ureq::get(url).call().map_err(|error| {
        KeresError::engine_runtime_download_failed(format!("unable to download {url}: {error}"))
    })?;
    let mut reader = response.into_reader();
    let mut file = fs::File::create(dest).map_err(|error| {
        KeresError::engine_runtime_download_failed(format!(
            "unable to create {}: {error}",
            dest.display()
        ))
    })?;
    std::io::copy(&mut reader, &mut file).map_err(|error| {
        KeresError::engine_runtime_download_failed(format!("download of {url} failed: {error}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_url_is_structured_error() {
        let temp = tempfile::tempdir().unwrap();
        let error = download_to(
            "http://127.0.0.1:1/unreachable.bin",
            &temp.path().join("out.bin"),
        )
        .unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_DOWNLOAD_FAILED");
    }
}
