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
//! installer. An entry without a valid digest/size is rejected (fail closed).
//! Mirrors are tried in order for the download only; the manifest itself is
//! always fetched from GitHub.
//!
//! Unlike the LAN client (`smsbridge`), the GitHub release/download servers
//! live outside the LAN, so this module's HTTP agent is allowed to pick up the
//! system proxy from the environment (`HTTP_PROXY` / `HTTPS_PROXY` /
//! `ALL_PROXY`) and uses ureq's default trust roots (the bundled webpki-roots,
//! with the `ring` crypto provider that `main` installs process-wide).
//!
//! Manifest schema (`latest.json`):
//!   {
//!     "version": "2.2.6",
//!     "notes": "release notes shown in the UI",
//!     "asset": {
//!       "name": "Windows-SMSBridge-Client-Setup-v2.2.6-win-x64.exe",
//!       "size": 2496999,
//!       "sha256": "<64 hex digits>",
//!       "url": "https://github.com/.../releases/download/v2.2.6/..."
//!     }
//!   }
//!
//! The release asset name is derived from `release-identity.json` plus the
//! numeric version: `<product>-v<major>.<minor>.<patch>-<platform>-<arch>.exe`.
//! The product token keeps the original `Windows-SMSBridge-Client-Setup-`
//! prefix, so older installed NSIS updaters (which match that prefix and
//! `.exe`) still recognise the file; this updater additionally enforces the
//! complete canonical name. Only a fully downloaded and verified
//! `<name>.part` is renamed to the final `.exe`.
//! Installation launches the Inno Setup installer directly with
//! `/SILENT /NORESTART /WAITPID=<own pid> /RELAUNCH=1`; after a successful
//! spawn the caller runs the app's normal graceful quit.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use crate::core::i18n::t;
use crate::core::release_identity::{installer_asset_name, is_canonical_installer_asset_name};

/// Static release manifest (a release asset, not the GitHub REST API).
const MANIFEST_URL: &str =
    "https://github.com/tiny-andr/android-agent-sms-bridge/releases/latest/download/latest.json";
/// Release page, linked from the error shown when a release has no digest.
const RELEASES_PAGE: &str = "https://github.com/tiny-andr/android-agent-sms-bridge/releases";
const UA: &str = "Windows-SMS-Bridge-Updater";
const MAX_MANIFEST_BYTES: usize = 64 * 1024;
const MAX_NOTES_BYTES: usize = 16 * 1024;
/// Hard ceiling for the installer; also the streaming download byte cap.
const MAX_ASSET_BYTES: u64 = 128 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;
/// Version check timeout.
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
/// Connect timeout for each mirror attempt.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const IO_TIMEOUT: Duration = Duration::from_secs(30);
/// Upper bound for one complete download attempt.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const CANCELLED: &str = "update cancelled";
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
    /// Lowercase/uppercase hex from the manifest `asset.sha256`.
    pub sha256: String,
    /// Release asset URL; mirrors are prepended to this, never replacing it.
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
/// -1 when `a < b`, 0 when equal. Inputs from the manifest are validated by
/// [`is_strict_version`] before this is used for update decisions.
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

fn version_parts(v: &str) -> Vec<u64> {
    v.split('.').map(|part| part.parse::<u64>().unwrap_or(0)).collect()
}

/// Strict dotted numeric version: two or more non-empty ASCII digit groups,
/// at most 64 bytes. No `v` prefix, whitespace, prerelease/build suffix or
/// signs are accepted.
pub fn is_strict_version(v: &str) -> bool {
    if v.is_empty() || v.len() > 64 {
        return false;
    }
    let mut groups = 0usize;
    for part in v.split('.') {
        if part.is_empty()
            || !part.bytes().all(|b| b.is_ascii_digit())
            || part.parse::<u64>().is_err()
        {
            return false;
        }
        groups += 1;
    }
    groups >= 2
}

/// The only installer filename this build accepts: the exact canonical name
/// derived from the shared release identity and a numeric
/// `<major>.<minor>.<patch>` version (`v` is filename-only).
fn is_installer_asset(name: &str) -> bool {
    name.len() <= 128 && is_canonical_installer_asset_name(name)
}

fn has_url_breakers(value: &str) -> bool {
    value
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
}

/// Asset URLs must be absolute HTTPS URLs without embedded credentials or
/// whitespace/control characters. Fragment-only links are not release assets.
fn validate_https_url(raw: &str) -> Result<String, String> {
    if raw.is_empty() || has_url_breakers(raw) {
        return Err("更新清单里的下载地址为空或包含空白/控制字符".to_string());
    }
    // Require the literal https://authority form as well. WHATWG URL parsing
    // would otherwise turn `https:///host` into a valid https URL.
    let literal_https = raw
        .as_bytes()
        .get(..8)
        .map_or(false, |prefix| prefix.eq_ignore_ascii_case(b"https://"));
    match raw.as_bytes().get(8) {
        Some(b'/') | Some(b'\\') | None => {
            return Err("更新清单里的下载地址缺少主机名".to_string());
        }
        _ => {}
    }
    if !literal_https {
        return Err("更新清单里的下载地址必须使用 HTTPS".to_string());
    }
    let parsed = Url::parse(raw).map_err(|e| format!("更新清单里的下载地址无效: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("更新清单里的下载地址必须使用 HTTPS".to_string());
    }
    if parsed.host_str().map_or(true, str::is_empty) {
        return Err("更新清单里的下载地址缺少主机名".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("更新清单里的下载地址不能包含用户名或密码".to_string());
    }
    Ok(parsed.to_string())
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

fn is_loopback_http_url(raw: &str) -> bool {
    Url::parse(raw).ok().map_or(false, |url| {
        url.scheme() == "http"
            && url.host_str().map_or(false, is_loopback_host)
            && url.username().is_empty()
            && url.password().is_none()
    })
}

/// Validate a request URL. Production accepts HTTPS only; plain HTTP is
/// allowed solely for loopback test servers.
fn validate_request_url(raw: &str, allow_loopback_http: bool) -> Result<(), String> {
    if raw.is_empty() || has_url_breakers(raw) {
        return Err("下载地址为空或包含空白/控制字符".to_string());
    }
    let parsed = Url::parse(raw).map_err(|e| format!("下载地址无效: {e}"))?;
    if parsed.scheme() == "http" && allow_loopback_http && is_loopback_http_url(raw) {
        return Ok(());
    }
    validate_https_url(raw).map(|_| ())
}

/// Agent for the static manifest: overall 8 s budget, env proxy allowed,
/// redirects handled manually so they can be counted and checked for HTTPS.
fn check_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .try_proxy_from_env(true)
        .redirects(0)
        .timeout(CHECK_TIMEOUT)
        .build()
}

/// Agent for mirror downloads: 15 s to connect, bounded reads/writes and a
/// bounded total attempt. Redirects are followed manually.
fn download_agent(use_proxy: bool) -> ureq::Agent {
    let mut builder = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout_read(IO_TIMEOUT)
        .timeout_write(IO_TIMEOUT)
        .timeout(DOWNLOAD_TIMEOUT);
    if use_proxy {
        builder = builder.try_proxy_from_env(true);
    }
    builder.build()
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

/// A redirect from an HTTPS request must never land on plain HTTP. Plain HTTP
/// is only reachable at all for loopback test servers.
fn redirect_target(
    current: &str,
    location: &str,
    allow_loopback_http: bool,
) -> Result<String, String> {
    if location.is_empty() || location.chars().any(|c| c.is_control()) {
        return Err("重定向缺少有效的 Location".to_string());
    }
    let base = Url::parse(current).map_err(|e| format!("无效的当前地址: {e}"))?;
    let next = base
        .join(location)
        .map_err(|e| format!("重定向地址无效: {e}"))?;
    if base.scheme() == "https" && next.scheme() != "https" {
        return Err("拒绝从 HTTPS 降级到 HTTP 的重定向".to_string());
    }
    let next_text = next.to_string();
    validate_request_url(&next_text, allow_loopback_http)?;
    Ok(next_text)
}

/// GET with a small manual redirect follower (at most [`MAX_REDIRECTS`] hops).
fn get_following(
    agent: &ureq::Agent,
    initial: &str,
    allow_loopback_http: bool,
) -> Result<ureq::Response, String> {
    let mut current = initial.to_string();
    for hop in 0..=MAX_REDIRECTS {
        validate_request_url(&current, allow_loopback_http)?;
        let response = match agent.get(&current).set("User-Agent", UA).call() {
            Ok(response) => response,
            Err(err) => return Err(http_error(err)),
        };
        let status = response.status();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                return Err(format!("too many redirects (max {MAX_REDIRECTS})"));
            }
            let location = response
                .header("location")
                .ok_or_else(|| "重定向缺少 Location".to_string())?
                .to_string();
            current = redirect_target(&current, &location, allow_loopback_http)?;
            continue;
        }
        if (200..300).contains(&status) {
            return Ok(response);
        }
        return Err(format!("HTTP {status}"));
    }
    Err(format!("too many redirects (max {MAX_REDIRECTS})"))
}

fn read_limited_body(response: ureq::Response, limit: usize) -> Result<String, String> {
    if let Some(length) = response
        .header("content-length")
        .and_then(|value| value.trim().parse::<u64>().ok())
    {
        if length > limit as u64 {
            return Err(format!("更新清单过大（{length} 字节）"));
        }
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err(format!("更新清单过大（超过 {limit} 字节）"));
    }
    String::from_utf8(bytes).map_err(|e| format!("更新清单不是有效 UTF-8: {e}"))
}

/// Parse the static manifest. Returns `Some` only when the manifest version is
/// newer than `current_version`, and rejects malformed or unsafe metadata
/// even when no update would be offered. The current release manifest has a
/// single `asset` object (not a platform list), so the only structurally
/// valid object is unambiguous; arrays/other shapes are rejected.
fn parse_manifest(text: &str, current_version: &str) -> Result<Option<FoundUpdate>, String> {
    let manifest: Value =
        serde_json::from_str(text).map_err(|e| format!("更新清单不是有效 JSON: {e}"))?;
    let object = manifest
        .as_object()
        .ok_or_else(|| "更新清单必须是 JSON 对象".to_string())?;
    let version = object
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| "更新清单缺少 version".to_string())?;
    if !is_strict_version(version) {
        return Err(format!("更新清单的 version 不是严格的数字点分格式：{version}"));
    }
    let notes = match object.get("notes") {
        None => "",
        Some(Value::String(text)) if text.len() <= MAX_NOTES_BYTES => text.as_str(),
        Some(Value::String(_)) => return Err("更新说明过长".to_string()),
        Some(_) => return Err("更新清单的 notes 不是字符串".to_string()),
    };
    let asset = object
        .get("asset")
        .and_then(Value::as_object)
        .ok_or_else(|| "更新清单缺少 asset 对象".to_string())?;
    let name = asset
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "更新清单缺少资产名称".to_string())?
        .to_string();
    if !is_installer_asset(&name) {
        return Err(format!("更新清单里的安装包名称不合法：{name}"));
    }
    let expected_name = installer_asset_name(version);
    if name != expected_name {
        return Err(format!(
            "更新清单里的安装包名称与版本不一致：期望 {expected_name}，实际 {name}"
        ));
    }
    let size = asset
        .get("size")
        .and_then(Value::as_u64)
        .ok_or_else(|| "更新清单缺少有效的安装包大小".to_string())?;
    if size == 0 || size > MAX_ASSET_BYTES {
        return Err(format!("更新清单里的安装包大小超出范围：{size}"));
    }
    let sha256 = asset
        .get("sha256")
        .and_then(Value::as_str)
        .ok_or_else(|| "更新清单缺少 SHA-256 摘要".to_string())?
        .to_string();
    if !asset_is_verifiable(&UpdateAsset {
        name: name.clone(),
        size,
        sha256: sha256.clone(),
        url: String::new(),
    }) {
        return Err("更新清单里的 SHA-256 摘要格式不合法（必须是 64 位十六进制）".to_string());
    }
    let raw_url = asset
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "更新清单缺少 asset.url".to_string())?;
    let url = validate_https_url(raw_url)?;

    if compare_versions(version, current_version) <= 0 {
        return Ok(None);
    }
    Ok(Some(FoundUpdate {
        version: version.to_string(),
        notes: notes.to_string(),
        asset: UpdateAsset {
            name,
            size,
            sha256,
            url,
        },
    }))
}

fn check_with_agent(
    agent: &ureq::Agent,
    url: &str,
    current_version: &str,
) -> Result<Option<FoundUpdate>, String> {
    let response = get_following(agent, url, is_loopback_http_url(url))?;
    let body = read_limited_body(response, MAX_MANIFEST_BYTES)?;
    parse_manifest(&body, current_version)
}

/// Query the static manifest and return `Some` only when it is newer than
/// `current_version`.
pub fn check(current_version: &str) -> Result<Option<FoundUpdate>, String> {
    let agent = check_agent();
    check_with_agent(&agent, MANIFEST_URL, current_version)
}

/// True only for a 64-character ASCII hexadecimal SHA-256 digest.
///
/// Everything downloaded here can come from one of the public mirrors, so the
/// manifest digest is the only value that authenticates those bytes. Without it
/// there is nothing to compare against and the download must not happen.
pub fn asset_is_verifiable(asset: &UpdateAsset) -> bool {
    asset.sha256.len() == 64 && asset.sha256.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The message shown when a release has an installer but no usable digest.
pub fn missing_digest_message(version: &str) -> String {
    format!(
        "更新到 {version} 已暂缓：该版本的安装包没有发布有效的 SHA-256 摘要，无法确认下载内容是否被替换。\
请到 {RELEASES_PAGE} 手动下载。"
    )
}

/// Defense-in-depth for callers that construct an [`UpdateAsset`] directly.
fn validate_download_asset(asset: &UpdateAsset) -> Result<(), String> {
    if !is_installer_asset(&asset.name) {
        return Err(format!("更新清单里的安装包名称不合法：{}", asset.name));
    }
    if asset.size == 0 || asset.size > MAX_ASSET_BYTES {
        return Err(format!("更新清单里的安装包大小超出范围：{}", asset.size));
    }
    validate_https_url(&asset.url).map(|_| ())
}

/// Remove leftovers from earlier updates (old installers and `.part` files).
/// Called on normal startup; a mapped installer still held by a just-finished
/// setup may not be removable yet, so failures are logged and ignored.
pub fn cleanup_stale_updates(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let result = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        if let Err(err) = result {
            eprintln!("[updater] could not clean stale {}: {err}", path.display());
        }
    }
}

/// Download the installer into `dir`, falling through the mirror list on any
/// failure. Returns the path of the verified final file only after the bytes
/// matched the manifest size and SHA-256. Any failure removes `<name>.part`;
/// unverified bytes are never exposed under the final `.exe` name.
pub fn download(
    asset: &UpdateAsset,
    dir: &Path,
    on_progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let mut on_progress = on_progress;
    download_impl(asset, dir, &SOURCES, &mut on_progress, &|| false, false)
}

/// Same as [`download`], but polls `should_cancel` between chunks. Used by the
/// controller so an installer-requested graceful exit cancels an in-flight
/// download and removes its temporary bytes instead of leaving the app alive.
pub fn download_with_cancel(
    asset: &UpdateAsset,
    dir: &Path,
    on_progress: impl FnMut(u64, u64),
    should_cancel: impl Fn() -> bool,
) -> Result<PathBuf, String> {
    let mut on_progress = on_progress;
    download_impl(
        asset,
        dir,
        &SOURCES,
        &mut on_progress,
        &should_cancel,
        false,
    )
}

fn download_impl<S: AsRef<str>>(
    asset: &UpdateAsset,
    dir: &Path,
    sources: &[S],
    on_progress: &mut dyn FnMut(u64, u64),
    should_cancel: &dyn Fn() -> bool,
    allow_loopback_http: bool,
) -> Result<PathBuf, String> {
    // Fail closed before touching the network: an installer that cannot be
    // checked against a published digest is never written to disk.
    if !asset_is_verifiable(asset) {
        return Err(missing_digest_message(&asset.name));
    }
    validate_download_asset(asset)?;
    if should_cancel() {
        return Err(CANCELLED.to_string());
    }
    fs::create_dir_all(dir).map_err(|e| format!("create_dir_all {}: {e}", dir.display()))?;
    let target = dir.join(&asset.name);
    let part = dir.join(format!("{}.part", asset.name));
    // Stale final files are not trusted either. A failed attempt below must
    // leave neither a final executable nor a partial file behind.
    if target.exists() {
        fs::remove_file(&target).map_err(|e| format!("remove {}: {e}", target.display()))?;
    }
    let agent = download_agent(!allow_loopback_http);
    let mut last_error: Option<String> = None;

    for prefix in sources {
        let prefix = prefix.as_ref();
        if should_cancel() {
            last_error = Some(CANCELLED.to_string());
            break;
        }
        match attempt_download(
            &agent,
            prefix,
            asset,
            &part,
            &target,
            on_progress,
            should_cancel,
            allow_loopback_http,
        ) {
            Ok(()) => return Ok(target),
            Err(err) => {
                eprintln!("[updater] {} failed: {err}", source_label(prefix));
                if err == CANCELLED {
                    last_error = Some(err);
                    break;
                }
                last_error = Some(err);
            }
        }
    }
    let _ = fs::remove_file(&part);
    let _ = fs::remove_file(&target);
    Err(last_error.unwrap_or_else(|| "download failed".to_string()))
}

#[allow(clippy::too_many_arguments)]
fn attempt_download(
    agent: &ureq::Agent,
    prefix: &str,
    asset: &UpdateAsset,
    part: &Path,
    target: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
    should_cancel: &dyn Fn() -> bool,
    allow_loopback_http: bool,
) -> Result<(), String> {
    if part.exists() {
        fs::remove_file(part).map_err(|e| format!("remove {}: {e}", part.display()))?;
    }
    let url = format!("{prefix}{}", asset.url);
    let result = (|| -> Result<(), String> {
        if should_cancel() {
            return Err(CANCELLED.to_string());
        }
        let response = get_following(agent, &url, allow_loopback_http)?;
        // Header is only a progress hint; the manifest size is enforced below.
        let total = progress_total(response.header("content-length"), asset.size);
        let mut reader = response.into_reader();
        let mut file =
            File::create(part).map_err(|e| format!("create {}: {e}", part.display()))?;
        let mut buf = vec![0u8; READ_BUF];
        let mut done: u64 = 0;
        loop {
            if should_cancel() {
                return Err(CANCELLED.to_string());
            }
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) => return Err(format!("read {url}: {e}")),
            };
            let next = done
                .checked_add(n as u64)
                .ok_or_else(|| "download size overflow".to_string())?;
            if next > asset.size {
                return Err(format!(
                    "download exceeds declared size {} (got at least {next})",
                    asset.size
                ));
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("write {}: {e}", part.display()))?;
            done = next;
            on_progress(done, total);
        }
        file.flush()
            .map_err(|e| format!("flush {}: {e}", part.display()))?;
        file.sync_all()
            .map_err(|e| format!("sync {}: {e}", part.display()))?;
        drop(file);
        if should_cancel() {
            return Err(CANCELLED.to_string());
        }
        let meta = fs::metadata(part).map_err(|e| format!("stat {}: {e}", part.display()))?;
        if !meta.is_file() || meta.len() != asset.size {
            return Err(format!(
                "size {}/{}",
                if meta.is_file() { meta.len() } else { 0 },
                asset.size
            ));
        }
        let got = sha256_file(part)?;
        if !got.eq_ignore_ascii_case(&asset.sha256) {
            return Err("sha256 mismatch".to_string());
        }
        if should_cancel() {
            return Err(CANCELLED.to_string());
        }
        Ok(())
    })();

    if let Err(err) = result {
        let _ = fs::remove_file(part);
        return Err(err);
    }
    // The bytes already matched the manifest digest. Publish atomically from
    // the app's own staging name; never rename an unverified file.
    if target.exists() {
        if let Err(err) = fs::remove_file(target) {
            let _ = fs::remove_file(part);
            return Err(format!("remove {}: {err}", target.display()));
        }
    }
    if let Err(err) = fs::rename(part, target) {
        let _ = fs::remove_file(part);
        return Err(format!(
            "publish {} -> {}: {err}",
            part.display(),
            target.display()
        ));
    }
    Ok(())
}

fn progress_total(header: Option<&str>, asset_size: u64) -> u64 {
    header
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(asset_size)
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

/// Exact command-line contract understood by the Inno Setup installer:
/// `/WAITPID` waits for this app's process object to be signaled before it
/// touches any file, and `/RELAUNCH=1` restarts the new version after a silent
/// install. The old cmd.exe/timer dance is intentionally gone.
pub fn installer_args(app_pid: u32) -> Vec<String> {
    vec![
        "/SILENT".to_string(),
        "/NORESTART".to_string(),
        format!("/WAITPID={app_pid}"),
        "/RELAUNCH=1".to_string(),
    ]
}

/// Start the staged Inno installer directly, but only after re-checking the
/// exact size and SHA-256 published in the manifest. The download already
/// verified the bytes before publishing `.part`; repeating the check here
/// closes the gap between that check and process creation, so a file swapped
/// or modified in `updates\` while the UI was waiting is never executed.
/// Success means the installer process was actually created; the caller may
/// then run the normal graceful quit. Any failure returns a readable error,
/// spawns nothing, and leaves the caller running.
pub fn install_and_restart(installer: &Path, asset: &UpdateAsset) -> Result<(), String> {
    let launch_error = |msg: String| {
        eprintln!("[updater] failed to start installer: {msg}");
        t("无法启动安装程序：{msg}", &[("msg", &msg)])
    };
    validate_download_asset(asset).map_err(&launch_error)?;
    let meta = fs::metadata(installer)
        .map_err(|err| launch_error(format!("{}: {err}", installer.display())))?;
    if !meta.is_file() {
        return Err(launch_error(format!(
            "not a regular file: {}",
            installer.display()
        )));
    }
    if meta.len() != asset.size {
        return Err(launch_error(format!(
            "installer size changed after verification ({} bytes, expected {})",
            meta.len(),
            asset.size
        )));
    }
    let digest = sha256_file(installer).map_err(&launch_error)?;
    if !digest.eq_ignore_ascii_case(&asset.sha256) {
        return Err(launch_error(
            "installer digest changed after verification".to_string(),
        ));
    }
    let app_pid = std::process::id();
    let mut command = Command::new(installer);
    command.args(installer_args(app_pid));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Keep a console window from flashing; the GUI installer still shows
        // its normal /SILENT progress UI.
        command.creation_flags(0x0800_0000);
    }
    let child = command
        .spawn()
        .map_err(|err| launch_error(err.to_string()))?;
    eprintln!(
        "[updater] started installer {} (pid {}) for app pid {app_pid}",
        installer.display(),
        child.id()
    );
    // Dropping Child closes our handle; it never terminates or waits for the
    // detached installer. The installer owns its progress and relaunch.
    drop(child);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::thread;

    fn sample_manifest(version: &str) -> String {
        serde_json::json!({
            "version": version,
            "notes": "fixes",
            "asset": {
                "name": installer_asset_name(version),
                "size": 123u64,
                "sha256": "a".repeat(64),
                "url": format!("https://example.invalid/v{version}/installer.exe")
            }
        })
        .to_string()
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "smsbridge-updater-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn asset_for(bytes: &[u8]) -> UpdateAsset {
        UpdateAsset {
            name: "Windows-SMSBridge-Client-Setup-v2.2.7-win-x64.exe".to_string(),
            size: bytes.len() as u64,
            sha256: hex::encode(Sha256::digest(bytes)),
            url: "https://example.invalid/releases/installer.exe".to_string(),
        }
    }

    /// One-shot HTTP server on loopback. Returns its URL prefix and a join
    /// handle. Handler decides the response bytes (including redirects).
    fn serve(
        handler: impl Fn(&str, &mut std::net::TcpStream) + Send + 'static,
        connections: usize,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for _ in 0..connections {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                let first = String::from_utf8_lossy(&request);
                let path = first
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .to_string();
                handler(&path, &mut stream);
            }
        });
        (format!("http://{addr}/"), handle)
    }

    fn respond(stream: &mut std::net::TcpStream, status: &str, headers: &str, body: &[u8]) {
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body);
        let _ = stream.flush();
    }

    #[test]
    fn compare_versions_dotted_numeric() {
        assert_eq!(compare_versions("2.1.0", "2.1"), 0);
        assert_eq!(compare_versions("2.1", "2.1.0"), 0);
        assert_eq!(compare_versions("2.0.0", "2"), 0);
        assert_eq!(compare_versions("2", "2.0.0.0"), 0);
        assert_eq!(compare_versions("2.10.0", "2.9.9"), 1);
        assert_eq!(compare_versions("2.9.9", "2.10.0"), -1);
        assert_eq!(compare_versions("2.1.0.1", "2.1.0"), 1);
        assert_eq!(compare_versions("3", "2.99.99"), 1);
        assert_eq!(compare_versions("2.1.0", "2.1.1"), -1);
        assert_eq!(compare_versions("2.1.0", "2.1.0"), 0);
    }

    #[test]
    fn strict_versions_are_dotted_digits_only() {
        for good in ["2.2.6", "2.2.7", "2.10.0", "10.0.0.1", "2.2"] {
            assert!(is_strict_version(good), "{good}");
        }
        for bad in [
            "", "v2.2.6", "2", "2.x.0", "2.2.6-beta", "2.2.6+build", "2..6", ".2.6",
            "2.2.6.", " 2.2.6", "2.2.6 ", "+2.2.6", "-2.2.6", "2.2.6\n",
            "999999999999999999999999999.1",
        ] {
            assert!(!is_strict_version(bad), "{bad:?}");
        }
    }

    #[test]
    fn manifest_offers_only_newer_versions() {
        let text = sample_manifest("2.2.7");
        let found = parse_manifest(&text, "2.2.6").unwrap().unwrap();
        assert_eq!(found.version, "2.2.7");
        assert_eq!(found.notes, "fixes");
        assert_eq!(
            found.asset.name,
            "Windows-SMSBridge-Client-Setup-v2.2.7-win-x64.exe"
        );
        assert_eq!(found.asset.size, 123);
        assert_eq!(found.asset.sha256, "a".repeat(64));
        assert_eq!(found.asset.url, "https://example.invalid/v2.2.7/installer.exe");
        assert!(asset_is_verifiable(&found.asset));
        assert_eq!(parse_manifest(&text, "2.2.7").unwrap(), None);
        assert_eq!(parse_manifest(&text, "2.2.8").unwrap(), None);
    }

    #[test]
    fn shared_manifest_android_entries_do_not_affect_windows_updater() {
        // The real latest.json is shared with both Android updaters and may
        // carry Android entries whose version lags the Windows top-level
        // version. Windows reads only top-level version/notes/asset; stricter
        // Windows name validation stays limited to its own canonical .exe.
        let mut value: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
        value["android"] = serde_json::json!({
            "version": "2.2.6",
            "notes": "android notes that must not leak into the Windows update",
            "name": "SMSBridge-Server-v2.2.6-android-universal.apk",
            "size": 12_000_001u64,
            "sha256": "b".repeat(64),
            "url": "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v2.2.7/SMSBridge-Server-v2.2.6-android-universal.apk"
        });
        value["androidClient"] = serde_json::json!({
            "version": "2.2.6",
            "notes": "reader notes",
            "name": "SMSBridge-Client-v2.2.6-android-universal.apk",
            "size": 6_000_002u64,
            "sha256": "c".repeat(64),
            "url": "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v2.2.7/SMSBridge-Client-v2.2.6-android-universal.apk"
        });
        let text = value.to_string();
        let found = parse_manifest(&text, "2.2.6").unwrap().unwrap();
        assert_eq!(found.version, "2.2.7");
        assert_eq!(found.notes, "fixes");
        assert_eq!(
            found.asset.name,
            "Windows-SMSBridge-Client-Setup-v2.2.7-win-x64.exe"
        );
        assert_eq!(found.asset.size, 123);
        assert_eq!(found.asset.sha256, "a".repeat(64));
        assert_eq!(parse_manifest(&text, "2.2.7").unwrap(), None);

        // An Android artifact in the Windows asset slot is still refused.
        let mut cross_wired: Value = serde_json::from_str(&text).unwrap();
        cross_wired["asset"]["name"] = value["android"]["name"].clone();
        assert!(parse_manifest(&cross_wired.to_string(), "2.2.6").is_err());
        let mut android_only: Value = serde_json::from_str(&text).unwrap();
        android_only.as_object_mut().unwrap().remove("asset");
        assert!(parse_manifest(&android_only.to_string(), "2.2.6").is_err());
    }

    #[test]
    fn manifest_rejects_bad_versions_and_non_numeric_or_prerelease_tags() {
        for bad in ["v2.2.7", "2.x.0", "2.2.7-beta", "2..7"] {
            let mut value: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
            value["version"] = bad.into();
            assert!(
                parse_manifest(&value.to_string(), "2.2.6").is_err(),
                "{bad} must be rejected"
            );
        }
        assert!(parse_manifest("not json", "2.2.6").is_err());
        assert!(parse_manifest("{}", "2.2.6").is_err());
        assert!(parse_manifest("[]", "2.2.6").is_err());
        assert!(parse_manifest(r#"{"version":"2.2.7"}"#, "2.2.6").is_err());
        let mut bad_notes: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
        bad_notes["notes"] = 42.into();
        assert!(parse_manifest(&bad_notes.to_string(), "2.2.6").is_err());
        bad_notes["notes"] = "x".repeat(MAX_NOTES_BYTES + 1).into();
        assert!(parse_manifest(&bad_notes.to_string(), "2.2.6").is_err());
    }

    #[test]
    fn manifest_rejects_unsafe_or_malformed_assets() {
        for bad_name in [
            "evil.exe",
            "",
            // Legacy names (including the previous Inno output) omit `v`:
            // new clients accept only the canonical schema for new releases.
            "Windows-SMSBridge-Client-Setup-.exe",
            "Windows-SMSBridge-Client-Setup-2.2.7.exe",
            "Windows-SMSBridge-Client-Setup-2.2.7.exe.blockmap",
            "Windows-SMSBridge-Client-Setup-2.2.7.zip",
            "Windows-SMSBridge-Client-Setup-2.2.7-x64.msi",
            "Windows-SMSBridge-Client-Setup-2.2.7-x64.exe",
            "Windows-SMSBridge-Client-Setup-2.2.7-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-2.1.0.exe",
            "Windows-SMSBridge-Client-Setup-2.1.0-x64.exe",
            "windows-smsbridge-client-setup-2.2.7.exe",
            "windows-smsbridge-client-setup-v2.2.7-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-V2.2.7-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7-win-x64.EXE",
            "Windows-SMSBridge-Client-Setup-v2.2.7-win-x64.exe.part",
            "Windows-SMSBridge-Client-Setup-v2.2.7-win-arm64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7-win-x86.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7-win32-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7-win64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7-linux-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7-win-x64-Setup.exe",
            "Windows-SMSBridge-Client-Setup-v2.2-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7.0-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7-beta-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7_win-x64.exe",
            "Windows-SMSBridge-Client-Setup-vv2.2.7-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-..\\evil.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7-win-x64.exe\\..\\evil.exe",
            "Windows-SMSBridge-Client-Setup-..-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7/x.exe",
            "Windows-SMSBridge-Client-Setup-2.2.7 x64.exe",
            "Windows-SMSBridge-Client-Setup-2.2.7\tx64.exe",
            "Windows-SMSBridge-Client-Setup-C:\\evil.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.7-win-x64.exe:ads",
        ] {
            let mut value: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
            value["asset"]["name"] = bad_name.into();
            assert!(
                parse_manifest(&value.to_string(), "2.2.6").is_err(),
                "name {bad_name:?} must be rejected"
            );
        }
        for bad_url in [
            "",
            "http://example.invalid/setup.exe",
            "https://user:pass@example.invalid/setup.exe",
            "https://user@example.invalid/setup.exe",
            "https://example.invalid/setup.exe\r\nX: y",
            "https://example.invalid/setup exe",
            "file:///C:/setup.exe",
            "https:///nohost",
        ] {
            let mut value: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
            value["asset"]["url"] = bad_url.into();
            assert!(
                parse_manifest(&value.to_string(), "2.2.6").is_err(),
                "url {bad_url:?} must be rejected"
            );
        }
        for bad_size in [0u64, MAX_ASSET_BYTES + 1] {
            let mut value: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
            value["asset"]["size"] = bad_size.into();
            assert!(parse_manifest(&value.to_string(), "2.2.6").is_err());
        }
        for bad_size in [serde_json::json!(-1), serde_json::json!(1.5), serde_json::json!("123")] {
            let mut value: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
            value["asset"]["size"] = bad_size;
            assert!(parse_manifest(&value.to_string(), "2.2.6").is_err());
        }
        let mut missing_size: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
        missing_size["asset"].as_object_mut().unwrap().remove("size");
        assert!(parse_manifest(&missing_size.to_string(), "2.2.6").is_err());

        for bad_digest in ["", &"a".repeat(63), &"a".repeat(65), &"z".repeat(64)] {
            let mut value: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
            value["asset"]["sha256"] = bad_digest.into();
            let err = parse_manifest(&value.to_string(), "2.2.6").unwrap_err();
            assert!(err.contains("SHA-256"), "{err}");
        }
        let mut list_asset: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
        list_asset["asset"] = serde_json::json!([list_asset["asset"].clone()]);
        assert!(parse_manifest(&list_asset.to_string(), "2.2.6").is_err());

        // A canonical name for the wrong release is still not this release.
        for wrong_version in ["2.2.8", "2.2.6", "2.2.7.0"] {
            let mut mismatched: Value = serde_json::from_str(&sample_manifest("2.2.7")).unwrap();
            mismatched["asset"]["name"] = installer_asset_name(wrong_version).into();
            let err = parse_manifest(&mismatched.to_string(), "2.2.6").unwrap_err();
            assert!(err.contains("不一致") || err.contains("不合法"), "{err}");
        }
    }

    #[test]
    fn only_the_canonical_installer_name_is_accepted_for_new_releases() {
        for version in ["2.1.0", "2.2.6", "2.2.7", "10.0.1"] {
            let canonical = installer_asset_name(version);
            assert!(is_installer_asset(&canonical), "{canonical}");
        }
        for legacy in [
            "Windows-SMSBridge-Client-Setup-2.1.0.exe",
            "Windows-SMSBridge-Client-Setup-2.1.0-x64.exe",
            "Windows-SMSBridge-Client-Setup-2.2.6-win-x64.exe",
        ] {
            assert!(!is_installer_asset(legacy), "legacy name must be rejected: {legacy}");
        }
        assert!(!is_installer_asset("Windows-SMSBridge-Client-Setup-.exe"));
        assert!(!is_installer_asset("Windows-SMSBridge-Client-Setup-2.1.0.EXE"));
        assert!(!is_installer_asset("Windows SMS Bridge_2.1.0_x64-setup.exe"));
        // Android release names changed, but they are still never Windows installers.
        for android in [
            "SMSBridge-Server-Android-2.1.0.apk",
            "SMSBridge-Server-v2.2.6-android-universal.apk",
            "SMSBridge-Client-v2.2.6-android-universal.apk",
            "SMSBridge-Server-v2.2.7-android-universal.apk",
        ] {
            assert!(
                !is_installer_asset(android),
                "Android artifact accepted as Windows installer: {android}"
            );
        }
    }

    #[test]
    fn an_asset_without_a_valid_digest_is_not_verifiable() {
        let with_digest = |sha256: &str| UpdateAsset {
            name: installer_asset_name("2.1.0"),
            size: 1_234,
            sha256: sha256.to_string(),
            url: "https://example.invalid/x.exe".to_string(),
        };
        assert!(asset_is_verifiable(&with_digest(&"a".repeat(64))));
        assert!(asset_is_verifiable(&with_digest(&"0123456789abcdef".repeat(4))));
        assert!(!asset_is_verifiable(&with_digest("")));
        assert!(!asset_is_verifiable(&with_digest(&"a".repeat(63))));
        assert!(!asset_is_verifiable(&with_digest(&"a".repeat(65))));
        assert!(!asset_is_verifiable(&with_digest(&"z".repeat(64))));
    }

    #[test]
    fn check_reads_static_manifest_over_loopback_http() {
        let body = sample_manifest("2.2.7");
        let (prefix, server) = serve(
            move |_path, stream| {
                respond(stream, "200 OK", "Content-Type: application/json\r\n", body.as_bytes());
            },
            2,
        );
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(5))
            .build();
        let url = format!("{prefix}latest.json");
        let found = check_with_agent(&agent, &url, "2.2.6").unwrap().unwrap();
        assert_eq!(found.version, "2.2.7");
        assert_eq!(check_with_agent(&agent, &url, "2.2.7").unwrap(), None);
        server.join().unwrap();
    }

    #[test]
    fn manifest_body_and_redirects_are_bounded() {
        let huge = vec![b' '; MAX_MANIFEST_BYTES + 1];
        let (prefix, server) = serve(
            move |_path, stream| respond(stream, "200 OK", "", &huge),
            1,
        );
        let agent = ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(5)).build();
        let err = check_with_agent(&agent, &format!("{prefix}latest.json"), "2.2.6").unwrap_err();
        assert!(err.contains("过大"), "{err}");
        server.join().unwrap();

        // A redirect loop must stop after MAX_REDIRECTS hops.
        let hits = Arc::new(AtomicUsize::new(0));
        let seen = hits.clone();
        let (prefix, server) = serve(
            move |_path, stream| {
                seen.fetch_add(1, Ordering::SeqCst);
                respond(stream, "302 Found", "Location: /again\r\n", b"");
            },
            MAX_REDIRECTS + 1,
        );
        let agent = ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(5)).build();
        let err = get_following(&agent, &format!("{prefix}again"), true).unwrap_err();
        assert!(err.contains("too many redirects"), "{err}");
        assert_eq!(hits.load(Ordering::SeqCst), MAX_REDIRECTS + 1);
        server.join().unwrap();
    }

    #[test]
    fn redirects_may_not_downgrade_https_or_embed_credentials() {
        assert_eq!(
            redirect_target("https://a.invalid/x", "https://b.invalid/y", false).unwrap(),
            "https://b.invalid/y"
        );
        assert!(redirect_target("https://a.invalid/x", "http://b.invalid/y", false).is_err());
        assert!(redirect_target("https://a.invalid/x", "http://127.0.0.1/y", true).is_err());
        assert_eq!(
            redirect_target("https://a.invalid/x", "//b.invalid/y", false).unwrap(),
            "https://b.invalid/y"
        );
        assert!(redirect_target("https://a.invalid/x", "https://u:p@b.invalid/y", false).is_err());
        assert!(redirect_target("http://127.0.0.1:1/x", "http://127.0.0.1:1/y", true).is_ok());
        assert!(redirect_target("http://example.invalid/x", "http://example.invalid/y", true).is_err());
    }

    #[test]
    fn download_refuses_an_asset_without_a_digest_before_any_request() {
        let asset = UpdateAsset {
            name: installer_asset_name("2.1.0"),
            size: 0,
            sha256: String::new(),
            url: "http://127.0.0.1:9/never-requested.exe".to_string(),
        };
        let dir = temp_dir("nodigest");
        let err = download(&asset, &dir, |_, _| {}).expect_err("must refuse");
        assert!(err.contains("SHA-256"), "message should name the missing digest: {err}");
        assert!(err.contains("2.1.0"), "message should name the version: {err}");
        assert!(!dir.join(&asset.name).exists(), "nothing may be written to disk");
        assert!(!dir.exists(), "the download directory must not even be created");
    }

    #[test]
    fn download_rejects_invalid_asset_shape_before_network() {
        let bytes = b"installer";
        let dir = temp_dir("badshape");
        for mutate in [
            |a: &mut UpdateAsset| a.url = "http://example.invalid/x.exe".into(),
            |a: &mut UpdateAsset| a.url = "https://user:pw@example.invalid/x.exe".into(),
            |a: &mut UpdateAsset| a.name = "..\\evil.exe".into(),
            |a: &mut UpdateAsset| a.size = 0,
            |a: &mut UpdateAsset| a.size = MAX_ASSET_BYTES + 1,
        ] {
            let mut asset = asset_for(bytes);
            mutate(&mut asset);
            let err = download(&asset, &dir, |_, _| {}).unwrap_err();
            assert!(!err.is_empty());
            assert!(!dir.exists(), "invalid asset must not create the staging directory");
        }
    }

    #[test]
    fn download_streams_to_part_then_publishes_verified_bytes() {
        let bytes: Vec<u8> = (0..(READ_BUF * 2 + 37)).map(|i| (i % 251) as u8).collect();
        let asset = asset_for(&bytes);
        let served = bytes.clone();
        let (prefix, server) = serve(
            move |_path, stream| respond(stream, "200 OK", "", &served),
            1,
        );
        let dir = temp_dir("success");
        let mut progress = Vec::new();
        let target = download_impl(
            &asset,
            &dir,
            &[prefix],
            &mut |done, total| progress.push((done, total)),
            &|| false,
            true,
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(target, dir.join(&asset.name));
        assert_eq!(fs::read(&target).unwrap(), bytes);
        assert!(!dir.join(format!("{}.part", asset.name)).exists());
        assert!(progress.len() >= 2);
        assert_eq!(progress.last().unwrap().0, asset.size);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_follows_redirects_within_limit() {
        let bytes = b"redirected installer payload";
        let asset = asset_for(bytes);
        let body = bytes.to_vec();
        let (prefix, server) = serve(
            move |path, stream| {
                if path.starts_with("/first") {
                    respond(stream, "302 Found", "Location: /second\r\n", b"");
                } else {
                    respond(stream, "200 OK", "", &body);
                }
            },
            2,
        );
        let dir = temp_dir("redirect");
        let target = download_impl(
            &asset,
            &dir,
            &[format!("{prefix}first?u=")],
            &mut |_, _| {},
            &|| false,
            true,
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(fs::read(target).unwrap(), bytes);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tampered_wrong_size_oversized_and_interrupted_downloads_leave_nothing() {
        let good = b"the authentic installer bytes".to_vec();
        let asset = asset_for(&good);

        // Same length, wrong content (digest mismatch).
        let mut tampered = good.clone();
        tampered[0] ^= 0xff;
        let served = tampered.clone();
        let (prefix, server) = serve(move |_, s| respond(s, "200 OK", "", &served), 1);
        let dir = temp_dir("tampered");
        let err = download_impl(&asset, &dir, &[prefix], &mut |_, _| {}, &|| false, true)
            .unwrap_err();
        server.join().unwrap();
        assert!(err.contains("sha256"), "{err}");
        assert!(!dir.join(&asset.name).exists());
        assert!(!dir.join(format!("{}.part", asset.name)).exists());
        let _ = fs::remove_dir_all(&dir);

        // Truncated: fewer bytes than the manifest says.
        let short = good[..good.len() - 3].to_vec();
        let (prefix, server) = serve(move |_, s| respond(s, "200 OK", "", &short), 1);
        let dir = temp_dir("short");
        let err = download_impl(&asset, &dir, &[prefix], &mut |_, _| {}, &|| false, true)
            .unwrap_err();
        server.join().unwrap();
        assert!(err.contains("size") || err.contains("read"), "{err}");
        assert!(!dir.join(&asset.name).exists());
        assert!(!dir.join(format!("{}.part", asset.name)).exists());
        let _ = fs::remove_dir_all(&dir);

        // Oversized: more bytes than the manifest allows; abort before writing all.
        let huge = vec![b'X'; good.len() + 1];
        let (prefix, server) = serve(move |_, s| respond(s, "200 OK", "", &huge), 1);
        let dir = temp_dir("oversized");
        let err = download_impl(&asset, &dir, &[prefix], &mut |_, _| {}, &|| false, true)
            .unwrap_err();
        server.join().unwrap();
        assert!(err.contains("exceeds"), "{err}");
        assert!(!dir.join(&asset.name).exists());
        assert!(!dir.join(format!("{}.part", asset.name)).exists());
        let _ = fs::remove_dir_all(&dir);

        // Connection drops mid-body: read error, and still nothing left behind.
        let expected = vec![b'A'; 256 * 1024];
        let big_asset = asset_for(&expected);
        let (prefix, server) = serve(
            move |_, s| {
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", expected.len());
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&expected[..4096]);
                let _ = s.flush();
            },
            1,
        );
        let dir = temp_dir("interrupted");
        let _err = download_impl(&big_asset, &dir, &[prefix], &mut |_, _| {}, &|| false, true)
            .unwrap_err();
        server.join().unwrap();
        assert!(!dir.join(&big_asset.name).exists());
        assert!(!dir.join(format!("{}.part", big_asset.name)).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_cancellation_removes_partial_and_never_publishes() {
        let bytes = vec![b'Z'; READ_BUF * 4];
        let asset = asset_for(&bytes);
        let served = bytes.clone();
        let (prefix, server) = serve(move |_, s| respond(s, "200 OK", "", &served), 1);
        let dir = temp_dir("cancel");
        let cancelled = Cell::new(false);
        let err = download_impl(
            &asset,
            &dir,
            &[prefix],
            &mut |done, _| {
                if done > 0 {
                    cancelled.set(true);
                }
            },
            &|| cancelled.get(),
            true,
        )
        .unwrap_err();
        server.join().unwrap();
        assert_eq!(err, CANCELLED);
        assert!(!dir.join(&asset.name).exists());
        assert!(!dir.join(format!("{}.part", asset.name)).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_staging_files_are_cleaned_on_startup() {
        let dir = temp_dir("cleanup");
        fs::create_dir_all(dir.join("updates").join("old")).unwrap();
        fs::write(dir.join("updates").join("old").join("x.exe.part"), b"partial").unwrap();
        // Cleanup is intentionally name-agnostic: stale files from old naming
        // schemes and the current canonical name must all be removed.
        fs::write(
            dir.join("updates").join("Windows-SMSBridge-Client-Setup-2.2.5.exe"),
            b"old installer",
        )
        .unwrap();
        fs::write(
            dir.join("updates").join(installer_asset_name("2.2.6")),
            b"old canonical installer",
        )
        .unwrap();
        cleanup_stale_updates(&dir.join("updates"));
        assert_eq!(fs::read_dir(dir.join("updates")).unwrap().count(), 0);
        // Missing directories are harmless.
        cleanup_stale_updates(&dir.join("does-not-exist"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn installer_uses_the_inno_wait_and_relaunch_contract() {
        let pid = 43210u32;
        assert_eq!(
            installer_args(pid),
            vec![
                "/SILENT".to_string(),
                "/NORESTART".to_string(),
                "/WAITPID=43210".to_string(),
                "/RELAUNCH=1".to_string(),
            ]
        );
        let args = installer_args(pid).join(" ");
        assert!(!args.contains("cmd"));
        assert!(!args.contains("timeout"));
        assert!(!args.contains("/S ") && !args.ends_with(" /S"));
        // A missing/renamed staged installer is a launch failure, not success.
        let asset = UpdateAsset {
            name: installer_asset_name("9.9.9"),
            size: 4,
            sha256: "0".repeat(64),
            url: format!(
                "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v9.9.9/{}",
                installer_asset_name("9.9.9")
            ),
        };
        let err = install_and_restart(Path::new("Z:\\definitely-missing\\setup.exe"), &asset)
            .expect_err("must not report a launch");
        assert!(!err.is_empty());
    }

    #[test]
    fn staged_installer_is_reverified_before_launch() {
        let dir = temp_dir("reverify-before-launch");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("staged.exe");
        fs::write(&file, b"four").unwrap();
        let actual = sha256_file(&file).unwrap();
        let mut asset = UpdateAsset {
            name: installer_asset_name("9.9.9"),
            size: 4,
            sha256: actual.clone(),
            url: format!(
                "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v9.9.9/{}",
                installer_asset_name("9.9.9")
            ),
        };
        // Same length, different bytes: must be rejected by the digest check.
        fs::write(&file, b"evil").unwrap();
        let err = install_and_restart(&file, &asset).expect_err("tampered bytes must not launch");
        assert!(err.contains("digest"), "unexpected error: {err}");
        // Correct digest but size differs from manifest: rejected before hashing/launch.
        asset.size = 5;
        asset.sha256 = sha256_file(&file).unwrap();
        let err = install_and_restart(&file, &asset).expect_err("wrong size must not launch");
        assert!(err.contains("size"), "unexpected error: {err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_total_prefers_positive_content_length() {
        let size = 1234u64;
        assert_eq!(progress_total(Some("987"), size), 987);
        assert_eq!(progress_total(Some("0"), size), size);
        assert_eq!(progress_total(Some(""), size), size);
        assert_eq!(progress_total(None, size), size);
    }
}
