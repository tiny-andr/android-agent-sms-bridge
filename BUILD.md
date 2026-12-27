# Building

## Requirements

| Component | Version | Notes |
|---|---|---|
| JDK | 17+ (21 LTS recommended) | Gradle / AGP require it |
| Android SDK | platform 36, build-tools 36.0.0, platform-tools | Android 16 |
| Gradle | 8.13 | or use an Android Studio bundle |

Verified combo: **AGP 8.13.0 · Kotlin 2.1.21 · Gradle 8.13 · compileSdk/targetSdk 36 · minSdk 34**.

## Fast path: Android Studio

Install [Android Studio](https://developer.android.com/studio), open this folder, let it
download the SDK, then **Build → Build APK(s)**.

## TLS certificate (required before building)

The app serves HTTPS and needs `android/app/src/main/assets/server.p12`. It holds a
private key, so it is git-ignored. Generate it once after cloning:

```bash
python android/tools/gen_cert.py
# Windows alternative:
# powershell -ExecutionPolicy Bypass -File android\tools\gen-cert.ps1
```

This writes `keystore/server.p12`, copies it into the app assets, and exports
`mcp/smsbridge-cert.pem`.

**Why it is not in the repo:** committing the private key would let anyone who
reads the repo decrypt captured traffic, which defeats TLS entirely.

**What this means for your build:** the generated certificate is baked into
*your* APK. The Python client (`mcp/smsctl.py pair`) requires the certificate
fingerprint shown on the phone's Pairing screen (`--fingerprint`); it only pins
the certificate after the answering host's SHA-256 matches the value you pass.
`gen_cert.py` also exports `mcp/smsbridge-cert.pem`, which the client uses when
already pinned.

The build fails with a clear message if the keystore is missing, so you cannot
accidentally ship an app that crashes on service start.

## Release signing (required for `assembleRelease`)

Release builds are signed with `android/keystore/release.p12`, git-ignored. Generate it once:

```bash
python android/tools/gen_signing.py
```

That writes `android/keystore/release.p12` and `android/keystore/release.properties` with a random
password. The signature is what lets an installed copy accept an update in place:
if the key is lost or regenerated, every installed app must be uninstalled before
it can take a newer build. Back both files up somewhere durable, never commit them,
and note that `gen_signing.py` refuses to overwrite an existing key.

`assembleDebug` does not need it — only release builds fail without it, with a
message pointing at the generator.

> Builds up to 1.0.3 were signed with the local debug key, so moving to 1.1.0+
> requires one uninstall on any phone that already has an older release.

## Command line

1. **JDK 17+** — e.g. [Temurin 21](https://adoptium.net/temurin/releases/). Set `JAVA_HOME`.
2. **Android command-line tools** —
   [download](https://developer.android.com/studio#command-line-tools-only), unzip so you have
   `<sdk>/cmdline-tools/latest/bin/sdkmanager`, then:
   ```bash
   sdkmanager "platforms;android-36" "build-tools;36.0.0" "platform-tools"
   ```
3. **Gradle 8.13** — [download](https://gradle.org/releases/) or use the Android Studio one.
4. **Point the project at your SDK** (do not commit this file):
   ```bash
   # local.properties
   sdk.dir=/absolute/path/to/Android/Sdk
   ```
   Windows form: `sdk.dir=C\:\\Android\\Sdk`
5. **Build**:
   ```bash
   gradle -p android assembleDebug
   ```
   Output: `android/app/build/outputs/apk/debug/app-debug.apk`

Install on a phone:
```bash
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

## Reader APK (`android/client`)

The reader is a second application module in the same Gradle project, so it uses the same JDK/SDK/
Gradle and the same `local.properties`. It has its own applicationId
(`com.tinyandr.smsbridge.client`) and does not need the TLS keystore the server app requires.

```bash
gradle -p android :client:assembleDebug     # android/client/build/outputs/apk/debug/client-debug.apk
gradle -p android :client:testDebugUnitTest # JVM tests incl. a local HTTPS server, no phone needed
gradle -p android :client:assembleRelease   # needs android/keystore/release.p12, like the server app
```

Install and pair:
```bash
adb install -r android/client/build/outputs/apk/debug/client-debug.apk
# in the app: Pair phone -> https://<server-phone-ip>:8787 -> test connection -> 6-digit code
```

Design notes, the Windows-client parity matrix and the intentional differences are in
[docs/android-client.md](docs/android-client.md).

## Tests (no phone, no GUI clicking)

Android server unit tests run on a plain JVM against the production protocol
code (`BridgeApi` / `RequestAuthenticator` via an in-memory backend); the test
dependencies are `testImplementation` only, and no test port or component is
added to the APK. They still go through `preBuild`, so the git-ignored TLS
certificate is a prerequisite — generate it once (this also overwrites
`mcp/smsbridge-cert.pem`, which is git-ignored in this tree):

```bash
python android/tools/gen_cert.py
gradle -p android :app:testDebugUnitTest
gradle -p android :app:testDebugUnitTest --tests "com.tinyandr.smsbridge.http.*"
gradle -p android :app:assembleDebug :client:assembleDebug :client:testDebugUnitTest :updater:testDebugUnitTest
```

The reader tests (`:client:testDebugUnitTest`) and updater tests
(`:updater:testDebugUnitTest`) need no TLS keystore and no device.

Windows native tests: the default `cargo test` covers the existing controller
and store suites. The opt-in test-control surface is a Cargo feature
(`test-control`, **not** in default features); only a build with that feature
understands `--test-mode`, and a default/release build exits 64 with
`smsbridge: test_control_unavailable`:

```powershell
# existing regression suite (feature off)
cargo test --manifest-path windows-native/Cargo.toml
# test-control unit/integration tests + hidden test build
cargo test --manifest-path windows-native/Cargo.toml --features test-control
cargo build --manifest-path windows-native/Cargo.toml --features test-control
# black-box smoke: isolated temp dir, loopback 127.0.0.1, random token
python windows-native\scripts\test-control-smoke.py --exe windows-native\target\debug\windows-native.exe
# gates incl. no-focus/foreground check, stderr redaction, concurrency, cleanup,
# and the release binary check (no /test/v1 strings, --test-mode exits 64)
cargo build --release --manifest-path windows-native/Cargo.toml
pwsh -NoProfile -File windows-native\scripts\test-control-gates.ps1 `
  -Exe windows-native\target\debug\windows-native.exe `
  -ReleaseExe windows-native\target\release\windows-native.exe
```

Contract, HTTP JSON, action whitelist, redaction rules, Android resource-ID
locators and rollback notes are in [docs/testing.md](docs/testing.md). Release
artifacts and the server/reader APK signing flow above are unchanged.

## For AI agents

If you are an agent and this machine has no Android toolchain, **set it up yourself** instead of
asking the user:

1. install Temurin JDK 21 and set `JAVA_HOME`
2. install Android command-line tools, then
   `sdkmanager "platforms;android-36" "build-tools;36.0.0" "platform-tools"`
3. install Gradle 8.13 and add it to `PATH`
4. write `android/local.properties` containing `sdk.dir=<your sdk path>`
5. run `gradle -p android assembleDebug`

First build pulls ~700 MB of dependencies into `~/.gradle/caches` (shared by every Android project
on the machine, so only the first one is slow).

Maven repositories are pre-configured to Aliyun mirrors in `settings.gradle.kts`, so mainland China
builds work without a proxy.

## Release artifact naming

Every distributed artifact uses `<product>-v<version>-<platform>-<architecture>.<extension>`. Each field is defined once and derived everywhere else:

| Artifact | Canonical filename | Product / platform / architecture source | Version source |
|---|---|---|---|
| Android server (phone app serving the API) | `SMSBridge-Server-v<X.Y.Z>-android-universal.apk` | `android/release-identity.json` section `server` | `versionName` in `android/app/build.gradle.kts` |
| Android reader (second phone) | `SMSBridge-Client-v<X.Y.Z>-android-universal.apk` | `android/release-identity.json` section `client` | `versionName` in `android/client/build.gradle.kts` |
| Windows desktop client | `Windows-SMSBridge-Client-Setup-v<X.Y.Z>-win-x64.exe` | `windows-native/release-identity.json` | `windows-native/Cargo.toml` |

- `android/release-identity.json` holds each Android app's `entryKey` (`android` / `androidClient`), `product`, `platform`, `architecture` and `extension`. `android/updater/build.gradle.kts` embeds those strings into generated `BuildConfig` fields; `AndroidApp` turns them into the typed identities used by `UpdateManager`/`UpdateManifest`. `scripts/release-artifacts.ps1` reads the same file for `build.ps1` staging and for the `latest.json` generator in `windows-native/scripts/build-native.ps1`. Nothing else spells out an Android release filename.
- Both APKs are pure Java/Kotlin with no `lib/` native ABI libraries, so their architecture label is `android-universal`. `build.ps1` reads the built APK's `lib/<abi>/` entries before staging and fails if a `universal` identity is paired with a single-ABI package (zero or multiple ABIs qualify). Gradle's own outputs (`app-release.apk`, `client-release.apk`) are internal build products, not release assets.
- The Android and Windows versions have separate sources and currently align at 2.2.6: Windows `Cargo.toml` is 2.2.6, and both Android modules' `versionName` are 2.2.6 (server `versionCode = 13`, reader `versionCode = 226`). `latest.json` has top-level `version` / `notes` / `asset` for Windows (2.2.6) and separate `android` / `androidClient` entries, each with its own `version` (2.2.6) plus `name`, `size`, `sha256`, `url` measured from the staged APK. Android URLs live under the release tag being published (`v2.2.6`). The generator still allows an Android entry's `version` to lag the Windows version in a future release; it is never overwritten with the Windows version.
- The Android updaters accept only the exact canonical asset name derived from their own entry's version and the shared identity. Legacy `-Android-<version>` names, a missing or uppercase `v`, uppercase/misplaced tags, a missing or wrong architecture, toolchain ABI aliases, debug-suffixed assets and another version's asset are all rejected; debug builds (`versionName` `x.y.z-debug`) still compare against the numeric release version. The Windows updater is unchanged and accepts only its own canonical `.exe`.
- `build.ps1 -Android` stages both APKs and, when `dist\latest.json` already describes a staged Windows release, refreshes only its `android` / `androidClient` entries. It never recompiles or rewrites the Windows installer: the existing exe, its `.sha256` sidecar and the top-level `version` / `notes` / `asset` are verified and kept verbatim. `build.ps1 -Android` also removes only the superseded legacy-named local files of the same Android version, after the newly built APK is staged and its hash matches the Gradle output; historical versions stay in `dist\`.

## Windows client

The desktop app lives in `windows-native/` — a native egui/glow client (single process,
no WebView2). It is the only Windows client in the workspace; the retired Tauri 2 and
Electron clients remain in git history only.

Requirements: Rust with the MSVC toolchain, PowerShell 7 (`pwsh`), and **Inno Setup 6.x**
(`ISCC.exe`; the `x64compatible` settings need a current 6.x release). The script also
finds a per-user install under `%USERPROFILE%\InnoSetup6\` or
`%LOCALAPPDATA%\Programs\Inno Setup 6\`. Use `-Iscc <path>` or `ISCC_EXE` to point at a
different compiler. NSIS is no longer used for the Windows client.

```powershell
.\build.ps1 -Windows     # cargo build --release --locked + Inno Setup installer into dist\
# or directly (optional: -Iscc C:\path\ISCC.exe):
pwsh -NoProfile -File .\windows-native\scripts\build-native.ps1
```

The version comes only from `windows-native\Cargo.toml` and is passed to ISCC as
`/DAppVersion=<ver>`. The release artifact identity is defined once in
`windows-native\release-identity.json` (`product`, `platform`, `architecture`); the build
script reads it for ISCC (`/DArtifactProduct`, `/DArtifactPlatform`,
`/DArtifactArchitecture`) and for the manifest, while `build.rs` embeds the same fields
for the Rust updater. Inno derives `OutputBaseFilename` as
`<product>-v<version>-<platform>-<architecture>`. The installer is written as
`dist\Windows-SMSBridge-Client-Setup-v<ver>-win-x64.exe` with a matching `.sha256` file
and a static update manifest `dist\latest.json`; the build script prints the final path,
exact size, SHA-256 and modification time. The filename `v` prefix belongs only to the
artifact name; the manifest `version` and PE metadata stay plain numeric. Pass
`-Notes "..."` to fill the release notes shown in the app; pass
`-AndroidApk <apk> -AndroidVersion <ver>` and `-AndroidClientApk <apk>
-AndroidClientVersion <ver>` to also include the Android server and reader APK entries,
otherwise those entries are omitted. Those APK paths must already be the canonically named
files staged in `dist\`; the generator derives each entry's `name`/`url` from
`android\release-identity.json` and the entry version, measures `size`/`sha256` from the bytes,
and throws on a legacy-named APK instead of publishing it. `-ManifestOnly` on
`build-native.ps1` is the Android-only refresh path described above: it writes `latest.json` from
the already staged Windows exe without invoking Cargo or ISCC and without touching that exe or
its sidecar. The product token keeps the original
`Windows-SMSBridge-Client-Setup-` prefix so older installed NSIS updaters (which match
that prefix and `.exe`) still recognise the new artifact; the new Rust updater accepts
only the exact canonical filename derived from the shared identity and a numeric
three-part version. Rebuilding removes only superseded outputs of the same version (the
retired NSIS name and the earlier non-canonical `...-<ver>-win-x64.exe`); historical
releases of other versions stay untouched in `dist\`.

The installer source is `windows-native\installer\SmsBridge.iss` (per-user, no UAC).
Fresh installs default to `%LOCALAPPDATA%\Programs\Windows SMS Bridge\`. An existing
pre-Inno NSIS install is detected by its old uninstall entry and upgraded in place in its
existing folder; its old uninstall registration, `uninstall.exe` and (if the folder was
changed) old files are removed so only the Inno Apps & Features entry remains. User data
is never in `{app}` and is preserved. The wizard is available in English, Simplified
Chinese and Japanese; desktop shortcut is offered checked by default and "start with
Windows" is opt-in. The autostart task writes only
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Windows SMS Bridge` with the app's
`--autostart` marker.

Install/upgrade never force-kills. When the app is running, Setup asks it to leave via the
private `WindowsSmsBridge.InstallerAnchor` window (also present while hidden in the tray)
and waits for the process to exit, aborting before changing files on timeout. In-app
updates launch the verified installer with `/SILENT /NORESTART /WAITPID=<own pid>
/RELAUNCH=1`; after the installer really starts, the app flushes and exits normally. An
old NSIS build does not know the private message, so it must be exited normally before a
manual upgrade. Its updater starts the next release with the legacy NSIS flag `/S`; the
Inno script recognises that alone as a compatibility alias and relaunches itself once as
`/SILENT /NORESTART` (dropping `/S`), so the old updater's hand-off stays silent. The new
app never passes `/S`. Uninstall, after confirmation, terminates processes whose image is
under the install folder and waits for them before Inno deletes the program files; user data
and autostart registration belong to the current user and the latter is cleaned up.

Data lives in `%APPDATA%\Windows SMS Bridge\` (`config.json` + `messages.json`) —
the same files the Electron build used, so upgrading keeps every pairing and
cached message. The pairing token is DPAPI-encrypted and only readable by the
current Windows account.

`windows-native/scripts/measure-native.ps1` is the memory measurement script.
`windows-native/scripts/gen-rust-i18n.cjs` regenerates `src/core/i18n_table.rs` from
`scripts/i18n.js`; pass `--check` to verify the committed table is current.

Every app updates itself from this repository's GitHub Releases. A release must be
tagged `vX.Y.Z` and carry all four artifacts, each picked by filename:

| Artifact | Purpose |
|---|---|
| `SMSBridge-Server-vX.Y.Z-android-universal.apk` | phone app that serves the API |
| `SMSBridge-Client-vX.Y.Z-android-universal.apk` | second phone that reads from it |
| `Windows-SMSBridge-Client-Setup-vX.Y.Z-win-x64.exe` | Windows desktop client |
| `latest.json` | static update manifest for the Windows client and both Android apps (generated by `build.ps1` / `build-native.ps1`) |

The Android `X.Y.Z` in those names is each APK's own version and can differ from the Windows
version in the same release; `latest.json` keeps them separate (`android.version` /
`androidClient.version` versus the top-level Windows `version`).

The Windows client and both Android apps check for updates on every launch by reading the
static manifest at
`https://github.com/tiny-andr/android-agent-sms-bridge/releases/latest/download/latest.json`
instead of calling the GitHub REST API, so they are not subject to the anonymous API rate
limit (HTTP 403). The manifest carries top-level `version`, `notes`, and the Windows
installer's `asset.name` / `asset.size` / `asset.sha256` / `asset.url`; `build.ps1` also
adds an `android` entry for the server APK and an `androidClient` entry for the reader APK
(each with `version`, `notes`, `name`, `size`, `sha256`, `url`). The Windows updater reads
the top-level fields and `asset`; the Android server updater reads only `android`, and the
Android reader updater reads only `androidClient`. Both APK updaters use the same rules as
the Windows client: missing SHA-256 or size refuses the update, and a downloaded APK must
match the manifest's exact size and SHA-256 before the system installer opens; mirrors are
tried only for the package, never for the manifest. Upload `latest.json` to every release
next to the installer and both APKs.
