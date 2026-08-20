//! SOCKS5 authentication bridge (Stage 8).
//!
//! Stock Chromium accepts `--proxy-server=socks5://host:port` but rejects
//! credentialed SOCKS5 URLs (`socks5://user:pass@host:port`) with
//! `ERR_NO_SUPPORTED_PROXIES`, so an authenticated SOCKS5 profile cannot be
//! launched directly. This module bridges the gap: it listens on a credential-
//! free local endpoint (`socks5://127.0.0.1:<port>`), accepts CONNECT requests
//! from the browser, opens the upstream connection to the real proxy, performs
//! RFC 1929 username/password authentication, and relays bytes both ways.
//!
//! Credentials never leave the process: they live only inside this module and
//! are never logged, persisted, or sent to the browser. The bridge is tied to a
//! runtime and is torn down when that runtime stops.
//!
//! [`SocksBridgeMap`] is the shared registry used by engine providers. It maps
//! a runtime ID to its running bridge so both Chromium and the Gecko engines
//! can launch credentialed SOCKS5 proxies without embedding credentials in the
//! browser launch arguments.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::errors::KeresError;
use crate::network::proxy;
use crate::profile::model::ProxyProtocol;

const SOCKS5_VERSION: u8 = 0x05;
const METHOD_NO_AUTH: u8 = 0x00;

const CMD_CONNECT: u8 = 0x01;
const ATYP_IPV4: u8 = 0x01;
const ATYP_DOMAIN: u8 = 0x03;
const ATYP_IPV6: u8 = 0x04;

const REP_SUCCESS: u8 = 0x00;
const REP_GENERAL_FAILURE: u8 = 0x01;
const REP_NOT_ALLOWED: u8 = 0x02;
const REP_CONNECTION_REFUSED: u8 = 0x05;

const AUTH_VERSION: u8 = 0x01;
const AUTH_SUCCESS: u8 = 0x00;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// A running local SOCKS5 bridge for one authenticated upstream proxy.
pub struct SocksBridge {
    local_port: u16,
    clients: Arc<Mutex<Vec<TcpStream>>>,
    threads: Arc<Mutex<Vec<JoinHandle<()>>>>,
    shutdown: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
}

impl SocksBridge {
    /// Starts a bridge for a credentialed SOCKS5 proxy URL. The URL must be
    /// `socks5://user:pass@host:port`; anything else is rejected so a mistake
    /// fails loudly instead of silently bypassing the proxy.
    pub fn start_from_url(url: &str) -> Result<Self, KeresError> {
        let target = proxy::parse_proxy_url(url)?;
        if target.protocol != ProxyProtocol::Socks5 {
            return Err(KeresError::network_configuration_invalid(
                "a bridge is only needed and supported for SOCKS5 proxies",
            ));
        }
        let (username, password) = target.userinfo.ok_or_else(|| {
            KeresError::network_configuration_invalid(
                "the SOCKS5 proxy URL must carry credentials to bridge",
            )
        })?;

        let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| {
            KeresError::network_proxy_unavailable(format!(
                "unable to bind the local bridge listener: {error}"
            ))
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|error| KeresError::network_proxy_unavailable(error.to_string()))?;
        let local_port = listener
            .local_addr()
            .map_err(|error| KeresError::network_proxy_unavailable(error.to_string()))?
            .port();

        let clients = Arc::new(Mutex::new(Vec::<TcpStream>::new()));
        let threads = Arc::new(Mutex::new(Vec::<JoinHandle<()>>::new()));
        let shutdown = Arc::new(AtomicBool::new(false));

        let upstream_host = target.host.clone();
        let upstream_port = target.port;

        let accept_thread = std::thread::Builder::new()
            .name(format!("socks-bridge-{local_port}"))
            .spawn({
                let clients = Arc::clone(&clients);
                let threads = Arc::clone(&threads);
                let shutdown = Arc::clone(&shutdown);
                let upstream_host = upstream_host.clone();
                let username = username.clone();
                let password = password.clone();
                move || {
                    accept_loop(
                        listener,
                        clients,
                        threads,
                        shutdown,
                        upstream_host,
                        upstream_port,
                        (username, password),
                    )
                }
            })
            .map_err(|error| {
                KeresError::network_proxy_unavailable(format!(
                    "unable to start the local bridge thread: {error}"
                ))
            })?;

        log::info!(
            "started local SOCKS5 bridge on 127.0.0.1:{local_port} for upstream {}:{}",
            target.host,
            target.port
        );
        Ok(SocksBridge {
            local_port,
            clients,
            threads,
            shutdown,
            accept_thread: Some(accept_thread),
        })
    }

    /// The credential-free local endpoint handed to the browser.
    pub fn local_proxy_url(&self) -> String {
        format!("socks5://127.0.0.1:{}", self.local_port)
    }

    /// The port the local listener is bound to. Used by diagnostics and tests.
    #[cfg(test)]
    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    /// Stops the bridge: raises the shutdown flag, closes every active client
    /// connection so relays unblock, joins the accept thread, then joins all
    /// handler threads. Idempotent.
    pub fn stop(&mut self) {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        {
            let mut clients = self
                .clients
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for client in clients.iter_mut() {
                let _ = client.shutdown(Shutdown::Both);
            }
        }
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        let handlers = self
            .threads
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .drain(..)
            .collect::<Vec<_>>();
        for handle in handlers {
            let _ = handle.join();
        }
        log::info!(
            "stopped local SOCKS5 bridge on 127.0.0.1:{}",
            self.local_port
        );
    }
}

impl Drop for SocksBridge {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Per-runtime registry of running SOCKS5 bridges.
///
/// Engine providers hold one shared map. [`resolve`](SocksBridgeMap::resolve)
/// starts a bridge on first use for a credentialed SOCKS5 URL and reuses it
/// for the same runtime; [`stop`](SocksBridgeMap::stop) tears it down when the
/// runtime stops. URLs that do not need bridging pass through unchanged.
pub struct SocksBridgeMap {
    bridges: Mutex<HashMap<String, SocksBridge>>,
}

impl Default for SocksBridgeMap {
    fn default() -> Self {
        Self::new()
    }
}

impl SocksBridgeMap {
    pub fn new() -> Self {
        Self {
            bridges: Mutex::new(HashMap::new()),
        }
    }

    /// Rewrites a credentialed SOCKS5 proxy URL into a local credential-free
    /// endpoint, starting a bridge for `runtime_id` if needed. Other URLs pass
    /// through unchanged; `None` stays `None`.
    pub fn resolve(
        &self,
        runtime_id: &str,
        proxy_url: &Option<String>,
    ) -> Result<Option<String>, KeresError> {
        let Some(url) = proxy_url else {
            return Ok(None);
        };
        let parsed = proxy::parse_proxy_url(url)?;
        if parsed.protocol != ProxyProtocol::Socks5 || parsed.userinfo.is_none() {
            return Ok(Some(url.clone()));
        }
        if let Ok(bridges) = self.bridges.lock() {
            if let Some(bridge) = bridges.get(runtime_id) {
                return Ok(Some(bridge.local_proxy_url()));
            }
        }
        let bridge = SocksBridge::start_from_url(url)?;
        let local = bridge.local_proxy_url();
        if let Ok(mut bridges) = self.bridges.lock() {
            bridges.insert(runtime_id.to_string(), bridge);
        }
        Ok(Some(local))
    }

    /// Stops and removes the bridge for a runtime. Idempotent.
    pub fn stop(&self, runtime_id: &str) {
        if let Ok(mut bridges) = self.bridges.lock() {
            if let Some(mut bridge) = bridges.remove(runtime_id) {
                bridge.stop();
            }
        }
    }
}

fn accept_loop(
    listener: TcpListener,
    clients: Arc<Mutex<Vec<TcpStream>>>,
    threads: Arc<Mutex<Vec<JoinHandle<()>>>>,
    shutdown: Arc<AtomicBool>,
    upstream_host: String,
    upstream_port: u16,
    credentials: (String, String),
) {
    let (username, password) = credentials;
    while !shutdown.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                let _ = stream.set_nodelay(true);
                // Accepted streams can inherit the listener's non-blocking mode
                // on some platforms; force blocking so handshake reads block.
                let _ = stream.set_nonblocking(false);
                if let Ok(mut guard) = clients.lock() {
                    if let Ok(registered) = stream.try_clone() {
                        guard.push(registered);
                    }
                }
                let handle = std::thread::Builder::new().spawn({
                    let clients = Arc::clone(&clients);
                    let shutdown = Arc::clone(&shutdown);
                    let upstream_host = upstream_host.clone();
                    let username = username.clone();
                    let password = password.clone();
                    move || {
                        let _ = handle_client(
                            stream,
                            clients,
                            shutdown,
                            &upstream_host,
                            upstream_port,
                            &username,
                            &password,
                        );
                    }
                });
                if let Ok(handle) = handle {
                    if let Ok(mut guard) = threads.lock() {
                        guard.push(handle);
                    }
                }
            }
            Err(_) => {
                // Non-blocking listener: pause briefly and retry until told to
                // stop.
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

fn handle_client(
    mut client: TcpStream,
    clients: Arc<Mutex<Vec<TcpStream>>>,
    shutdown: Arc<AtomicBool>,
    upstream_host: &str,
    upstream_port: u16,
    username: &str,
    password: &str,
) -> Result<(), KeresError> {
    let peer = client.peer_addr().ok();
    let target = socks5_handshake(&mut client)?;
    if shutdown.load(Ordering::SeqCst) {
        return Ok(());
    }

    let upstream =
        match connect_authenticated(upstream_host, upstream_port, username, password, &target) {
            Ok(upstream) => {
                let _ = client.write_all(&[
                    SOCKS5_VERSION,
                    REP_SUCCESS,
                    0x00,
                    ATYP_IPV4,
                    0x00,
                    0x00,
                    0x00,
                    0x00,
                    0x00,
                    0x00,
                ]);
                upstream
            }
            Err((code, message)) => {
                let reply = [
                    SOCKS5_VERSION,
                    code,
                    0x00,
                    ATYP_IPV4,
                    0x00,
                    0x00,
                    0x00,
                    0x00,
                    0x00,
                    0x00,
                ];
                let _ = client.write_all(&reply);
                log::warn!(
                    "bridge connection to {upstream_host}:{upstream_port} failed: {message}"
                );
                return Ok(());
            }
        };

    let client_copy = client
        .try_clone()
        .map_err(|error| KeresError::network_proxy_unavailable(error.to_string()))?;
    let upstream_copy = upstream
        .try_clone()
        .map_err(|error| KeresError::network_proxy_unavailable(error.to_string()))?;

    let a = std::thread::Builder::new().spawn(move || relay(client, upstream_copy));
    let b = std::thread::Builder::new().spawn(move || relay(upstream, client_copy));

    match (a, b) {
        (Ok(a), Ok(b)) => {
            let _ = a.join();
            let _ = b.join();
        }
        _ => {
            // The relay threads failed to start; the moved sockets close when
            // the closures are dropped.
            log::warn!("unable to start bridge relay threads");
        }
    }

    if let Some(peer) = peer {
        if let Ok(mut guard) = clients.lock() {
            guard.retain(|connection| connection.peer_addr().ok() != Some(peer));
        }
    }
    Ok(())
}

fn relay(mut from: TcpStream, mut to: TcpStream) {
    let mut buf = [0u8; 8192];
    loop {
        match from.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if to.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
        }
    }
    // Half-close only: signal EOF downstream with a FIN without tearing down
    // the reverse direction, so the peer still receives everything that was
    // already buffered.
    let _ = to.shutdown(Shutdown::Write);
}

/// Performs the client side of the SOCKS5 handshake: greeting (no-auth) and the
/// CONNECT request. Returns the upstream target as a printable address.
fn socks5_handshake(client: &mut TcpStream) -> Result<String, KeresError> {
    let greeting = read_exact(client, 2)?;
    if greeting[0] != SOCKS5_VERSION {
        return Err(KeresError::network_proxy_unavailable(
            "the browser did not speak SOCKS5",
        ));
    }
    let method_count = greeting[1] as usize;
    let mut methods = vec![0u8; method_count];
    read_into(client, &mut methods)?;
    if !methods.contains(&METHOD_NO_AUTH) {
        return Err(KeresError::network_proxy_unavailable(
            "the browser offered no usable SOCKS5 authentication method",
        ));
    }
    client
        .write_all(&[SOCKS5_VERSION, METHOD_NO_AUTH])
        .map_err(|error| KeresError::network_proxy_unavailable(error.to_string()))?;

    let request = read_exact(client, 4)?;
    if request[0] != SOCKS5_VERSION {
        return Err(KeresError::network_proxy_unavailable(
            "the browser sent a malformed SOCKS5 request",
        ));
    }
    if request[1] != CMD_CONNECT {
        return Err(KeresError::network_proxy_unavailable(format!(
            "unsupported SOCKS5 command {} (only CONNECT is bridged)",
            request[1]
        )));
    }

    let address = match request[3] {
        ATYP_IPV4 => {
            let octets = read_exact(client, 4)?;
            format!("{}.{}.{}.{}", octets[0], octets[1], octets[2], octets[3])
        }
        ATYP_DOMAIN => {
            let len = read_exact(client, 1)?[0] as usize;
            let domain = read_exact(client, len)?;
            String::from_utf8_lossy(&domain).to_string()
        }
        ATYP_IPV6 => {
            let octets = read_exact(client, 16)?;
            let groups: Vec<String> = octets
                .chunks(2)
                .map(|pair| format!("{:02x}{:02x}", pair[0], pair[1]))
                .collect();
            format!(
                "{}:{}:{}:{}:{}:{}:{}:{}",
                groups[0],
                groups[1],
                groups[2],
                groups[3],
                groups[4],
                groups[5],
                groups[6],
                groups[7]
            )
        }
        other => {
            return Err(KeresError::network_proxy_unavailable(format!(
                "unsupported SOCKS5 address type {other}"
            )));
        }
    };
    let port_bytes = read_exact(client, 2)?;
    let port = u16::from_be_bytes([port_bytes[0], port_bytes[1]]);
    Ok(format!("{address}:{port}"))
}

/// Connects to the upstream proxy, negotiates the SOCKS5 method, performs
/// RFC 1929 authentication when requested, and issues the CONNECT.
/// Returns the connected stream, or a SOCKS5 reply code with a message.
fn connect_authenticated(
    upstream_host: &str,
    upstream_port: u16,
    username: &str,
    password: &str,
    target: &str,
) -> Result<TcpStream, (u8, String)> {
    let mut upstream = connect_with_timeout(upstream_host, upstream_port).map_err(|error| {
        (
            REP_CONNECTION_REFUSED,
            format!("unable to reach the upstream proxy: {error}"),
        )
    })?;

    // Greeting: offer no-auth and username/password; the upstream chooses.
    upstream
        .write_all(&[SOCKS5_VERSION, 0x02, METHOD_NO_AUTH, 0x02])
        .map_err(|error| {
            (
                REP_GENERAL_FAILURE,
                format!("greeting write failed: {error}"),
            )
        })?;
    let method_reply = read_exact(&mut upstream, 2).map_err(|error| {
        (
            REP_GENERAL_FAILURE,
            format!("greeting reply failed: {error}"),
        )
    })?;
    if method_reply[0] != SOCKS5_VERSION {
        return Err((
            REP_GENERAL_FAILURE,
            "the upstream proxy did not accept the SOCKS5 greeting".to_string(),
        ));
    }
    match method_reply[1] {
        METHOD_NO_AUTH => {}
        0x02 => {
            let mut auth = Vec::with_capacity(3 + username.len() + password.len());
            auth.push(AUTH_VERSION);
            auth.push(username.len() as u8);
            auth.extend_from_slice(username.as_bytes());
            auth.push(password.len() as u8);
            auth.extend_from_slice(password.as_bytes());
            upstream
                .write_all(&auth)
                .map_err(|error| (REP_GENERAL_FAILURE, format!("auth write failed: {error}")))?;
            let reply = read_exact(&mut upstream, 2)
                .map_err(|error| (REP_GENERAL_FAILURE, format!("auth reply failed: {error}")))?;
            if reply[0] != AUTH_VERSION || reply[1] != AUTH_SUCCESS {
                return Err((
                    REP_NOT_ALLOWED,
                    "the proxy rejected the credentials".to_string(),
                ));
            }
        }
        other => {
            return Err((
                REP_NOT_ALLOWED,
                format!("the upstream proxy chose an unsupported method ({other})"),
            ));
        }
    }

    let (address, port) = split_target(target);
    let mut request = vec![SOCKS5_VERSION, CMD_CONNECT, 0x00];
    match address.parse::<std::net::Ipv4Addr>() {
        Ok(ipv4) => {
            request.push(ATYP_IPV4);
            request.extend_from_slice(&ipv4.octets());
        }
        Err(_) => match address.parse::<std::net::Ipv6Addr>() {
            Ok(ipv6) => {
                request.push(ATYP_IPV6);
                request.extend_from_slice(&ipv6.octets());
            }
            Err(_) => {
                let domain = address.as_bytes();
                request.push(ATYP_DOMAIN);
                request.push(domain.len() as u8);
                request.extend_from_slice(domain);
            }
        },
    }
    request.extend_from_slice(&port.to_be_bytes());
    upstream.write_all(&request).map_err(|error| {
        (
            REP_GENERAL_FAILURE,
            format!("CONNECT write failed: {error}"),
        )
    })?;

    let response = read_exact(&mut upstream, 4).map_err(|error| {
        (
            REP_GENERAL_FAILURE,
            format!("CONNECT reply failed: {error}"),
        )
    })?;
    if response[0] != SOCKS5_VERSION || response[1] != REP_SUCCESS {
        let code = if response[1] == REP_NOT_ALLOWED {
            REP_NOT_ALLOWED
        } else {
            response[1]
        };
        return Err((
            code,
            "the upstream proxy refused the connection".to_string(),
        ));
    }
    // Consume the BND.ADDR / BND.PORT of the success reply. The address type is
    // `response[3]`; skipping the port bytes would corrupt the relayed stream
    // with stale bytes.
    match response[3] {
        ATYP_IPV4 => {
            let mut rest = vec![0u8; 6];
            read_into(&mut upstream, &mut rest)
                .map_err(|error| (REP_GENERAL_FAILURE, error.message))?;
        }
        ATYP_DOMAIN => {
            let len = read_exact(&mut upstream, 1)
                .map_err(|error| (REP_GENERAL_FAILURE, error.message))?[0]
                as usize;
            let mut rest = vec![0u8; len + 2];
            read_into(&mut upstream, &mut rest)
                .map_err(|error| (REP_GENERAL_FAILURE, error.message))?;
        }
        ATYP_IPV6 => {
            let mut rest = vec![0u8; 18];
            read_into(&mut upstream, &mut rest)
                .map_err(|error| (REP_GENERAL_FAILURE, error.message))?;
        }
        other => {
            return Err((
                REP_GENERAL_FAILURE,
                format!("malformed bind address type {other}"),
            ));
        }
    }
    Ok(upstream)
}

fn connect_with_timeout(host: &str, port: u16) -> std::io::Result<TcpStream> {
    let target = format!("{host}:{port}");
    let addrs: Vec<SocketAddr> = target.as_str().to_socket_addrs()?.collect();
    if addrs.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no addresses resolved",
        ));
    }
    let mut last = std::io::Error::new(std::io::ErrorKind::TimedOut, "connect timed out");
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(stream) => {
                // connect_timeout leaves the socket non-blocking on Windows;
                // restore blocking mode so handshake and relay reads block as
                // expected instead of returning WouldBlock.
                stream.set_nonblocking(false)?;
                return Ok(stream);
            }
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn split_target(target: &str) -> (&str, u16) {
    match target.rsplit_once(':') {
        Some((address, port)) => (address, port.parse().unwrap_or(0)),
        None => (target, 0),
    }
}

fn read_exact(stream: &mut TcpStream, len: usize) -> Result<Vec<u8>, KeresError> {
    let mut buf = vec![0u8; len];
    read_into(stream, &mut buf)?;
    Ok(buf)
}

fn read_into(stream: &mut TcpStream, buf: &mut [u8]) -> Result<(), KeresError> {
    let mut filled = 0;
    while filled < buf.len() {
        match stream.read(&mut buf[filled..]) {
            Ok(0) => {
                return Err(KeresError::network_proxy_unavailable(
                    "the peer closed the connection mid-handshake",
                ));
            }
            Ok(n) => filled += n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(KeresError::network_proxy_unavailable(error.to_string()));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A minimal authenticated upstream SOCKS5 server used to exercise the
    /// bridge end to end without any real network access.
    struct FakeUpstream {
        listener: TcpListener,
        username: String,
        password: String,
        deny_auth: bool,
    }

    impl FakeUpstream {
        fn start(username: &str, password: &str, deny_auth: bool) -> (FakeUpstream, u16) {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let upstream = FakeUpstream {
                listener,
                username: username.to_string(),
                password: password.to_string(),
                deny_auth,
            };
            (upstream, port)
        }

        /// Accepts one authenticated CONNECT and echoes back one line. Returns
        /// the credentials and target it observed, or None on auth failure.
        fn serve_one(&self) -> Option<(String, String, String)> {
            let (mut conn, _) = self.listener.accept().ok()?;
            let greeting = read_exact(&mut conn, 2).ok()?;
            assert_eq!(greeting[0], SOCKS5_VERSION);
            let mut methods = vec![0u8; greeting[1] as usize];
            read_into(&mut conn, &mut methods).ok()?;
            conn.write_all(&[SOCKS5_VERSION, 0x02]).ok()?;

            let auth_header = read_exact(&mut conn, 2).ok()?;
            assert_eq!(auth_header[0], AUTH_VERSION);
            let uname = read_exact(&mut conn, auth_header[1] as usize).ok()?;
            let plen = read_exact(&mut conn, 1).ok()?[0] as usize;
            let passwd = read_exact(&mut conn, plen).ok()?;

            if self.deny_auth
                || uname.as_slice() != self.username.as_bytes()
                || passwd.as_slice() != self.password.as_bytes()
            {
                conn.write_all(&[AUTH_VERSION, 0x01]).ok()?;
                return None;
            }
            conn.write_all(&[AUTH_VERSION, AUTH_SUCCESS]).ok()?;

            let request = read_exact(&mut conn, 4).ok()?;
            assert_eq!(request[0], SOCKS5_VERSION);
            assert_eq!(request[1], CMD_CONNECT);
            let address = match request[3] {
                ATYP_IPV4 => {
                    let octets = read_exact(&mut conn, 4).ok()?;
                    format!("{}.{}.{}.{}", octets[0], octets[1], octets[2], octets[3])
                }
                ATYP_DOMAIN => {
                    let len = read_exact(&mut conn, 1).ok()?[0] as usize;
                    String::from_utf8_lossy(&read_exact(&mut conn, len).ok()?).to_string()
                }
                ATYP_IPV6 => {
                    let octets = read_exact(&mut conn, 16).ok()?;
                    format!("{:?}", octets)
                }
                other => panic!("unexpected atyp {other}"),
            };
            let port_bytes = read_exact(&mut conn, 2).ok()?;
            let port = u16::from_be_bytes([port_bytes[0], port_bytes[1]]);
            conn.write_all(&[
                SOCKS5_VERSION,
                REP_SUCCESS,
                0x00,
                ATYP_IPV4,
                0x00,
                0x00,
                0x00,
                0x00,
                0x00,
                0x00,
            ])
            .ok()?;
            // Immediately send upstream data: the tunnel must deliver these
            // bytes before anything else (catches BND.PORT parsing bugs that
            // leak stale bytes into the relayed stream).
            conn.write_all(b"HELO").ok()?;

            let mut echoed = [0u8; 16];
            let n = conn.read(&mut echoed).ok()?;
            conn.write_all(&echoed[..n]).ok()?;
            Some((
                String::from_utf8_lossy(&uname).to_string(),
                String::from_utf8_lossy(&passwd).to_string(),
                format!("{address}:{port}"),
            ))
        }
    }

    /// The client side of the SOCKS5 handshake through the bridge, ending with
    /// an echoed byte round-trip to verify the tunnel.
    fn client_round_trip(bridge_port: u16, target: &str) -> Result<String, String> {
        let mut conn =
            TcpStream::connect(("127.0.0.1", bridge_port)).map_err(|error| error.to_string())?;
        conn.write_all(&[SOCKS5_VERSION, 0x01, METHOD_NO_AUTH])
            .map_err(|error| error.to_string())?;
        let greeting = read_exact(&mut conn, 2).map_err(|error| error.message)?;
        assert_eq!(greeting, [SOCKS5_VERSION, METHOD_NO_AUTH]);

        let (address, port) = split_target(target);
        let mut request = vec![SOCKS5_VERSION, CMD_CONNECT, 0x00];
        match address.parse::<std::net::Ipv4Addr>() {
            Ok(ipv4) => {
                request.push(ATYP_IPV4);
                request.extend_from_slice(&ipv4.octets());
            }
            Err(_) => {
                let domain = address.as_bytes();
                request.push(ATYP_DOMAIN);
                request.push(domain.len() as u8);
                request.extend_from_slice(domain);
            }
        }
        request.extend_from_slice(&port.to_be_bytes());
        conn.write_all(&request)
            .map_err(|error| error.to_string())?;
        let reply = read_exact(&mut conn, 10).map_err(|error| error.message)?;
        assert_eq!(reply[0], SOCKS5_VERSION);
        if reply[1] != REP_SUCCESS {
            return Err(format!("client got reply code {}", reply[1]));
        }

        let mut hello = [0u8; 4];
        conn.read_exact(&mut hello)
            .map_err(|error| error.to_string())?;
        assert_eq!(
            &hello, b"HELO",
            "upstream bytes after CONNECT must arrive intact"
        );

        conn.write_all(b"ping").map_err(|error| error.to_string())?;
        let mut echoed = [0u8; 4];
        conn.read_exact(&mut echoed)
            .map_err(|error| error.to_string())?;
        assert_eq!(&echoed, b"ping");
        Ok("ok".to_string())
    }

    #[test]
    fn start_rejects_non_credentialed_urls() {
        assert!(SocksBridge::start_from_url("socks5://127.0.0.1:1080").is_err());
        assert!(SocksBridge::start_from_url("http://user:pass@127.0.0.1:8080").is_err());
        assert!(SocksBridge::start_from_url("not-a-url").is_err());
    }

    #[test]
    fn start_reports_the_local_endpoint() {
        let bridge = SocksBridge::start_from_url("socks5://user:pass@127.0.0.1:9999").unwrap();
        assert_eq!(
            bridge.local_proxy_url(),
            format!("socks5://127.0.0.1:{}", bridge.local_port())
        );
        let mut bridge = bridge;
        bridge.stop();
    }

    #[test]
    fn bridges_authenticated_socks5_end_to_end() {
        let (upstream, port) = FakeUpstream::start("user", "s3cret", false);
        let mut bridge =
            SocksBridge::start_from_url(&format!("socks5://user:s3cret@127.0.0.1:{port}")).unwrap();
        let upstream_guard = std::thread::spawn(move || upstream.serve_one());
        let client_result = client_round_trip(bridge.local_port(), "203.0.113.9:443");
        let observed = upstream_guard.join().unwrap();
        assert_eq!(client_result.unwrap(), "ok");
        let (uname, passwd, target) = observed.expect("auth should have succeeded");
        assert_eq!(uname, "user");
        assert_eq!(passwd, "s3cret");
        assert_eq!(target, "203.0.113.9:443");
        bridge.stop();
    }

    #[test]
    fn bridge_relays_domain_targets() {
        let (upstream, port) = FakeUpstream::start("user", "pass", false);
        let mut bridge =
            SocksBridge::start_from_url(&format!("socks5://user:pass@127.0.0.1:{port}")).unwrap();
        let upstream_guard = std::thread::spawn(move || upstream.serve_one());
        let client_result = client_round_trip(bridge.local_port(), "example.com:443");
        let observed = upstream_guard.join().unwrap();
        assert_eq!(client_result.unwrap(), "ok");
        assert_eq!(observed.unwrap().2, "example.com:443");
        bridge.stop();
    }

    #[test]
    fn bridge_surfaces_upstream_auth_failures() {
        let (upstream, port) = FakeUpstream::start("user", "wrong", true);
        let mut bridge =
            SocksBridge::start_from_url(&format!("socks5://user:pass@127.0.0.1:{port}")).unwrap();
        let upstream_guard = std::thread::spawn(move || upstream.serve_one());
        let client_result = client_round_trip(bridge.local_port(), "203.0.113.9:443");
        let observed = upstream_guard.join().unwrap();
        assert!(observed.is_none(), "upstream should have denied auth");
        assert_eq!(client_result.unwrap_err(), "client got reply code 2");
        bridge.stop();
    }

    #[test]
    fn stop_is_idempotent_and_releases_the_port() {
        let bridge = SocksBridge::start_from_url("socks5://u:p@127.0.0.1:9999").unwrap();
        let port = bridge.local_port();
        let mut bridge = bridge;
        bridge.stop();
        bridge.stop();
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let _ = listener;
    }

    /// Live check: bridge a real credentialed SOCKS5 proxy and fetch a real
    /// page through it, proving the tunnel carries browser-style traffic.
    /// Needs `KERES_TEST_SOCKS_URL=socks5://user:pass@host:port`; skipped
    /// otherwise so the suite stays hermetic.
    #[test]
    fn live_bridge_fetches_through_real_proxy() {
        let Ok(url) = std::env::var("KERES_TEST_SOCKS_URL") else {
            eprintln!("skipping: set KERES_TEST_SOCKS_URL to a credentialed socks5 URL");
            return;
        };
        let mut bridge = SocksBridge::start_from_url(&url).unwrap();
        let proxy = ureq::Proxy::new(bridge.local_proxy_url())
            .expect("bridge URL should form a valid proxy config");
        let agent = ureq::AgentBuilder::new()
            .proxy(proxy)
            .timeout(Duration::from_secs(25))
            .build();
        let response = agent
            .get("https://example.com/")
            .call()
            .expect("the page should load through the bridge and proxy");
        assert!(
            response.status() == 200 || response.status() == 304,
            "unexpected status {}",
            response.status()
        );
        let body = response.into_string().unwrap();
        assert!(
            body.contains("Example Domain"),
            "response body did not contain the expected page"
        );
        bridge.stop();
    }

    #[test]
    fn bridge_map_passes_through_urls_that_need_no_bridging() {
        let map = SocksBridgeMap::new();
        assert_eq!(map.resolve("rt_1", &None).unwrap(), None);
        assert_eq!(
            map.resolve("rt_1", &Some("socks5://127.0.0.1:9999".to_string()))
                .unwrap(),
            Some("socks5://127.0.0.1:9999".to_string())
        );
        assert_eq!(
            map.resolve("rt_1", &Some("http://127.0.0.1:9999".to_string()))
                .unwrap(),
            Some("http://127.0.0.1:9999".to_string())
        );
    }

    #[test]
    fn bridge_map_bridges_credentialed_socks5_and_reuses_per_runtime() {
        let map = SocksBridgeMap::new();
        let url = Some("socks5://user:pass@127.0.0.1:9999".to_string());
        let first = map.resolve("rt_1", &url).unwrap().unwrap();
        assert!(first.starts_with("socks5://127.0.0.1:"));
        assert_ne!(first, url.as_deref().unwrap());
        // Reuse for the same runtime.
        assert_eq!(map.resolve("rt_1", &url).unwrap().unwrap(), first);
        // A different runtime gets its own bridge.
        let other = map.resolve("rt_2", &url).unwrap().unwrap();
        assert!(other.starts_with("socks5://127.0.0.1:"));
        assert_ne!(other, first);
        // And that bridge is reused too.
        assert_eq!(map.resolve("rt_2", &url).unwrap().unwrap(), other);
    }

    #[test]
    fn bridge_map_stop_is_idempotent_and_starts_a_fresh_bridge_afterward() {
        let map = SocksBridgeMap::new();
        let url = Some("socks5://user:pass@127.0.0.1:9999".to_string());
        let before = map.resolve("rt_1", &url).unwrap().unwrap();
        map.stop("rt_1");
        map.stop("rt_1");
        let after = map.resolve("rt_1", &url).unwrap().unwrap();
        assert!(after.starts_with("socks5://127.0.0.1:"));
        let listener = TcpListener::bind(("127.0.0.1", port_of(&before))).unwrap();
        let _ = listener;
    }

    fn port_of(url: &str) -> u16 {
        url.rsplit(':').next().unwrap().parse().unwrap()
    }
}
