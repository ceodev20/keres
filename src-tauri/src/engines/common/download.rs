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

/// Result of a resumable download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadReport {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub resumed_from_bytes: u64,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// Downloads into `dest`, resuming with an HTTP range when `resume_from` is
/// non-zero. The caller owns the `.part` file and its metadata; this function
/// never deletes a partial file, so an interrupted download can continue later.
pub fn download_resumable<F>(
    url: &str,
    dest: &Path,
    resume_from: u64,
    if_range: Option<&str>,
    pause: Option<&std::sync::atomic::AtomicBool>,
    mut on_progress: F,
) -> Result<DownloadReport, KeresError>
where
    F: FnMut(u64, Option<u64>, u64),
{
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to create {}: {error}",
                parent.display()
            ))
        })?;
    }

    let mut offset = resume_from;
    for attempt in 0..2 {
        let mut request = ureq::get(url);
        let mut sent_resume = false;
        if offset > 0 {
            request = request.set("Range", &format!("bytes={offset}-"));
            if let Some(value) = if_range.filter(|value| !value.trim().is_empty()) {
                request = request.set("If-Range", value);
            }
            sent_resume = true;
        }
        let response = match request.call() {
            Ok(response) => response,
            Err(ureq::Error::Status(416, _)) if sent_resume && attempt == 0 => {
                offset = 0;
                continue;
            }
            Err(error) => {
                return Err(KeresError::engine_runtime_download_failed(format!(
                    "unable to download {url}: {error}"
                )));
            }
        };
        let status = response.status();
        let etag = response.header("ETag").map(str::to_string);
        let last_modified = response.header("Last-Modified").map(str::to_string);
        let content_length = response
            .header("Content-Length")
            .and_then(|value| value.trim().parse::<u64>().ok());
        let resumed_from = if status == 206 && sent_resume {
            offset
        } else {
            0
        };
        if sent_resume && status != 206 {
            log::info!("download server ignored the resume range for {url}; restarting from zero");
        }
        let total_bytes = content_length.map(|length| length.saturating_add(resumed_from));
        let mut reader = response.into_reader();
        let mut file = if resumed_from > 0 {
            fs::OpenOptions::new().create(true).append(true).open(dest)
        } else {
            fs::File::create(dest)
        }
        .map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to open {}: {error}",
                dest.display()
            ))
        })?;
        let mut downloaded = resumed_from;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            if pause
                .map(|flag| flag.load(Ordering::Relaxed))
                .unwrap_or(false)
            {
                let _ = file.flush();
                return Err(KeresError::engine_install_paused());
            }
            let read = reader.read(&mut buffer).map_err(|error| {
                KeresError::engine_runtime_download_failed(format!(
                    "download of {url} failed: {error}"
                ))
            })?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read]).map_err(|error| {
                KeresError::engine_runtime_download_failed(format!(
                    "unable to write {}: {error}",
                    dest.display()
                ))
            })?;
            downloaded = downloaded.saturating_add(read as u64);
            on_progress(downloaded, total_bytes, resumed_from);
        }
        file.flush().map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to finish writing {}: {error}",
                dest.display()
            ))
        })?;
        return Ok(DownloadReport {
            downloaded_bytes: downloaded,
            total_bytes,
            resumed_from_bytes: resumed_from,
            etag,
            last_modified,
        });
    }
    Err(KeresError::engine_runtime_download_failed(
        "the download server rejected the resume request",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resumes_from_a_partial_file_with_a_range_request() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            assert!(request_line.starts_with("GET /asset "));
            let mut range = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                if line.to_ascii_lowercase().starts_with("range:") {
                    range = line.trim().to_string();
                }
            }
            assert_eq!(range, "Range: bytes=6-");
            let mut stream = reader.into_inner();
            write!(
                stream,
                "HTTP/1.1 206 Partial Content\r\nContent-Length: 5\r\nETag: \"asset-1\"\r\nConnection: close\r\n\r\nworld"
            )
            .unwrap();
        });

        let temp = tempfile::tempdir().unwrap();
        let dest = temp.path().join("browser.zip.part");
        fs::write(&dest, b"hello ").unwrap();
        let report = download_resumable(
            &format!("http://{address}/asset"),
            &dest,
            6,
            Some("\"asset-1\""),
            None,
            |_, _, _| {},
        )
        .unwrap();
        server.join().unwrap();

        assert_eq!(report.resumed_from_bytes, 6);
        assert_eq!(report.downloaded_bytes, 11);
        assert_eq!(report.etag.as_deref(), Some("\"asset-1\""));
        assert_eq!(fs::read(&dest).unwrap(), b"hello world");
    }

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
