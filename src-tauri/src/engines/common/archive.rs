//! Managed-runtime archive helpers: zip extraction and tree flattening.
//!
//! These are shared by the Chromium and Gecko installers. Extraction validates
//! each entry's CRC-32 as it is read (a truncated or corrupted archive fails)
//! and refuses unsafe paths (zip-slip).

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::errors::KeresError;

/// Extracts a zip archive into `dest`, refusing unsafe paths (zip-slip).
///
/// Download integrity is enforced during extraction: the `zip` crate validates
/// each entry's CRC-32 as it is read, so corrupted or truncated archives fail
/// with `ENGINE_RUNTIME_VERIFY_FAILED`.
pub fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), KeresError> {
    fs::create_dir_all(dest).map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!("{}: {error}", dest.display()))
    })?;
    let file = fs::File::open(zip_path).map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!("{}: {error}", zip_path.display()))
    })?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!(
            "{} is not a valid archive: {error}",
            zip_path.display()
        ))
    })?;

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to read archive entry {index}: {error}"
            ))
        })?;
        let out_path = sanitized_join(dest, entry.name())?;
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|error| {
                KeresError::engine_runtime_verify_failed(format!(
                    "unable to create {}: {error}",
                    out_path.display()
                ))
            })?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|error| {
                    KeresError::engine_runtime_verify_failed(format!(
                        "unable to create {}: {error}",
                        parent.display()
                    ))
                })?;
            }
            let mut out = fs::File::create(&out_path).map_err(|error| {
                KeresError::engine_runtime_verify_failed(format!(
                    "unable to create {}: {error}",
                    out_path.display()
                ))
            })?;
            std::io::copy(&mut entry, &mut out).map_err(|error| {
                KeresError::engine_runtime_verify_failed(format!(
                    "unable to write {}: {error}",
                    out_path.display()
                ))
            })?;
        }
    }
    Ok(())
}

/// Joins an archive entry name under `dest`, rejecting absolute paths and any
/// `..` traversal.
fn sanitized_join(dest: &Path, name: &str) -> Result<PathBuf, KeresError> {
    let path = Path::new(name);
    if path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(KeresError::engine_runtime_verify_failed(format!(
            "archive contains an unsafe path: {name}"
        )));
    }
    Ok(dest.join(path))
}

/// Flattens an extracted tree into `dest`. When the staging directory contains
/// a single top-level directory (e.g. `chrome-win64/` or `firefox/`), that
/// directory's contents are moved up into `dest` so the executable sits
/// directly at `<dest>/<binary>`.
pub fn flatten_single_root(staging: &Path, dest: &Path) -> Result<(), KeresError> {
    fs::create_dir_all(dest).map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!("{}: {error}", dest.display()))
    })?;
    let entries: Vec<PathBuf> = fs::read_dir(staging)
        .map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to read {}: {error}",
                staging.display()
            ))
        })?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    let source = if entries.len() == 1 && entries[0].is_dir() {
        entries[0].clone()
    } else {
        staging.to_path_buf()
    };
    for entry in fs::read_dir(&source)
        .map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to read {}: {error}",
                source.display()
            ))
        })?
        .flatten()
    {
        let from = entry.path();
        let to = dest.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            if to.exists() {
                fs::remove_file(&to).map_err(|error| {
                    KeresError::engine_runtime_verify_failed(format!(
                        "unable to replace {}: {error}",
                        to.display()
                    ))
                })?;
            }
            fs::rename(&from, &to).map_err(|error| {
                KeresError::engine_runtime_verify_failed(format!(
                    "unable to move {} to {}: {error}",
                    from.display(),
                    to.display()
                ))
            })?;
        }
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), KeresError> {
    fs::create_dir_all(to).map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!("{}: {error}", to.display()))
    })?;
    for entry in fs::read_dir(from)
        .map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to read {}: {error}",
                from.display()
            ))
        })?
        .flatten()
    {
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(|error| {
                KeresError::engine_runtime_verify_failed(format!(
                    "unable to copy {} to {}: {error}",
                    src.display(),
                    dst.display()
                ))
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(zip_path: &Path, files: &[(&str, &[u8])]) {
        let file = std::fs::File::create(zip_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        for (name, contents) in files {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn truncated_zip_is_rejected() {
        // A download that stops early (or otherwise loses bytes) must fail
        // extraction instead of producing a partial runtime.
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("trunc.zip");
        make_zip(&zip_path, &[("dir/file.txt", b"payload")]);
        let bytes = std::fs::read(&zip_path).unwrap();
        std::fs::write(&zip_path, &bytes[..bytes.len() - 10]).unwrap();

        let error = extract_zip(&zip_path, &temp.path().join("out")).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_VERIFY_FAILED");
    }

    #[test]
    fn extract_zip_writes_files() {
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("a.zip");
        make_zip(&zip_path, &[("dir/file.txt", b"payload")]);
        let dest = temp.path().join("out");
        extract_zip(&zip_path, &dest).unwrap();
        assert_eq!(
            std::fs::read_to_string(dest.join("dir").join("file.txt")).unwrap(),
            "payload"
        );
    }

    #[test]
    fn extract_zip_rejects_path_traversal() {
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("evil.zip");
        make_zip(&zip_path, &[("../evil.txt", b"bad")]);
        let dest = temp.path().join("out");
        let error = extract_zip(&zip_path, &dest).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_VERIFY_FAILED");
        assert!(!temp.path().join("evil.txt").exists());
    }

    #[test]
    fn flatten_removes_single_top_level_directory() {
        let temp = tempfile::tempdir().unwrap();
        let staging = temp.path().join("staging");
        std::fs::create_dir_all(staging.join("firefox").join("sub")).unwrap();
        std::fs::write(staging.join("firefox").join("firefox.exe"), b"exe").unwrap();
        std::fs::write(staging.join("firefox").join("sub").join("f.txt"), b"x").unwrap();
        let dest = temp.path().join("final");
        flatten_single_root(&staging, &dest).unwrap();
        assert!(dest.join("firefox.exe").is_file());
        assert!(dest.join("sub").join("f.txt").is_file());
        assert!(!dest.join("firefox").exists());
    }

    #[test]
    fn flatten_handles_flat_staging() {
        let temp = tempfile::tempdir().unwrap();
        let staging = temp.path().join("staging");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("firefox"), b"exe").unwrap();
        let dest = temp.path().join("final");
        flatten_single_root(&staging, &dest).unwrap();
        assert!(dest.join("firefox").is_file());
    }
}
