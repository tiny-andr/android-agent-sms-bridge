//! Loopback-only HTTP/1.x test-control server (std only, no extra crates).
//!
//! * binds `127.0.0.1` only
//! * every request must carry `X-SMSBridge-Test-Token` (constant-time compare)
//! * header block <= 8 KiB, body <= 64 KiB, socket read/write timeout 2 s
//! * at most 4 in-flight connections; the 5th gets an immediate `503 busy`
//! * error bodies are fixed JSON; request content is never echoed or logged

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use super::config::{BIND_FAILED_CODE, BIND_FAILED_EXIT};
use super::protocol::{
    action_error_body, error_body_for, log_listening, log_stopped, ok_body, ActionError, ActionOk,
    ErrorCode,
};

pub const MAX_HEADER_BYTES: usize = 8192;
pub const MAX_BODY_BYTES: usize = 65536;
pub const MAX_INFLIGHT: usize = 4;
pub const SOCKET_TIMEOUT: Duration = Duration::from_secs(2);
pub const STATE_PATH: &str = "/test/v1/state";
pub const ACTIONS_PATH: &str = "/test/v1/actions";
pub const SHUTDOWN_PATH: &str = "/test/v1/shutdown";

/// The UI-side sink that executes whitelisted actions on the app thread.
pub trait TestActions: Send + Sync + 'static {
    /// Snapshot object merged behind `ok` and `protocol`.
    fn state(&self) -> Result<Value, ActionError>;
    /// Execute one already-authenticated action request.
    fn act(&self, action: &str, args: &Value) -> Result<ActionOk, ActionError>;
    /// Ask the app to flush state and exit. The reply is sent before exit.
    fn shutdown(&self) -> Result<(), ActionError>;
}

/// Returned when `127.0.0.1:port` cannot be bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindError {
    pub code: &'static str,
    pub exit_code: i32,
}

pub struct TestServer;

impl TestServer {
    /// Bind `addr` (callers pass `127.0.0.1:<port>`), start the acceptor thread
    /// and return a handle that owns shutdown. Non-loopback addresses are
    /// refused so the control surface can never listen on a LAN interface.
    pub fn bind(
        addr: SocketAddr,
        actions: Arc<dyn TestActions>,
        token: String,
    ) -> Result<TestServerHandle, BindError> {
        if !addr.ip().is_loopback() {
            return Err(BindError {
                code: BIND_FAILED_CODE,
                exit_code: BIND_FAILED_EXIT,
            });
        }
        let listener = TcpListener::bind(addr).map_err(|_| BindError {
            code: BIND_FAILED_CODE,
            exit_code: BIND_FAILED_EXIT,
        })?;
        let local_addr = listener.local_addr().map_err(|_| BindError {
            code: BIND_FAILED_CODE,
            exit_code: BIND_FAILED_EXIT,
        })?;
        log_listening(local_addr.port());

        let shutdown = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicUsize::new(0));
        let workers: Arc<std::sync::Mutex<Vec<JoinHandle<()>>>> =
            Arc::new(std::sync::Mutex::new(Vec::new()));

        let acceptor = {
            let shutdown = shutdown.clone();
            let active = active.clone();
            let workers = workers.clone();
            let token = Arc::new(token);
            thread::Builder::new()
                .name("test-ctl-accept".into())
                .spawn(move || {
                    accept_loop(
                        listener,
                        actions,
                        token,
                        shutdown,
                        active,
                        workers,
                    );
                })
                .map_err(|_| BindError {
                    code: BIND_FAILED_CODE,
                    exit_code: BIND_FAILED_EXIT,
                })?
        };

        Ok(TestServerHandle {
            addr: local_addr,
            shutdown,
            acceptor: Some(acceptor),
            workers,
        })
    }
}

pub struct TestServerHandle {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    acceptor: Option<JoinHandle<()>>,
    workers: Arc<std::sync::Mutex<Vec<JoinHandle<()>>>>,
}

impl TestServerHandle {
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Stop accepting, wake the acceptor, and join workers with a bounded wait
    /// (in-flight actions time out on their own; nothing here blocks forever).
    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        // Wake a blocking accept() with one loopback connection.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(500));
        if let Some(acceptor) = self.acceptor.take() {
            let _ = acceptor.join();
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let mut guard = match self.workers.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let mut remaining = Vec::with_capacity(guard.len());
            let mut all_done = true;
            for handle in guard.drain(..) {
                if handle.is_finished() {
                    let _ = handle.join();
                } else {
                    all_done = false;
                    remaining.push(handle);
                }
            }
            *guard = remaining;
            let empty = guard.is_empty();
            drop(guard);
            if empty || (all_done && empty) {
                break;
            }
            if Instant::now() >= deadline {
                // Detach stragglers; they only hold loopback sockets with a
                // 2 s timeout and will exit on their own.
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        log_stopped();
    }
}

impl Drop for TestServerHandle {
    fn drop(&mut self) {
        if self.acceptor.is_some() {
            self.stop();
        }
    }
}

fn accept_loop(
    listener: TcpListener,
    actions: Arc<dyn TestActions>,
    token: Arc<String>,
    shutdown: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
    workers: Arc<std::sync::Mutex<Vec<JoinHandle<()>>>>,
) {
    loop {
        let (stream, _peer) = match listener.accept() {
            Ok(pair) => pair,
            Err(_) => {
                if shutdown.load(Ordering::SeqCst) {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
                continue;
            }
        };
        if shutdown.load(Ordering::SeqCst) {
            drop(stream);
            break;
        }
        let slot = active.fetch_add(1, Ordering::SeqCst);
        if slot >= MAX_INFLIGHT {
            active.fetch_sub(1, Ordering::SeqCst);
            // Immediate busy: no queueing, no action slot. Drain the small
            // incoming request first so the client can actually read the 503
            // instead of hitting a TCP reset.
            let mut stream = stream;
            drain_request(&mut stream);
            let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));
            let _ = write_response(&mut stream, ErrorCode::Busy, &error_body_for(ErrorCode::Busy));
            let _ = stream.shutdown(std::net::Shutdown::Both);
            continue;
        }
        let actions = actions.clone();
        let token = token.clone();
        let active_worker = active.clone();
        let spawned = thread::Builder::new()
            .name("test-ctl-worker".into())
            .spawn(move || {
                let mut stream = stream;
                serve_connection(&mut stream, actions.as_ref(), token.as_str());
                active_worker.fetch_sub(1, Ordering::SeqCst);
            });
        match spawned {
            Ok(handle) => {
                if let Ok(mut guard) = workers.lock() {
                    // Opportunistically reap finished handles so long runs do
                    // not accumulate them.
                    let mut keep = Vec::with_capacity(guard.len() + 1);
                    for old in guard.drain(..) {
                        if old.is_finished() {
                            let _ = old.join();
                        } else {
                            keep.push(old);
                        }
                    }
                    keep.push(handle);
                    *guard = keep;
                }
            }
            Err(_) => {
                active.fetch_sub(1, Ordering::SeqCst);
            }
        }
    }
}

enum ReadFailure {
    TooLarge,
    Closed,
}

/// Best-effort bounded drain of one request on a busy connection. Never
/// blocks the acceptor for long: at most ~250 ms without data, 8 KiB head and
/// 64 KiB body.
fn drain_request(stream: &mut TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let mut buf: Vec<u8> = Vec::with_capacity(1024);
    let mut tmp = [0u8; 1024];
    let head = loop {
        if let Some((end, sep)) = find_header_end(&buf) {
            if end > MAX_HEADER_BYTES {
                return;
            }
            break Some((end, sep));
        }
        if buf.len() > MAX_HEADER_BYTES {
            return;
        }
        match stream.read(&mut tmp) {
            Ok(0) => return,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        }
    };
    let Some((end, sep)) = head else { return };
    let parsed = parse_head(&buf[..end]);
    let content_length = parsed
        .and_then(|h| h.header("content-length").map(str::to_string))
        .and_then(|raw| raw.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_BODY_BYTES);
    let mut missing = content_length.saturating_sub(buf.len() - (end + sep));
    while missing > 0 {
        let want = missing.min(tmp.len());
        match stream.read(&mut tmp[..want]) {
            Ok(0) => break,
            Ok(n) => missing -= n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((pos, 4));
    }
    if let Some(pos) = buf.windows(2).position(|w| w == b"\n\n") {
        return Some((pos, 2));
    }
    None
}

/// Read until the header terminator, keeping any body bytes already received.
fn read_head(stream: &mut TcpStream) -> Result<(Vec<u8>, Vec<u8>), ReadFailure> {
    let mut buf: Vec<u8> = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        if let Some((end, sep)) = find_header_end(&buf) {
            if end > MAX_HEADER_BYTES {
                return Err(ReadFailure::TooLarge);
            }
            let head = buf[..end].to_vec();
            let rest = buf[end + sep..].to_vec();
            return Ok((head, rest));
        }
        if buf.len() > MAX_HEADER_BYTES {
            return Err(ReadFailure::TooLarge);
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Err(ReadFailure::Closed),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(ReadFailure::Closed),
        }
    }
}

struct ParsedHead {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
}

impl ParsedHead {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn parse_head(head: &[u8]) -> Option<ParsedHead> {
    let text = std::str::from_utf8(head).ok()?;
    let mut lines = text.split('\n').map(|l| l.trim_end_matches('\r'));
    let request_line = lines.next()?;
    let mut parts = request_line.split(' ').filter(|p| !p.is_empty());
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let version = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if !version.starts_with("HTTP/1.") {
        return None;
    }
    if !method.bytes().all(|b| b.is_ascii_uppercase()) || method.is_empty() {
        return None;
    }
    let path = target.split('?').next().unwrap_or("").to_string();
    if !path.starts_with('/') {
        return None;
    }
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line.split_once(':')?;
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return None;
        }
        headers.push((name, value.trim().to_string()));
    }
    Some(ParsedHead {
        method,
        path,
        headers,
    })
}

fn serve_connection(stream: &mut TcpStream, actions: &dyn TestActions, token: &str) {
    let _ = stream.set_read_timeout(Some(SOCKET_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));

    let (head_bytes, body_prefix) = match read_head(stream) {
        Ok(pair) => pair,
        Err(ReadFailure::TooLarge) => {
            let _ = write_response(
                stream,
                ErrorCode::BadRequest,
                &error_body_for(ErrorCode::BadRequest),
            );
            return;
        }
        Err(_) => return,
    };
    let head = match parse_head(&head_bytes) {
        Some(h) => h,
        None => {
            let _ = write_response(
                stream,
                ErrorCode::BadRequest,
                &error_body_for(ErrorCode::BadRequest),
            );
            return;
        }
    };

    // Authentication comes first: every /test/v1/* request needs the token,
    // including unknown routes and wrong methods.
    let presented = head.header("x-smsbridge-test-token");
    if !token_matches(token, presented) {
        let _ = write_response(
            stream,
            ErrorCode::Unauthorized,
            &error_body_for(ErrorCode::Unauthorized),
        );
        return;
    }

    let (method, path) = (head.method.as_str(), head.path.as_str());
    let expected_method = match path {
        STATE_PATH | ACTIONS_PATH | SHUTDOWN_PATH => {
            if path == STATE_PATH {
                "GET"
            } else {
                "POST"
            }
        }
        _ => {
            let _ = write_response(stream, ErrorCode::NotFound, &error_body_for(ErrorCode::NotFound));
            return;
        }
    };
    if method != expected_method {
        let _ = write_response(
            stream,
            ErrorCode::MethodNotAllowed,
            &error_body_for(ErrorCode::MethodNotAllowed),
        );
        return;
    }

    // State is a GET without a body.
    if path == STATE_PATH {
        let (status, body) = match actions.state() {
            Ok(Value::Object(fields)) => (200u16, ok_body(fields)),
            Ok(_) => (500, error_body_for(ErrorCode::InternalError)),
            Err(err) => (err.status, action_error_body(&err)),
        };
        let _ = write_status(stream, status, &body);
        return;
    }

    // POST routes require a JSON content type and a bounded body.
    let is_json = head
        .header("content-type")
        .map(|ct| {
            ct.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
        .unwrap_or(false);
    if !is_json {
        let _ = write_response(
            stream,
            ErrorCode::UnsupportedMediaType,
            &error_body_for(ErrorCode::UnsupportedMediaType),
        );
        return;
    }
    let content_length = match head.header("content-length") {
        Some(raw) => match raw.parse::<usize>() {
            Ok(n) => n,
            Err(_) => {
                let _ = write_response(
                    stream,
                    ErrorCode::BadRequest,
                    &error_body_for(ErrorCode::BadRequest),
                );
                return;
            }
        },
        None => 0,
    };
    if content_length > MAX_BODY_BYTES {
        let _ = write_response(
            stream,
            ErrorCode::PayloadTooLarge,
            &error_body_for(ErrorCode::PayloadTooLarge),
        );
        return;
    }

    let mut body = body_prefix;
    body.truncate(content_length);
    while body.len() < content_length {
        let mut chunk = [0u8; 4096];
        let want = (content_length - body.len()).min(chunk.len());
        match stream.read(&mut chunk[..want]) {
            Ok(0) => {
                let _ = write_response(
                    stream,
                    ErrorCode::BadRequest,
                    &error_body_for(ErrorCode::BadRequest),
                );
                return;
            }
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        }
    }

    let parsed: Value = match serde_json::from_slice(&body) {
        Ok(v @ Value::Object(_)) => v,
        _ => {
            let _ = write_response(
                stream,
                ErrorCode::BadRequest,
                &error_body_for(ErrorCode::BadRequest),
            );
            return;
        }
    };
    let obj = parsed.as_object().expect("checked object");

    if path == ACTIONS_PATH {
        let Some(action) = obj.get("action").and_then(Value::as_str) else {
            let _ = write_response(
                stream,
                ErrorCode::BadRequest,
                &error_body_for(ErrorCode::BadRequest),
            );
            return;
        };
        let empty = Map::new();
        let args = match obj.get("args") {
            None | Some(Value::Null) => &empty,
            Some(Value::Object(map)) => map,
            Some(_) => {
                let _ = write_response(
                    stream,
                    ErrorCode::BadRequest,
                    &error_body_for(ErrorCode::BadRequest),
                );
                return;
            }
        };
        match actions.act(action, &Value::Object(args.clone())) {
            Ok(ActionOk { action_seq, result }) => {
                let mut fields = Map::new();
                fields.insert("action_seq".to_string(), json!(action_seq));
                fields.insert("result".to_string(), result);
                let _ = write_status(stream, 200, &ok_body(fields));
            }
            Err(err) => {
                let _ = write_status(stream, err.status, &action_error_body(&err));
            }
        }
        return;
    }

    // POST /test/v1/shutdown
    match actions.shutdown() {
        Ok(()) => {
            let mut fields = Map::new();
            fields.insert("shutting_down".to_string(), json!(true));
            let _ = write_status(stream, 200, &ok_body(fields));
        }
        Err(err) => {
            let _ = write_status(stream, err.status, &action_error_body(&err));
        }
    }
}

fn token_matches(expected: &str, presented: Option<&str>) -> bool {
    let expected = expected.as_bytes();
    let Some(presented) = presented else {
        return false;
    };
    let lower = presented.to_ascii_lowercase();
    let presented = lower.as_bytes();
    if presented.len() != expected.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..expected.len() {
        diff |= expected[i] ^ presented[i];
    }
    diff == 0
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Error",
    }
}

fn write_status(stream: &mut TcpStream, status: u16, body: &Value) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(body).unwrap_or_else(|_| {
        br#"{"ok":false,"protocol":"smsbridge-test/1","error":{"code":"internal_error","message":"internal error"}}"#.to_vec()
    });
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        reason_phrase(status),
        bytes.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&bytes)?;
    stream.flush()
}

fn write_response(stream: &mut TcpStream, code: ErrorCode, body: &Value) -> std::io::Result<()> {
    write_status(stream, code.status(), body)
}
