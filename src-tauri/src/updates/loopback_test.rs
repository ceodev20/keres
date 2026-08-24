//! Loopback end-to-end proof for the update pipeline (Stage 17, Phase D).
//!
//! A real in-process HTTP server on `127.0.0.1` serves a signed feed and a
//! signed artifact; the production `UreqFetcher` downloads both, the release
//! key verifies the artifact, and a recording installer receives the staged
//! file. This proves the full check → download → verify → stage → launch path
//! without touching the network beyond loopback and without executing any
//! real installer.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::errors::KeresError;
use crate::updates::feed::{FeedFetcher, UreqFetcher};
use crate::updates::install::Installer;
use crate::updates::manager::UpdateManager;
use crate::updates::model::platform_key;
use crate::updates::UpdateCheckOutcome;

/// Fixture bytes signed with the release key (`tauri signer sign`).
const FIXTURE_PAYLOAD: &[u8] = b"keres-update-fixture-v1";
const FIXTURE_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRK2lXaWdSSDVsUXpMcGlBZnpEdm0zMkc1djNaaFZPdlBtYXlXbWs1Zi9TREtjSGo1ckZTWm5mcWEzQnRrN04rNjJwNmt1M1VET21QRmdGRlh4bFBDN0QyQjh3MENoZGc4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzg3NTIzMTU0CWZpbGU6Zml4dHVyZS5iaW4KdXkyZ3l1cUU0RVhVcmdYN0FJS3huK2hjSUhoL29EcXJGQkR0azQ1YVd4NUJmRUJsZkQ3MXFDTlA4OUtsZlYwVUxLVnZ0empQVkNUb01jem5kYVIvQVE9PQo=";

struct FeedServer {
    port: u16,
    shutdown: Arc<AtomicBool>,
}

impl FeedServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        listener.set_nonblocking(true).unwrap();
        std::thread::spawn(move || {
            while !flag.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let port = port;
                        std::thread::spawn(move || handle(stream, port));
                    }
                    Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self { port, shutdown }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.port, path)
    }
}

impl Drop for FeedServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
    }
}

fn handle(mut stream: TcpStream, port: u16) {
    let mut buffer = [0u8; 8192];
    let read = match stream.read(&mut buffer) {
        Ok(read) => read,
        Err(_) => return,
    };
    let request = String::from_utf8_lossy(&buffer[..read]);
    let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();

    let (status, content_type, body): (&str, &str, Vec<u8>) = match path.as_str() {
        "/latest.json" => {
            let feed = format!(
                r#"{{"version":"9.9.9","notes":"loopback proof","platforms":{{"{pk}":{{"signature":"{sig}","url":"http://127.0.0.1:{port}/artifact.zip"}}}}}}"#,
                pk = platform_key(),
                sig = FIXTURE_SIGNATURE,
            );
            ("200 OK", "application/json", feed.into_bytes())
        }
        "/artifact.zip" => (
            "200 OK",
            "application/octet-stream",
            FIXTURE_PAYLOAD.to_vec(),
        ),
        "/huge-feed" => ("200 OK", "application/json", vec![b'x'; 2048]),
        _ => ("404 Not Found", "text/plain", b"not found".to_vec()),
    };

    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(&body);
}

#[derive(Clone)]
struct RecordingInstaller {
    staged: Arc<std::sync::RwLock<Vec<String>>>,
}

impl RecordingInstaller {
    fn new() -> Self {
        Self {
            staged: Arc::new(std::sync::RwLock::new(Vec::new())),
        }
    }
}

impl Installer for RecordingInstaller {
    fn install(&self, staged: &std::path::Path) -> Result<(), KeresError> {
        self.staged
            .write()
            .unwrap()
            .push(staged.to_string_lossy().to_string());
        Ok(())
    }
}

#[test]
fn loopback_feed_check_download_verify_and_stage_end_to_end() {
    let server = FeedServer::start();
    let feed_url = server.url("/latest.json");

    let installer = RecordingInstaller::new();
    let staged_dir = tempfile::tempdir().unwrap();
    let manager = UpdateManager::new(
        Box::new(UreqFetcher {
            timeout: Some(std::time::Duration::from_secs(10)),
        }),
        Box::new(installer.clone()),
        staged_dir.path().to_path_buf(),
        "0.1.0".to_string(),
    );

    match manager.check(&feed_url).unwrap() {
        UpdateCheckOutcome::Available { info } => {
            assert_eq!(info.available_version, "9.9.9");
            assert!(info.artifact_url.starts_with("http://127.0.0.1:"));
            let staged = manager.download_and_install(&info).unwrap();
            assert!(std::path::Path::new(&staged).exists());
            assert_eq!(
                std::fs::read(&staged).unwrap(),
                FIXTURE_PAYLOAD,
                "staged bytes must be the verified payload"
            );
        }
        other => panic!("expected an available update, got {other:?}"),
    }
    assert_eq!(
        installer.staged.read().unwrap().len(),
        1,
        "the installer seam must receive exactly the staged file"
    );
}

#[test]
fn loopback_tampered_artifact_is_refused_before_staging() {
    let server = FeedServer::start();
    let feed_url = server.url("/latest.json");

    let manager = UpdateManager::new(
        Box::new(TamperingFetcher {
            inner: UreqFetcher {
                timeout: Some(std::time::Duration::from_secs(10)),
            },
        }),
        Box::new(RecordingInstaller::new()),
        tempfile::tempdir().unwrap().path().to_path_buf(),
        "0.1.0".to_string(),
    );

    let info = match manager.check(&feed_url).unwrap() {
        UpdateCheckOutcome::Available { info } => info,
        other => panic!("expected available, got {other:?}"),
    };
    assert_eq!(
        manager.download_and_install(&info).unwrap_err().code,
        "UPDATE_SIGNATURE_INVALID"
    );
}

/// Wraps the real fetcher but flips the first byte of any artifact response.
struct TamperingFetcher {
    inner: UreqFetcher,
}

impl FeedFetcher for TamperingFetcher {
    fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, KeresError> {
        let mut bytes = self.inner.fetch(url, max_bytes)?;
        if url.ends_with("/artifact.zip") && !bytes.is_empty() {
            bytes[0] ^= 0x01;
        }
        Ok(bytes)
    }
}

#[test]
fn feed_size_cap_rejects_oversized_manifests_via_real_http() {
    let server = FeedServer::start();
    let fetcher = UreqFetcher {
        timeout: Some(std::time::Duration::from_secs(10)),
    };
    let result = fetcher.fetch(&server.url("/huge-feed"), 1024);
    assert!(result.is_err());
    assert_eq!(
        result.unwrap_err().code,
        "UPDATE_ARTIFACT_TOO_LARGE",
        "oversized feed must be refused, never parsed"
    );
}
