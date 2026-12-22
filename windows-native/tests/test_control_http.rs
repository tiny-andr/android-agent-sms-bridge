//! Loopback HTTP contract tests for the test-control server, driven against a
//! fake `TestActions` implementation over raw TCP. No window, no UI thread.

#![cfg(feature = "test-control")]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use windows_native::test_control::protocol::{ActionError, ActionOk};
use windows_native::test_control::server::{TestActions, TestServer};

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[derive(Default)]
struct FakeActions {
    state_calls: AtomicUsize,
    shutdown_calls: AtomicUsize,
    acts: Mutex<Vec<(String, Value)>>,
    entered: AtomicUsize,
    release: AtomicBool,
}

impl FakeActions {
    fn acts(&self) -> Vec<(String, Value)> {
        self.acts.lock().unwrap().clone()
    }
}

impl TestActions for FakeActions {
    fn state(&self) -> Result<Value, ActionError> {
        let n = self.state_calls.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(json!({
            "pid": 4242,
            "action_seq": 3,
            "state_calls": n,
            "ui": {"page": "main", "query": "", "theme": "dark", "ui_scale": 1.1}
        }))
    }

    fn act(&self, action: &str, args: &Value) -> Result<ActionOk, ActionError> {
        self.acts
            .lock()
            .unwrap()
            .push((action.to_string(), args.clone()));
        match action {
            "hold" => {
                self.entered.fetch_add(1, Ordering::SeqCst);
                let start = Instant::now();
                while !self.release.load(Ordering::SeqCst) {
                    if start.elapsed() > Duration::from_secs(10) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Ok(ActionOk {
                    action_seq: 10,
                    result: json!({"held": true}),
                })
            }
            "slow_timeout" => {
                std::thread::sleep(Duration::from_millis(150));
                Err(ActionError::app_timeout())
            }
            "fail" => Err(ActionError::internal()),
            other => Ok(ActionOk {
                action_seq: 7,
                result: json!({"echo": other, "args": args}),
            }),
        }
    }

    fn shutdown(&self) -> Result<(), ActionError> {
        self.shutdown_calls.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

struct Server {
    handle: Option<windows_native::test_control::server::TestServerHandle>,
    addr: SocketAddr,
    fake: Arc<FakeActions>,
}

impl Server {
    fn start() -> Self {
        let fake = Arc::new(FakeActions::default());
        let handle = TestServer::bind(
            "127.0.0.1:0".parse().unwrap(),
            fake.clone(),
            TOKEN.to_string(),
        )
        .expect("bind loopback ephemeral port");
        assert_eq!(handle.local_addr().ip().to_string(), "127.0.0.1");
        let addr = handle.local_addr();
        Self {
            handle: Some(handle),
            addr,
            fake,
        }
    }

    fn port(&self) -> u16 {
        self.addr.port()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.shutdown();
        }
    }
}

struct RawResponse {
    status: u16,
    body: String,
    json: Value,
}

fn read_response(mut stream: TcpStream) -> RawResponse {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read response");
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .unwrap_or_else(|| panic!("response has no header terminator: {text:?}"));
    let status: u16 = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("bad status line: {head:?}"));
    let json: Value = serde_json::from_str(body)
        .unwrap_or_else(|e| panic!("response body is not JSON ({e}): {body:?}"));
    RawResponse {
        status,
        body: body.to_string(),
        json,
    }
}

fn send_raw(port: u16, raw: &str) -> RawResponse {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback");
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    stream.write_all(raw.as_bytes()).expect("write request");
    stream.flush().unwrap();
    read_response(stream)
}

fn request(
    port: u16,
    method: &str,
    path: &str,
    token: Option<&str>,
    content_type: Option<&str>,
    body: &str,
) -> RawResponse {
    let mut raw = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n");
    if let Some(token) = token {
        raw.push_str(&format!("X-SMSBridge-Test-Token: {token}\r\n"));
    }
    if let Some(ct) = content_type {
        raw.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    if method == "POST" {
        raw.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    raw.push_str("\r\n");
    raw.push_str(body);
    send_raw(port, &raw)
}

fn post_action(port: u16, body: &str) -> RawResponse {
    request(
        port,
        "POST",
        "/test/v1/actions",
        Some(TOKEN),
        Some("application/json"),
        body,
    )
}

#[test]
fn missing_or_wrong_token_is_401_without_echoing_token() {
    let server = Server::start();
    let missing = request(server.port(), "GET", "/test/v1/state", None, None, "");
    assert_eq!(missing.status, 401);
    assert_eq!(missing.json["ok"], json!(false));
    assert_eq!(missing.json["protocol"], json!("smsbridge-test/1"));
    assert_eq!(missing.json["error"]["code"], json!("unauthorized"));
    assert_eq!(missing.json["error"]["message"], json!("missing or invalid test token"));

    let wrong_token = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    let wrong = request(server.port(), "GET", "/test/v1/state", Some(wrong_token), None, "");
    assert_eq!(wrong.status, 401);
    assert_eq!(wrong.json["error"]["code"], json!("unauthorized"));
    assert_eq!(wrong.json["error"]["message"], json!("missing or invalid test token"));
    assert!(!wrong.body.contains(wrong_token), "401 echoed the presented token");
    assert!(!wrong.body.contains(TOKEN), "401 echoed the real token");

    // Wrong token on POST routes is also 401, not 405/415/400.
    let wrong_post = request(
        server.port(),
        "POST",
        "/test/v1/actions",
        Some(wrong_token),
        Some("application/json"),
        r#"{"action":"app.ping"}"#,
    );
    assert_eq!(wrong_post.status, 401);
    assert!(!wrong_post.body.contains(wrong_token));

    // Shorter/uppercase variants: uppercase of the real token is accepted.
    let upper = request(
        server.port(),
        "GET",
        "/test/v1/state",
        Some(&TOKEN.to_uppercase()),
        None,
        "",
    );
    assert_eq!(upper.status, 200);
    assert_eq!(server.fake.state_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn oversize_body_is_413() {
    let server = Server::start();
    let header = format!(
        "POST /test/v1/actions HTTP/1.1\r\nHost: 127.0.0.1\r\nX-SMSBridge-Test-Token: {TOKEN}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        65536 + 1
    );
    let resp = send_raw(server.port(), &format!("{header}{{"));
    assert_eq!(resp.status, 413);
    assert_eq!(resp.json["error"]["code"], json!("payload_too_large"));

    // Exactly at the limit is not a 413 (here: malformed JSON -> 400).
    let body = " ".repeat(65536);
    let at_limit = post_action(server.port(), &body);
    assert_eq!(at_limit.status, 400);
    assert_eq!(at_limit.json["error"]["code"], json!("bad_request"));

    // Oversized header block is rejected without panicking.
    let huge = format!(
        "GET /test/v1/state HTTP/1.1\r\nX-Pad: {}\r\n\r\n",
        "a".repeat(9000)
    );
    let resp = send_raw(server.port(), &huge);
    assert!(resp.status == 400 || resp.status == 413 || resp.status == 431, "got {}", resp.status);
}

#[test]
fn bad_json_or_wrong_content_type_is_400_or_415() {
    let server = Server::start();

    let wrong_ct = request(
        server.port(),
        "POST",
        "/test/v1/actions",
        Some(TOKEN),
        Some("text/plain"),
        r#"{"action":"app.ping"}"#,
    );
    assert_eq!(wrong_ct.status, 415);
    assert_eq!(wrong_ct.json["error"]["code"], json!("unsupported_media_type"));

    let no_ct = request(
        server.port(),
        "POST",
        "/test/v1/actions",
        Some(TOKEN),
        None,
        r#"{"action":"app.ping"}"#,
    );
    assert_eq!(no_ct.status, 415);

    for bad in ["", "{", "not json", "[]", "\"str\"", "123", "null"] {
        let resp = post_action(server.port(), bad);
        assert_eq!(resp.status, 400, "body {bad:?}: {}", resp.body);
        assert_eq!(resp.json["error"]["code"], json!("bad_request"), "body {bad:?}");
    }

    // JSON content type with parameters is accepted.
    let ok = request(
        server.port(),
        "POST",
        "/test/v1/actions",
        Some(TOKEN),
        Some("application/json; charset=utf-8"),
        r#"{"action":"app.ping","args":{}}"#,
    );
    assert_eq!(ok.status, 200);

    // Missing action or non-object args is a 400.
    for body in [
        r#"{}"#,
        r#"{"action":42}"#,
        r#"{"action":"app.ping","args":[1]}"#,
        r#"{"action":"app.ping","args":"x"}"#,
    ] {
        let resp = post_action(server.port(), body);
        assert_eq!(resp.status, 400, "body {body}");
        assert_eq!(resp.json["error"]["code"], json!("bad_request"));
    }
}

#[test]
fn state_get_delegates_and_returns_protocol() {
    let server = Server::start();
    let resp = request(server.port(), "GET", "/test/v1/state", Some(TOKEN), None, "");
    assert_eq!(resp.status, 200);
    assert_eq!(resp.json["ok"], json!(true));
    assert_eq!(resp.json["protocol"], json!("smsbridge-test/1"));
    assert_eq!(resp.json["pid"], json!(4242));
    assert_eq!(resp.json["action_seq"], json!(3));
    assert_eq!(resp.json["ui"]["theme"], json!("dark"));
    assert_eq!(server.fake.state_calls.load(Ordering::SeqCst), 1);
    // One request per connection.
    let head = String::from_utf8_lossy(&[]).to_string();
    let _ = head;
    assert!(resp.body.starts_with(r#"{"ok":true,"protocol":"smsbridge-test/1""#), "{}", resp.body);
}

#[test]
fn action_response_embeds_result_and_seq() {
    let server = Server::start();
    let resp = post_action(
        server.port(),
        r#"{"action":"view.query","args":{"text":"验证码 836291"}}"#,
    );
    assert_eq!(resp.status, 200);
    assert_eq!(resp.json["ok"], json!(true));
    assert_eq!(resp.json["protocol"], json!("smsbridge-test/1"));
    assert_eq!(resp.json["action_seq"], json!(7));
    assert_eq!(resp.json["result"]["echo"], json!("view.query"));
    assert_eq!(resp.json["result"]["args"]["text"], json!("验证码 836291"));
    let acts = server.fake.acts();
    assert_eq!(acts.len(), 1);
    assert_eq!(acts[0].0, "view.query");
    assert_eq!(acts[0].1, json!({"text":"验证码 836291"}));

    // Missing args defaults to an empty object.
    let resp = post_action(server.port(), r#"{"action":"app.ping"}"#);
    assert_eq!(resp.status, 200);
    let acts = server.fake.acts();
    assert_eq!(acts[1], ("app.ping".to_string(), json!({})));
}

#[test]
fn shutdown_delegates_and_returns_shutting_down() {
    let server = Server::start();
    let resp = request(
        server.port(),
        "POST",
        "/test/v1/shutdown",
        Some(TOKEN),
        Some("application/json"),
        "{}",
    );
    assert_eq!(resp.status, 200);
    assert_eq!(resp.json["ok"], json!(true));
    assert_eq!(resp.json["protocol"], json!("smsbridge-test/1"));
    assert_eq!(resp.json["shutting_down"], json!(true));
    assert_eq!(server.fake.shutdown_calls.load(Ordering::SeqCst), 1);

    let bad = request(
        server.port(),
        "POST",
        "/test/v1/shutdown",
        Some(TOKEN),
        Some("application/json"),
        "nope",
    );
    assert_eq!(bad.status, 400);
    assert_eq!(server.fake.shutdown_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn unknown_action_is_400_unknown_action() {
    let server = Server::start();
    // The server itself forwards any action name; the action whitelist lives on
    // the UI layer. A fake action that reports `unknown_action` must surface as
    // 400 unknown_action without leaking details.
    let resp = post_action(server.port(), r#"{"action":"sync.all","args":{}}"#);
    assert_eq!(resp.status, 200); // fake echoes; see ui::test_control for the whitelist

    struct Rejecting;
    impl TestActions for Rejecting {
        fn state(&self) -> Result<Value, ActionError> {
            Ok(json!({}))
        }
        fn act(&self, _action: &str, _args: &Value) -> Result<ActionOk, ActionError> {
            Err(ActionError::unknown_action())
        }
        fn shutdown(&self) -> Result<(), ActionError> {
            Ok(())
        }
    }
    let handle = TestServer::bind(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(Rejecting),
        TOKEN.to_string(),
    )
    .unwrap();
    let port = handle.local_addr().port();
    let resp = post_action(port, r#"{"action":"sync.all"}"#);
    assert_eq!(resp.status, 400);
    assert_eq!(resp.json["ok"], json!(false));
    assert_eq!(resp.json["protocol"], json!("smsbridge-test/1"));
    assert_eq!(resp.json["error"]["code"], json!("unknown_action"));
    assert_eq!(resp.json["error"]["message"], json!("unknown action"));
    assert!(!resp.body.contains("sync.all"), "error echoed the action name");
    handle.shutdown();

    // Internal errors never leak details either.
    let resp = post_action(server.port(), r#"{"action":"fail"}"#);
    assert_eq!(resp.status, 500);
    assert_eq!(resp.json["error"]["code"], json!("internal_error"));
}

#[test]
fn wrong_method_is_405() {
    let server = Server::start();
    let get_actions = request(server.port(), "GET", "/test/v1/actions", Some(TOKEN), None, "");
    assert_eq!(get_actions.status, 405);
    assert_eq!(get_actions.json["error"]["code"], json!("method_not_allowed"));
    assert_eq!(get_actions.json["protocol"], json!("smsbridge-test/1"));

    let post_state = request(
        server.port(),
        "POST",
        "/test/v1/state",
        Some(TOKEN),
        Some("application/json"),
        "{}",
    );
    assert_eq!(post_state.status, 405);
    assert_eq!(post_state.json["error"]["code"], json!("method_not_allowed"));

    let get_shutdown = request(server.port(), "GET", "/test/v1/shutdown", Some(TOKEN), None, "");
    assert_eq!(get_shutdown.status, 405);

    let delete_state = request(server.port(), "DELETE", "/test/v1/state", Some(TOKEN), None, "");
    assert_eq!(delete_state.status, 405);
}

#[test]
fn unknown_path_is_404() {
    let server = Server::start();
    let resp = request(server.port(), "GET", "/test/v1/nope", Some(TOKEN), None, "");
    assert_eq!(resp.status, 404);
    assert_eq!(resp.json["error"]["code"], json!("not_found"));
    assert_eq!(resp.json["ok"], json!(false));
    assert_eq!(resp.json["protocol"], json!("smsbridge-test/1"));
    // 404 must not echo the path.
    assert!(!resp.body.contains("/test/v1/nope"));
    // Unauthenticated unknown path still gets 401 first.
    let unauth = request(server.port(), "GET", "/test/v1/nope", None, None, "");
    assert_eq!(unauth.status, 401);
}

#[test]
fn fifth_inflight_is_503_busy() {
    let server = Server::start();
    let port = server.port();

    let mut threads = Vec::new();
    for _ in 0..4 {
        threads.push(std::thread::spawn(move || {
            post_action(port, r#"{"action":"hold","args":{}}"#)
        }));
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.fake.entered.load(Ordering::SeqCst) < 4 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.fake.entered.load(Ordering::SeqCst), 4, "four actions should be in flight");

    // The fifth connection is answered immediately with 503 busy.
    let started = Instant::now();
    let busy = request(port, "GET", "/test/v1/state", Some(TOKEN), None, "");
    assert!(started.elapsed() < Duration::from_secs(1), "busy must not queue");
    assert_eq!(busy.status, 503);
    assert_eq!(busy.json["ok"], json!(false));
    assert_eq!(busy.json["protocol"], json!("smsbridge-test/1"));
    assert_eq!(busy.json["error"]["code"], json!("busy"));
    assert_eq!(busy.json["error"]["message"], json!("busy"));

    server.fake.release.store(true, Ordering::SeqCst);
    for thread in threads {
        let resp = thread.join().unwrap();
        assert_eq!(resp.status, 200, "{}", resp.body);
        assert_eq!(resp.json["result"]["held"], json!(true));
    }
    // Once the four finish, the server accepts requests again.
    let after = request(port, "GET", "/test/v1/state", Some(TOKEN), None, "");
    assert_eq!(after.status, 200);
}

#[test]
fn slow_action_is_504_app_timeout() {
    let server = Server::start();
    let resp = post_action(server.port(), r#"{"action":"slow_timeout","args":{}}"#);
    assert_eq!(resp.status, 504);
    assert_eq!(resp.json["ok"], json!(false));
    assert_eq!(resp.json["protocol"], json!("smsbridge-test/1"));
    assert_eq!(resp.json["error"]["code"], json!("app_timeout"));
    assert_eq!(resp.json["error"]["message"], json!("application did not respond in time"));
}

#[test]
fn bind_failure_reports_fixed_error() {
    let first = TestServer::bind(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(FakeActions::default()),
        TOKEN.to_string(),
    )
    .unwrap();
    let addr = first.local_addr();
    let second = TestServer::bind(addr, Arc::new(FakeActions::default()), TOKEN.to_string());
    let err = match second {
        Ok(_) => panic!("second bind on the same port must fail"),
        Err(err) => err,
    };
    assert_eq!(err.code, "test_control_bind_failed");
    assert_eq!(err.exit_code, 3);
    first.shutdown();
}
