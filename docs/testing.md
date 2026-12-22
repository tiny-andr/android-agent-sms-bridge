# Testing surfaces

This repository keeps every test hook **off by default**, **explicitly opt-in**
and **safe to refuse**. Nothing in this document adds a network port, exported
component or debug switch to the production Android APKs, and the default
Windows release binary contains no test-control code at all.

| Surface | Where | How it is enabled | Production impact |
|---|---|---|---|
| Windows test control | `windows-native` (`src/test_control/`, `src/ui/test_control.rs`) | Compile-time Cargo feature `test-control` **and** runtime `--test-mode` **and** three env vars | None: default features are empty, release build has no `/test/v1` strings and `--test-mode` exits 64 |
| Android server protocol tests | `android/app/src/main/java/.../http/BridgeApi.kt`, `BridgeBackend`, `RequestAuthenticator` | Plain JVM unit tests in `android/app/src/test/.../http/` | None: `BridgeApi` is the production request path; the only test-only piece is `FakeBridgeBackend` under `src/test` |
| Android reader (client) tests | existing `android/client/src/test/...` harness | `AppContainer.install`, `FakeClientStore`, `FakeBridgeServer` | None (pre-existing) |
| MCP | existing `mcp/` CLI/stdio | `SMSBRIDGE_CONFIG`, `SMSBRIDGE_URL`, `SMSBRIDGE_CERT` | None (pre-existing) |

Not part of this work: Playwright/CDP, a full UIA provider, a Windows LAN debug
service, an Android debug port / exported test component / test broadcast, or
instrumented Espresso/UIAutomator suites.

---

## 1. Windows native client (`--test-mode`)

### 1.1 Launch contract

```
windows-native.exe --test-mode
```

Only the test build (`--features test-control`) understands the flag. The test
build starts a **hidden** viewport (`ViewportBuilder::with_visible(false)`), does
not install a tray icon, does not take the single-instance lock, and skips
startup sync/health/update threads, the background scheduler, `--toast-demo`,
`recover_profile` and `resolve_data_dir`.

Required environment variables (only read when `--test-mode` is present):

| Variable | Rule |
|---|---|
| `SMSBRIDGE_TEST_TOKEN` | 64 ASCII hex characters (32 bytes). Compared case-insensitively, constant-time. Never accepted on the command line, never logged. |
| `SMSBRIDGE_TEST_PORT` | Decimal port in `1024..65535`. |
| `SMSBRIDGE_TEST_DATA_DIR` | Absolute path. Must not equal or be inside `%APPDATA%\Windows SMS Bridge`. `SMSGLASS_DATA_DIR` is ignored in test mode. |

Exit codes and fixed stderr tokens:

| Situation | stderr | Exit |
|---|---|---|
| `--test-mode` on a build **without** the feature | `smsbridge: test_control_unavailable` | `64` |
| Missing/invalid token or port, missing/relative/production data dir | `smsbridge: bad_test_config` | `2` |
| Port already in use / cannot bind `127.0.0.1` | `smsbridge: test_control_bind_failed` | `3` |
| Normal `POST /test/v1/shutdown` | — | `0` (within 10 s, port released) |

Without `--test-mode` the `SMSBRIDGE_TEST_*` variables are ignored completely and
the program behaves as before.

#### Generating a token and directory (PowerShell 7)

```powershell
$token = -join ((1..32) | ForEach-Object { '{0:x2}' -f (Get-Random -Max 256) })
$port  = 18787
$dir   = Join-Path $env:TEMP ("smsbridge-test-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $dir | Out-Null

$env:SMSBRIDGE_TEST_TOKEN    = $token
$env:SMSBRIDGE_TEST_PORT     = "$port"
$env:SMSBRIDGE_TEST_DATA_DIR = $dir
.\windows-native\target\debug\windows-native.exe --test-mode
```

Build and drive it from the same or another shell:

```powershell
$headers = @{ 'X-SMSBridge-Test-Token' = $token }
Invoke-RestMethod "http://127.0.0.1:$port/test/v1/state" -Headers $headers
Invoke-RestMethod "http://127.0.0.1:$port/test/v1/actions" -Method Post -Headers $headers `
  -ContentType 'application/json' -Body '{"action":"nav.open","args":{"page":"settings"}}'
Invoke-RestMethod "http://127.0.0.1:$port/test/v1/shutdown" -Method Post -Headers $headers `
  -ContentType 'application/json' -Body '{}'
```

### 1.2 HTTP protocol (`smsbridge-test/1`)

Base: `http://127.0.0.1:<port>/test/v1` — loopback only, plain HTTP, one
request per connection (`Connection: close`). Every request needs
`X-SMSBridge-Test-Token` (header name case-insensitive). `POST` requests also
need `Content-Type: application/json` (parameters such as `; charset=utf-8` are
allowed).

Limits: request line + headers ≤ 8 KiB, `Content-Length` ≤ 64 KiB, socket
read/write timeout 2 s, at most 4 in-flight connections (a 5th is answered
immediately with `503 busy`), control commands wait at most 5 s for the UI
thread.

Success bodies contain `"ok":true,"protocol":"smsbridge-test/1"`. Error bodies:

```json
{"ok":false,"protocol":"smsbridge-test/1","error":{"code":"unauthorized","message":"missing or invalid test token"}}
```

`message` is always a fixed short sentence; request content, tokens and
exception text are never echoed.

| Method & path | Body | Success response |
|---|---|---|
| `GET /test/v1/state` | — | `pid`, `action_seq`, `ui{page,query,theme,ui_scale}`, `settings{theme,lang,uiScale,dateRange,syncIntervalMin,pullDays,keepDays,notifyNew,syncOnStart,closeToTray}`, `phones[{id,name}]`, `stats{phones,messages}`, `sync{running}` |
| `POST /test/v1/actions` | `{"action":"<name>","args":{...}}` | `action_seq` + `result` |
| `POST /test/v1/shutdown` | `{}` | `{"shutting_down":true}`, then the process exits 0 |

`state` is a redacted whitelist: it never contains tokens, `tokenEnc`,
`tokenRaw`, webhooks, phone URLs/numbers or SMS bodies.

#### Action whitelist

| Action | Args | Effect (existing `UiAction`) | `result` |
|---|---|---|---|
| `app.ping` | `{}` | none | `{"pong":true}` |
| `nav.open` | `{"page":"main"\|"settings"\|"devices"\|"add_phone"}` | `BackToMain` / `OpenSettings` / `OpenDevices` / `OpenAddPhone` | `{"page":"<effective>"}` |
| `view.query` | `{"text":"<0..200 chars>"}` | `SetQuery(text)`; Unicode scalar count, control characters rejected | `{"query":"<effective>"}` |
| `settings.set` | `{"key":"theme","value":"dark"\|"light"\|"paper"}` or `{"key":"uiScale","value":0.85..1.5}` | `SetTheme` / `SetScale` (clamped by `clamp_ui_scale`) | `{"key":"...","value":<effective>}` |

Anything else — including `sync.*`, pairing, update, export, clear, open
directory, language, autostart and arbitrary settings — is `400 unknown_action`
or `400 bad_request`. Extra/unknown keys in `args` are rejected.

`action_seq` increments only when a `POST /actions` request parses as an allowed
action and starts executing; rejected requests leave it unchanged. Because the
UI thread serializes commands, a `state` read issued after an action returns
`200` already reflects that action. Repeating an idempotent action keeps the
state and keeps advancing the sequence. Passing this control surface never
focuses a window, moves the cursor or injects input.

| HTTP status | `error.code` |
|---|---|
| 401 | `unauthorized` (missing/wrong token, before anything else) |
| 400 | `bad_request`, `unknown_action` |
| 404 | `not_found` |
| 405 | `method_not_allowed` |
| 413 | `payload_too_large` |
| 415 | `unsupported_media_type` |
| 500 | `internal_error` |
| 503 | `busy` |
| 504 | `app_timeout` |

### 1.3 Side-effect boundaries and logging

* Test mode never uses `%APPDATA%\Windows SMS Bridge` or `SMSGLASS_DATA_DIR`.
  Everything (config, settings, clipboard bookkeeping) lives in
  `SMSBRIDGE_TEST_DATA_DIR`.
* No tray icon, no autostart registration, no startup sync/health/update, no
  scheduler, no network calls, no focus/input calls. `Navigation`, query and
  settings persist to the test directory's `config.json` when the app quits, so
  a restart against the same directory sees the same theme/scale.
* Test-control stderr output is limited to fixed lifecycle lines:
  `smsbridge: test_control_listening port=<port>` and
  `smsbridge: test_control_stopped`. Tokens, request/response JSON, queries,
  SMS bodies, OTPs and phone numbers are never logged.
* `run_test_mode` uses `NoPlatform`; it never calls `show_main_window`,
  `Focus`, `SetForegroundWindow`, `SetCursorPos` or `SendInput`. The hidden
  window also skips `sync_titlebar_theme` so it cannot touch another window's
  DWM attributes.

### 1.4 Running the Windows checks

```powershell
# Unit + integration tests (feature on; default `cargo test` has no test_control)
cargo test --manifest-path windows-native/Cargo.toml --features test-control

# Default build (feature off) still compiles and passes its own tests
cargo test --manifest-path windows-native/Cargo.toml --no-default-features

# Test binary + black-box smoke (boot/state/shutdown, navigation/query/theme,
# persistence across restart, auth/error codes, config exit-2, parallel instances)
cargo build --manifest-path windows-native/Cargo.toml --features test-control
python windows-native\scripts\test-control-smoke.py --exe windows-native\target\debug\windows-native.exe

# Gates: hidden window / foreground handle unchanged, stderr redaction,
# concurrency + repeats, cleanup, release binary string + exit-64 check
cargo build --release --manifest-path windows-native/Cargo.toml
pwsh -NoProfile -File windows-native\scripts\test-control-gates.ps1 `
  -Exe windows-native\target\debug\windows-native.exe `
  -ReleaseExe windows-native\target\release\windows-native.exe
```

The foreground-window gate prints `SKIP` with a reason (never `PASS`) when there
is no interactive desktop to host its harness window.

---

## 2. Android server protocol tests (in-process only)

**No APK test port, exported component, test Intent or broadcast exists.** The
manifest is unchanged. The server's request handling was split so the full
protocol can be tested on a plain JVM:

```
BridgeServer (NanoHTTPD + TLS, thin adapter)
  └─► BridgeApi (pure Kotlin: routing, pairing, OTP masking, JSON shape)
        ├─ RequestAuthenticator (injected lookup / clock / HMAC; per-instance nonce table)
        └─ BridgeBackend (production: AndroidBridgeBackend → SmsBridge; tests: FakeBridgeBackend)
```

* `RequestAuthenticator` (in `http/Auth.kt`) is instantiated per server with the
  production client store and clock. It keeps the old check order and boundaries:
  missing headers → unknown/revoked client → inclusive ±5 min timestamp window →
  nonce stored (upper bound 4000, per instance) → HMAC over
  `METHOD\nPATH\nRAW_QUERY\nTIMESTAMP\nNONCE` (raw, undecoded query) → success.
  A bad signature still consumes the nonce.
* `BridgeApi.handle(ApiRequest)` reproduces the external `/v1` contract:
  `GET /`, `/v1/health` and `POST /v1/pair` are public; everything else goes
  401 → 429 → `touch` → route → audit. Unexpected exceptions become a fixed
  `500 internal_error` (`message: "internal error"`) with no exception detail.
* `/v1/sms` keeps `days`/`limit` clamping, `address` splitting, `purpose=otp`
  (`otp_mode_disabled` 403 when off; when on, rows without a code are skipped
  and responses contain `otp`, `matched_by`, `masked_body` — never `body`; the
  matched code is kept and every other `[0-9]{4,}` run is masked with at most
  8 `*`).
* `/v1/events`, `/v1/stats`, `/v1/whoami`, `/v1/revoke-self` keep their fields
  and status codes. `404 not_found` uses the fixed message `not found` (the
  requested path is no longer echoed).
* `BridgeServer` only adapts `IHTTPSession` → `ApiRequest` (raw query preserved,
  header names lowered via `buildApiRequest`) → `BridgeApi.handle` → fixed-length
  JSON response. `buildApiRequest` / `lowercaseHeaderMap` are pure helpers tested
  on the JVM.

```bash
# Requires android/app/src/main/assets/server.p12 (see BUILD.md); git-ignored
python android/tools/gen_cert.py

gradle -p android :app:testDebugUnitTest
gradle -p android :app:testDebugUnitTest --tests "com.tinyandr.smsbridge.http.*"
gradle -p android :app:assembleDebug :client:assembleDebug :client:testDebugUnitTest :updater:testDebugUnitTest
```

The server suite lives in `android/app/src/test/java/com/tinyandr/smsbridge/http/`:
`RequestAuthenticatorTest`, `BridgeApiPublicTest`, `BridgeApiSmsTest` and the
in-memory `FakeBridgeBackend` (records consume/pair/touch/revoke/audit/rate
calls; serves fixed SMS/event data; runs real HMAC verification with a
controllable clock). The Android reader tests continue to use
`AppContainer.install(AppRepository)`, `FakeClientStore` and the existing strict
`FakeBridgeServer` in `android/client/src/test/.../harness/`.

---

## 3. Android semantic resource-id contract

These IDs already exist in `res/layout/*.xml` and are frozen as the semantic
locator contract; **do not rename them** for tests. Runtime prefix is
`<applicationId>:id/` (`com.tinyandr.smsbridge.debug:id/` for the debug server,
`com.tinyandr.smsbridge:id/` for release, `com.tinyandr.smsbridge.client.debug:id/`
or `com.tinyandr.smsbridge.client:id/` for the reader). Locate with
`withId` / UIAutomator `By.res` scoped to the current Activity.

### Server app (`android/app`)

| Page | Stable resource IDs |
|---|---|
| Main | `swService`, `tvStatus`, `tvEndpoint`, `tvPaired`, `btnPair`, `btnSettings`, `btnNotify`, `btnSelfCheck`, `btnAudit`, `btnLang`, `btnUpdate` |
| Pair / audit | Pair: `tvPairCode`, `btnGenerate`, `clientList`; audit: `auditList`, `btnClear` |
| Settings | `etPort`, `etMaxDays`, `etMaxLimit`, `etRateLimit`, `etBlocked`, `swOtp`, `swHeartbeat`, `swHoldLocks`, `btnSave` |
| Rows | `item_client.xml`: `tvName`, `tvMeta`, `tvStats`, `btnRevoke`, `btnRemove` (repeat per row) |

### Reader app (`android/client`)

| Page | Stable resource IDs |
|---|---|
| Main | `btnSync`, `btnMore`, `etSearch`, `btnClearSearch`, `rvConversations`, `emptyState`, `tvSyncStatus`, `tvSyncError` |
| Pair | `btnTabCode`, `btnTabImport`, `etName`, `etUrl`, `etCode`, `btnTest`, `btnSubmit`, `tvProbe`, `tvFingerprint`, `tvError` (plus `btnBack`, `etImportName`, `etImportUrl`, `etImportClient`, `etImportToken`) |
| Thread | `rvMessages`, `btnBack`, `btnMore`, `emptyState` |
| Settings | `etInterval`, `etPullDays`, `etKeepDays`, `swSyncOnOpen`, `swNotify`, `btnExport`, `btnClear`, `btnCheckUpdate`, `btnRepo` |
| Rows | `item_conversation.xml`: `tvName`, `tvTime`, `tvPreview`, `tvUnread`; `item_device_chip.xml`: `tvName`, `tvMeta` (repeat per row) |

Scoping rules: `btnMore`, `btnBack` and `emptyState` repeat across Activities,
and row IDs repeat per item. First scope to the current Activity root or the
`RecyclerView`, then match by row text/child ID — never by absolute coordinates
or screen index. Dynamic chips are created in code, so match them by scope and
text rather than a fixed global ID.

The Windows client defines no control automation IDs; its semantic names are the
action names in §1.2 (`nav.open`, `view.query`, `settings.set`, `app.ping`).

---

## 4. Rollback

* Windows: drop `--features test-control` (the default) and the test-control
  module, protocol strings and HTTP listener are not compiled in. Reverting the
  `windows-native/src/test_control`, `src/ui/test_control.rs`, the
  `#[cfg(feature = "test-control")]` branches in `src/ui/mod.rs` and the two
  scripts restores the previous binary exactly; `build.ps1` /
  `scripts/build-native.ps1` are untouched.
* Android: `BridgeApi`/`AndroidBridgeBackend`/`RequestAuthenticator` and the
  JVM tests are additive; `BridgeServer` can be reverted independently. Unit
  test dependencies are `testImplementation` only and never enter the APK.
* Generated TLS material (`android/keystore/server.p12`,
  `android/app/src/main/assets/server.p12`, `mcp/smsbridge-cert.pem`) stays
  git-ignored and is never committed; regenerate with
  `python android/tools/gen_cert.py` when needed.
