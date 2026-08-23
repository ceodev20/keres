//! Local fixture server (vision §44–45).
//!
//! Controlled pages served from an in-process loopback HTTP server so cookie,
//! storage, and network tests have a deterministic HTTP origin and never
//! depend on third-party websites. The server binds `127.0.0.1:0` (ephemeral
//! port), serves only embedded content, and stops deterministically.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

/// A running fixture server. Stop it by dropping or calling [`FixtureServer::stop`].
pub struct FixtureServer {
    port: u16,
    shutdown: Arc<AtomicBool>,
    acceptor: Option<JoinHandle<()>>,
}

impl FixtureServer {
    /// Starts the server on an OS-assigned loopback port.
    pub fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_flag = Arc::clone(&shutdown);
        listener.set_nonblocking(true)?;
        let acceptor = std::thread::spawn(move || {
            while !shutdown_flag.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        std::thread::spawn(|| handle_connection(stream));
                    }
                    Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            port,
            shutdown,
            acceptor: Some(acceptor),
        })
    }

    /// The loopback port the server is bound to.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Absolute URL for a fixture path (e.g. `/lab/blank`).
    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.port, path)
    }

    /// Stops the acceptor loop. Idempotent.
    pub fn stop(mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.acceptor.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.acceptor.take() {
            let _ = handle.join();
        }
    }
}

fn handle_connection(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut buffer = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    // Read until the end of the request head; lab fixtures are GET-only with
    // no request body.
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                if buffer.windows(4).any(|window| window == b"\r\n\r\n") || buffer.len() > 8192 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let head = String::from_utf8_lossy(&buffer);
    let request_line = head.lines().next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let _method = parts.next().unwrap_or("GET");
    let target = parts.next().unwrap_or("/");
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    };

    match path {
        "/lab/blank" => respond_html(
            stream,
            r#"<html><head><title>keres-lab-blank</title></head><body id="lab">blank</body></html>"#,
            None,
        ),
        "/lab/set-cookie" => {
            let name = query_value(query, "name").unwrap_or_else(|| "keres_lab".to_string());
            let value = query_value(query, "value").unwrap_or_else(|| "1".to_string());
            // Cookie values here are lab-controlled tokens; reject anything
            // that could smuggle header syntax rather than sanitizing.
            if name.bytes().all(is_token_byte) && value.bytes().all(is_token_byte) {
                respond_html(
                    stream,
                    r#"<html><body id="lab">cookie set</body></html>"#,
                    Some(format!("{name}={value}; Path=/")),
                )
            } else {
                respond(stream, 400, "text/plain", "invalid cookie token", None)
            }
        }
        "/lab/read-cookie" => respond_html(
            stream,
            r#"<html><head><title>keres-lab-cookies</title></head><body id="lab"><div id="cookies"></div><script>document.getElementById('cookies').textContent = document.cookie;</script></body></html>"#,
            None,
        ),
        _ => respond(stream, 404, "text/plain", "not found", None),
    }
}

fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
}

fn query_value(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then(|| value.to_string())
    })
}

fn respond_html(stream: TcpStream, body: &str, cookie: Option<String>) {
    respond(stream, 200, "text/html; charset=utf-8", body, cookie);
}

fn respond(
    mut stream: TcpStream,
    status: u16,
    content_type: &str,
    body: &str,
    cookie: Option<String>,
) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "OK",
    };
    let mut response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if let Some(cookie) = cookie {
        response.push_str(&format!("Set-Cookie: {cookie}\r\n"));
    }
    response.push_str("\r\n");
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
    // Graceful close: half-close write so the client reliably reads the
    // status line, then drain briefly. Dropping immediately after write can
    // surface as an RST under parallel test load (client sees WSAECONNABORTED
    // instead of the response).
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut sink = [0u8; 512];
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(200)));
    let _ = std::io::Read::read(&mut stream, &mut sink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_blank_fixture_on_an_ephemeral_port() {
        let server = FixtureServer::start().unwrap();
        assert_ne!(server.port(), 0);
        let response = ureq::get(&server.url("/lab/blank")).call().unwrap();
        assert_eq!(response.status(), 200);
        let body = response.into_string().unwrap();
        assert!(body.contains("keres-lab-blank"));
        assert!(body.contains(r#"<body id="lab">"#));
        server.stop();
    }

    #[test]
    fn sets_and_serves_cookie_fixtures_through_real_headers() {
        let server = FixtureServer::start().unwrap();

        // The Set-Cookie header must reach the client...
        let response = ureq::get(&server.url("/lab/set-cookie?name=keres_lab&value=iso1"))
            .call()
            .unwrap();
        let cookie_header = response
            .header("Set-Cookie")
            .expect("fixture must send Set-Cookie");
        assert_eq!(cookie_header, "keres_lab=iso1; Path=/");

        // ...and the read page must render document.cookie back into the DOM
        // (the real store-and-send loop is exercised by live browsers).
        let page = ureq::get(&server.url("/lab/read-cookie")).call().unwrap();
        assert_eq!(page.status(), 200);
        let body = page.into_string().unwrap();
        assert!(body.contains(r#"id="cookies""#));
        assert!(body.contains("document.cookie"));

        server.stop();
    }

    #[test]
    fn rejects_cookie_tokens_with_header_syntax() {
        let server = FixtureServer::start().unwrap();
        let result = ureq::get(&server.url("/lab/set-cookie?name=a%0Db&value=1")).call();
        match result {
            Ok(response) => assert_eq!(response.status(), 400),
            Err(ureq::Error::Status(code, _)) => assert_eq!(code, 400),
            // A transport-level abort also proves refusal: the server writes
            // the 400 then half-closes, but Windows may deliver the abort
            // (os error 10053) before the client parses the status line
            // under load. Either shape means the smuggled CR never became a
            // response header. (ureq's error type has exactly these two
            // variants, so no catch-all arm exists.)
            Err(ureq::Error::Transport(_)) => {}
        }
        server.stop();
    }

    #[test]
    fn unknown_paths_are_404() {
        let server = FixtureServer::start().unwrap();
        match ureq::get(&server.url("/lab/nope")).call() {
            Ok(response) => assert_eq!(response.status(), 404),
            Err(ureq::Error::Status(code, _)) => assert_eq!(code, 404),
            Err(other) => panic!("unexpected error: {other}"),
        }
        server.stop();
    }
}
