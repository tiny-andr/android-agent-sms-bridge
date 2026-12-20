//! Update pipeline for the Windows client.
//!
//! The updater reads a static JSON manifest published with each GitHub
//! release (`releases/latest/download/latest.json`). It is a plain release
//! asset, not the GitHub REST API, so checking for updates is not subject to
//! the anonymous API rate limit (60 requests/hour/IP) that used to surface as
//! HTTP 403.
//!
//! The manifest is also the trust anchor: its `asset.sha256` carries the
//! SHA-256 of the installer, so a mirror can only ever serve a byte-identical
//! installer. An entry whose installer has no digest is not offered at all
//! (fail closed): bytes fetched from a mirror have no other origin to answer
//! to, and the size alone authenticates nothing. Mirrors are tried in order for
//! the download only; the manifest itself is always fetched from GitHub.
//!
//! Unlike the LAN client (`smsbridge`), the GitHub release/download servers
//! live outside the LAN, so this module's HTTP agent is allowed to pick up the
//! system proxy from the environment (`HTTP_PROXY` / `HTTPS_PROXY` /
//! `ALL_PROXY`) and uses ureq's default trust roots (the bundled webpki-roots,
//! with the `ring` crypto provider that `main` installs process-wide).
//!
//! Manifest schema (`latest.json`):
//!   {
//!     "version": "2.2.5",
//!     "notes": "release notes shown in the UI",
//!     "asset": {
//!       "name": "Windows-SMSBridge-Client-Setup-2.2.5.exe",
//!       "size": 2496999,
//!       "sha256": "<64 hex digits>",
//!       "url": "https://github.com/.../releases/download/v2.2.5/..."
//!     }
//!   }
//!
//! Behaviour that must not change:
//!   · version check: static manifest, 8 s, only newer → `Some`
//!   · asset: `asset.name` matches `^Windows-SMSBridge-Client-Setup-.*\.exe$`
//!   · download: 5 sources in order, 15 s connect timeout, full fall-through,
//!     partial file deleted at the start of every attempt, size + SHA-256
//!     verified before the file is accepted; an empty digest refuses the
//!     download instead of accepting it unverified
//!   · install: detached `cmd.exe /c` that waits 2 s, runs the NSIS installer
//!     silently, then reopens the app; the caller then quits the process.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::core::i18n::t;

/// Static release manifest (a release asset, not the GitHub REST API).
const MANIFEST_URL: &str =
    "https://github.com/tiny-andr/android-agent-sms-bridge/releases/latest/download/latest.json";
/// Release page, linked from the error shown when a release has no digest.
const RELEASES_PAGE: &str = "https://github.com/tiny-andr/android-agent-sms-bridge/releases";
/// Asset name pattern: `^Windows-SMSBridge-Client-Setup-.*\.exe$` (no regex
/// dependency).
const ASSET_PREFIX: &str = "Windows-SMSBridge-Client-Setup-";
const ASSET_SUFFIX: &str = ".exe";
const UA: &str = "Windows-SMS-Bridge-Updater";
/// Version check timeout.
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
/// Connect timeout for each mirror attempt.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Empty prefix = GitHub direct, the rest are public mainland mirrors.
const SOURCES: [&str; 5] = [
    "",
    "https://ghfast.top/",
    "https://gh-proxy.com/",
    "https://ghproxy.net/",
    "https://ghproxy.site/",
];
const READ_BUF: usize = 64 * 1024;

/// The release asset (installer) discovered by [`check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateAsset {
    pub name: String,
    pub size: u64,
    /// Lowercase/uppercase hex from the manifest `asset.sha256`, empty when absent.
    pub sha256: String,
    /// `browser_download_url` — mirrors are prepended to this, never replacing it.
    pub url: String,
}

/// A newer release, ready to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundUpdate {
    pub version: String,
    pub notes: String,
    pub asset: UpdateAsset,
}

/// Dotted numeric compare, missing parts are 0. Returns 1 when `a > b`,
/// -1 when `a < b`, 0 when equal — same as the JS `compareVersions`.
pub fn compare_versions(a: &str, b: &str) -> i32 {
    let pa = version_parts(a);
    let pb = version_parts(b);
    let n = pa.len().max(pb.len());
    for i in 0..n {
        let x = pa.get(i).copied().unwrap_or(0);
        let y = pb.get(i).copied().unwrap_or(0);
        if x != y {
            return if x > y { 1 } else { -1 };
        }
    }
    0
}

fn version_parts(v: &str) -> Vec<i64> {
    v.split('.').map(js_parse_int).collect()
}

/// `parseInt(part, 10) || 0`: trim leading whitespace, optional sign, then the
/// longest run of leading ASCII digits (no digits at all → 0).
fn js_parse_int(part: &str) -> i64 {
    let bytes = part.as_bytes();
    let mut i = 0;
    while i < bytes.len() && (bytes[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
        neg = bytes[i] == b'-';
        i += 1;
    }
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if start == i {
        return 0;
    }
    let n: i64 = part[start..i].parse().unwrap_or(i64::MAX);
    if neg {
        -n
    } else {
        n
    }
}

/// Equivalent of `/^Windows-SMSBridge-Client-Setup-.*\.exe$/` (case-sensitive, `.` in
/// the middle can be empty, `.exe` must be the final suffix).
fn is_installer_asset(name: &str) -> bool {
    match name.strip_prefix(ASSET_PREFIX) {
        Some(rest) => rest.ends_with(ASSET_SUFFIX),
        None => false,
    }
}

/// Agent for the static manifest: overall 8 s budget, env proxy allowed.
fn check_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .try_proxy_from_env(true)
        .timeout(CHECK_TIMEOUT)
        .build()
}

/// Agent for mirror downloads: 15 s to connect, no overall budget (matching
/// the JS, which only clears its timer once the response headers arrive).
fn download_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .try_proxy_from_env(true)
        .timeout_connect(CONNECT_TIMEOUT)
        .build()
}

fn http_error(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, _) => format!("HTTP {code}"),
        ureq::Error::Transport(t) => t.to_string(),
    }
}

fn source_label(prefix: &str) -> &str {
    if prefix.is_empty() {
        "github"
    } else {
        prefix
            .strip_prefix("https://")
            .unwrap_or(prefix)
            .trim_end_matches('/')
    }
}

/// Parse the static manifest. Returns `Some` only when the manifest version is
/// newer than `current_version`.
fn parse_manifest(text: &str, current_version: &str) -> Result<Option<FoundUpdate>, String> {
    let manifest: Value =
        serde_json::from_str(text).map_err(|e| format!("更新清单不是有效 JSON: {e}"))?;
    let tag = manifest.get("version").and_then(Value::as_str).unwrap_or("");
    let version = tag.strip_prefix('v').unwrap_or(tag).trim().to_string();
    if version.is_empty() {
        return Err("更新清单缺少 version".to_string());
    }
    if compare_versions(&version, current_version) <= 0 {
        return Ok(None);
    }
    let asset = manifest
        .get("asset")
        .ok_or_else(|| "更新清单缺少 asset".to_string())?;
    let name = asset
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if !is_installer_asset(&name) {
        return Err(format!("更新清单里的安装包名称不合法：{name}"));
    }
    let url = asset
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if url.is_empty() {
        return Err("更新清单缺少 asset.url".to_string());
    }
    Ok(Some(FoundUpdate {
        version,
        notes: manifest
            .get("notes")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        asset: UpdateAsset {
            name,
            size: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
            sha256: asset
                .get("sha256")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
            url,
        },
    }))
}

fn check_with_agent(
    agent: &ureq::Agent,
    url: &str,
    current_version: &str,
) -> Result<Option<FoundUpdate>, String> {
    let response = agent
        .get(url)
        .set("User-Agent", UA)
        .set("Accept", "application/json")
        .call()
        .map_err(http_error)?;
    let body = response.into_string().map_err(|e| e.to_string())?;
    parse_manifest(&body, current_version)
}

/// Query the static manifest and return `Some` only when it is newer than
/// `current_version`.
pub fn check(current_version: &str) -> Result<Option<FoundUpdate>, String> {
    let agent = check_agent();
    check_with_agent(&agent, MANIFEST_URL, current_version)
}

/// True when the found asset carries a usable SHA-256 (64 hex digits).
///
/// Everything downloaded here can come from one of the public mirrors, so the
/// manifest digest is the only value that authenticates those bytes. Without it
/// there is nothing to compare against and the download must not happen.
pub fn asset_is_verifiable(asset: &UpdateAsset) -> bool {
    asset.sha256.len() == 64 && asset.sha256.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The message shown when a release has an installer but no digest.
pub fn missing_digest_message(version: &str) -> String {
    format!(
        "更新到 {version} 已暂缓：该版本的安装包没有发布 SHA-256 摘要，无法确认下载内容是否被替换。\
请到 {RELEASES_PAGE} 手动下载。"
    )
}

/// Download the installer into `dir`, falling through the mirror list on any
/// failure. Returns the path of the verified file.
pub fn download(
    asset: &UpdateAsset,
    dir: &Path,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    // Fail closed before touching the network: an installer that cannot be
    // checked against a published digest is never written to disk.
    if !asset_is_verifiable(asset) {
        return Err(missing_digest_message(&asset.name));
    }
    fs::create_dir_all(dir).map_err(|e| format!("create_dir_all {}: {e}", dir.display()))?;
    let target = dir.join(&asset.name);
    let agent = download_agent();
    let mut last_error: Option<String> = None;

    for prefix in SOURCES {
        match attempt_download(&agent, prefix, asset, &target, &mut on_progress) {
            Ok(()) => return Ok(target),
            Err(err) => {
                eprintln!("[updater] {} failed: {err}", source_label(prefix));
                last_error = Some(err);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| "download failed".to_string()))
}

fn attempt_download(
    agent: &ureq::Agent,
    prefix: &str,
    asset: &UpdateAsset,
    target: &Path,
    on_progress: &mut impl FnMut(u64, u64),
) -> Result<(), String> {
    // Delete any partial file left by a previous attempt before starting.
    if target.exists() {
        fs::remove_file(target).map_err(|e| format!("remove {}: {e}", target.display()))?;
    }

    let url = format!("{prefix}{}", asset.url);
    let response = agent
        .get(&url)
        .set("User-Agent", UA)
        .call()
        .map_err(http_error)?;

    // total = content-length || asset.size || 0 (JS `Number(...) || asset.size || 0`).
    let total = response
        .header("content-length")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(asset.size);

    let mut reader = response.into_reader();
    let mut file = File::create(target).map_err(|e| format!("create {}: {e}", target.display()))?;
    let mut buf = vec![0u8; READ_BUF];
    let mut done: u64 = 0;
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => return Err(format!("read {url}: {e}")),
        };
        file.write_all(&buf[..n])
            .map_err(|e| format!("write {}: {e}", target.display()))?;
        done += n as u64;
        on_progress(done, total);
    }
    file.flush()
        .map_err(|e| format!("flush {}: {e}", target.display()))?;
    drop(file);

    let size = fs::metadata(target)
        .map_err(|e| format!("stat {}: {e}", target.display()))?
        .len();
    if asset.size > 0 && size != asset.size {
        return Err(format!("size {size}/{}", asset.size));
    }
    // download() already refused an empty digest; keep the check here too so a
    // direct caller can never accept unverified bytes.
    if !asset_is_verifiable(asset) {
        return Err(missing_digest_message(&asset.name));
    }
    let got = sha256_file(target)?;
    if !got.eq_ignore_ascii_case(&asset.sha256) {
        return Err("sha256 mismatch".to_string());
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; READ_BUF];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Runs the NSIS installer silently, then reopens the app. The installer cannot
/// replace files while we hold them, so it waits for this process to exit first;
/// the caller is expected to quit right after this returns.
pub fn install_and_restart(installer: &Path, exe: &Path) -> Result<(), String> {
    let cmd = format!(
        "timeout /t 2 /nobreak >nul & \"{}\" /S & start \"\" \"{}\"",
        installer.display(),
        exe.display()
    );
    let mut command = Command::new("cmd.exe");
    command.arg("/c");
    // Append the command line verbatim, exactly like the JS `spawn('cmd.exe',
    // ['/c', cmd])`: no re-quoting of the embedded quotes / `&`.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.raw_arg(&cmd);
        // windowsHide: true → CREATE_NO_WINDOW
        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    command.arg(&cmd);

    match command.spawn() {
        Ok(_child) => {
            // Detached: do not wait, do not kill on drop (std never does).
            Ok(())
        }
        Err(err) => {
            eprintln!("[updater] failed to start installer: {err}");
            Err(t(
                "无法启动安装程序：{msg}",
                &[("msg", &err.to_string())],
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest(version: &str) -> String {
        serde_json::json!({
            "version": version,
            "notes": "fixes",
            "asset": {
                "name": format!("Windows-SMSBridge-Client-Setup-{version}.exe"),
                "size": 123u64,
                "sha256": "a".repeat(64),
                "url": format!("https://example.invalid/v{version}/installer.exe")
            }
        })
        .to_string()
    }

    #[test]
    fn compare_versions_dotted_numeric() {
        // Equal when one side is just a prefix with implicit zeros.
        assert_eq!(compare_versions("2.1.0", "2.1"), 0);
        assert_eq!(compare_versions("2.1", "2.1.0"), 0);
        assert_eq!(compare_versions("2.0.0", "2"), 0);
        assert_eq!(compare_versions("2", "2.0.0.0"), 0);
        // Numeric, not lexicographic.
        assert_eq!(compare_versions("2.10.0", "2.9.9"), 1);
        assert_eq!(compare_versions("2.9.9", "2.10.0"), -1);
        assert_eq!(compare_versions("2.1.0.1", "2.1.0"), 1);
        assert_eq!(compare_versions("3", "2.99.99"), 1);
        assert_eq!(compare_versions("2.1.0", "2.1.1"), -1);
        // Missing / junk parts behave like `parseInt(x) || 0`.
        assert_eq!(compare_versions("", "0"), 0);
        assert_eq!(compare_versions("2.x.0", "2.0.0"), 0);
        assert_eq!(compare_versions("v2.1", "2.1"), -1); // 'v' parsed as 0, same as parseInt
        assert_eq!(compare_versions("2.1.0", "2.1.0"), 0);
    }

    #[test]
    fn manifest_offers_only_newer_versions() {
        let text = sample_manifest("2.2.5");
        let found = parse_manifest(&text, "2.2.4").unwrap().unwrap();
        assert_eq!(found.version, "2.2.5");
        assert_eq!(found.notes, "fixes");
        assert_eq!(
            found.asset.name,
            "Windows-SMSBridge-Client-Setup-2.2.5.exe"
        );
        assert_eq!(found.asset.size, 123);
        assert_eq!(found.asset.sha256, "a".repeat(64));
        assert_eq!(found.asset.url, "https://example.invalid/v2.2.5/installer.exe");
        assert!(asset_is_verifiable(&found.asset));
        assert_eq!(parse_manifest(&text, "2.2.5").unwrap(), None);
        assert_eq!(parse_manifest(&text, "2.3.0").unwrap(), None);

        // A leading `v` on the manifest version is tolerated.
        let mut with_v: Value = serde_json::from_str(&text).unwrap();
        with_v["version"] = "v2.2.5".into();
        assert_eq!(
            parse_manifest(&with_v.to_string(), "2.2.4")
                .unwrap()
                .unwrap()
                .version,
            "2.2.5"
        );
    }

    #[test]
    fn manifest_rejects_bad_payloads() {
        assert!(parse_manifest("not json", "2.2.4").is_err());
        assert!(parse_manifest("{}", "2.2.4").is_err());
        assert!(parse_manifest(r#"{"version":"2.2.5"}"#, "2.2.4").is_err());

        let mut bad_name: Value =
            serde_json::from_str(&sample_manifest("2.2.5")).unwrap();
        bad_name["asset"]["name"] = "evil.exe".into();
        assert!(parse_manifest(&bad_name.to_string(), "2.2.4").is_err());

        let mut no_url: Value = serde_json::from_str(&sample_manifest("2.2.5")).unwrap();
        no_url["asset"]["url"] = "".into();
        assert!(parse_manifest(&no_url.to_string(), "2.2.4").is_err());
    }

    #[test]
    fn manifest_without_digest_fails_verification() {
        let mut no_digest: Value =
            serde_json::from_str(&sample_manifest("2.2.5")).unwrap();
        no_digest["asset"]["sha256"] = "".into();
        let found = parse_manifest(&no_digest.to_string(), "2.2.4")
            .unwrap()
            .unwrap();
        assert!(!asset_is_verifiable(&found.asset));
        let err = download(
            &found.asset,
            &std::env::temp_dir().join("smsbridge-updater-empty-digest-test"),
            |_, _| {},
        )
        .expect_err("must refuse");
        assert!(err.contains("SHA-256"), "{err}");
    }

    #[test]
    fn installer_asset_regex_acceptance() {
        assert!(is_installer_asset("Windows-SMSBridge-Client-Setup-2.1.0.exe"));
        assert!(is_installer_asset("Windows-SMSBridge-Client-Setup-.exe"));
        assert!(is_installer_asset(
            "Windows-SMSBridge-Client-Setup-2.1.0-x64.exe"
        ));
        // Wrong suffix or prefix.
        assert!(!is_installer_asset(
            "Windows-SMSBridge-Client-Setup-2.1.0.exe.blockmap"
        ));
        assert!(!is_installer_asset("Windows-SMSBridge-Client-Setup-2.1.0.zip"));
        assert!(!is_installer_asset("Windows-SMSBridge-Client-Setup-2.1.0.msi"));
        assert!(!is_installer_asset("windows-smsbridge-client-setup-2.1.0.exe"));
        assert!(!is_installer_asset("Windows-SMSBridge-Client-Setup-2.1.0.EXE"));
        assert!(!is_installer_asset("Windows SMS Bridge_2.1.0_x64-setup.exe"));
        // The phone artifacts share the release but are not Windows installers.
        assert!(!is_installer_asset("SMSBridge-Server-Android-2.1.0.apk"));
        assert!(!is_installer_asset("SMSBridge-Client-Android-2.1.0.apk"));
        assert!(!is_installer_asset(""));
        assert!(!is_installer_asset("Windows-SMSBridge-Client-Setup-"));
    }

    #[test]
    fn an_asset_without_a_digest_is_not_verifiable() {
        let with_digest = |sha256: &str| UpdateAsset {
            name: "Windows-SMSBridge-Client-Setup-2.1.0.exe".to_string(),
            size: 1_234,
            sha256: sha256.to_string(),
            url: "https://example.invalid/x.exe".to_string(),
        };
        assert!(asset_is_verifiable(&with_digest(&"a".repeat(64))));
        assert!(asset_is_verifiable(&with_digest(&"0123456789abcdef".repeat(4))));
        // No digest at all.
        assert!(!asset_is_verifiable(&with_digest("")));
        // Truncated, over-long and non-hex values are just as unusable.
        assert!(!asset_is_verifiable(&with_digest(&"a".repeat(63))));
        assert!(!asset_is_verifiable(&with_digest(&"a".repeat(65))));
        assert!(!asset_is_verifiable(&with_digest(&"z".repeat(64))));
    }

    #[test]
    fn check_reads_static_manifest_over_http() {
        let body = sample_manifest("2.2.5");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 2048];
                let _ = std::io::Read::read(&mut stream, &mut request);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
            }
        });
        // A dedicated direct agent: this loopback server must never be proxied.
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(5))
            .build();
        let url = format!("http://{addr}/latest.json");
        let found = check_with_agent(&agent, &url, "2.2.4").unwrap().unwrap();
        assert_eq!(found.version, "2.2.5");
        assert_eq!(check_with_agent(&agent, &url, "2.2.5").unwrap(), None);
        server.join().unwrap();
    }

    #[test]
    fn download_refuses_an_asset_without_a_digest_before_any_request() {
        // Port 9 on localhost is closed; the call must fail on the digest check
        // and never reach the network, whatever the mirror list says.
        let asset = UpdateAsset {
            name: "Windows-SMSBridge-Client-Setup-2.1.0.exe".to_string(),
            size: 0,
            sha256: String::new(),
            url: "http://127.0.0.1:9/never-requested.exe".to_string(),
        };
        let dir = std::env::temp_dir().join("smsbridge-updater-nodigest-test");
        let err = download(&asset, &dir, |_, _| {}).expect_err("must refuse");
        assert!(err.contains("SHA-256"), "message should name the missing digest: {err}");
        assert!(err.contains("2.1.0"), "message should name the version: {err}");
        assert!(!dir.join(&asset.name).exists(), "nothing may be written to disk");
        assert!(!dir.exists(), "the download directory must not even be created");
    }

    #[test]
    fn progress_total_prefers_content_length() {
        // The progress total rule is only reachable via HTTP, but the clamping
        // logic is worth pinning down: a zero/missing header must fall back to
        // the release metadata size.
        let size = 1234u64;
        let total_from = |header: Option<&str>| {
            header
                .and_then(|v| v.trim().parse::<u64>().ok())
                .filter(|n| *n > 0)
                .unwrap_or(size)
        };
        assert_eq!(total_from(Some("987")), 987);
        assert_eq!(total_from(Some("0")), size);
        assert_eq!(total_from(Some("")), size);
        assert_eq!(total_from(None), size);
    }
}
