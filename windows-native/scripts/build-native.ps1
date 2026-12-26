#requires -Version 7
<#
.SYNOPSIS
Release-build the native Windows client, compile its Inno Setup installer,
write the update manifest, and report the final artifact fingerprint.

.DESCRIPTION
Version comes only from windows-native\Cargo.toml. The artifact product token,
platform and architecture come only from windows-native\release-identity.json
(shared with build.rs and the Rust updater). Cargo is invoked with --locked.
ISCC receives /DAppVersion=<x.y.z> plus the identity tokens and derives
OutputBaseFilename as <product>-v<version>-<platform>-<arch>. The same derived
name is used for .sha256 and the update manifest. This script never installs,
launches, signs or uploads anything.

.PARAMETER Iscc
Optional path to ISCC.exe. Otherwise ISCC_EXE, PATH and common install folders
are tried (including the per-user Inno Setup 6 and InnoSetup6 locations).
#>
param(
    [string]$DistDir = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'dist'),
    [string]$Notes = '',
    [string]$AndroidApk = '',
    [string]$AndroidVersion = '',
    [string]$AndroidClientApk = '',
    [string]$AndroidClientVersion = '',
    [switch]$SkipBuild,
    [string]$Iscc = ''
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $root 'Cargo.toml'
$identityFile = Join-Path $root 'release-identity.json'
$exe = Join-Path $root 'target\release\windows-native.exe'

function Find-Iscc {
    param([string]$Explicit)
    if ($Explicit) {
        if (Test-Path -LiteralPath $Explicit -PathType Leaf) { return (Resolve-Path -LiteralPath $Explicit).Path }
        throw "ISCC not found at -Iscc path: $Explicit"
    }
    if ($env:ISCC_EXE -and (Test-Path -LiteralPath $env:ISCC_EXE -PathType Leaf)) {
        return (Resolve-Path -LiteralPath $env:ISCC_EXE).Path
    }
    $onPath = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
        $(if (${env:ProgramFiles(x86)}) { Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe' }),
        (Join-Path $env:USERPROFILE 'InnoSetup6\ISCC.exe'),
        (Join-Path $env:USERPROFILE 'Inno Setup 6\ISCC.exe')
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    throw 'ISCC.exe (Inno Setup 6) not found. Install Inno Setup, or pass -Iscc / set ISCC_EXE.'
}

# Single source of truth: the [package] version at the top of Cargo.toml.
$versionMatch = Select-String -LiteralPath $manifest -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $versionMatch) { throw "cannot read the package version from $manifest" }
$version = $versionMatch.Matches[0].Groups[1].Value
if ($version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version '$version' is not numeric x.y.z (needed for the single version source, PE metadata and manifest)"
}
Write-Host "version: $version"

# Single source of the release artifact identity. build.rs embeds these same
# three fields for the Rust updater; Inno gets them via /D below. Never derive
# them from AppName (which is the spaced, user-facing product name).
if (-not (Test-Path -LiteralPath $identityFile -PathType Leaf)) {
    throw "release identity file missing: $identityFile"
}
try {
    $identity = Get-Content -LiteralPath $identityFile -Raw | ConvertFrom-Json
} catch {
    throw "cannot parse ${identityFile}: $($_.Exception.Message)"
}
$productId = [string]$identity.product
$platform = [string]$identity.platform
$architecture = [string]$identity.architecture
if ($productId -cnotmatch '^[A-Za-z0-9]+(?:[.-][A-Za-z0-9]+)*$') {
    throw "release-identity.json product '$productId' must use ASCII letters/digits with single '.' or '-' separators (no spaces/underscores)"
}
if ($platform -cnotmatch '^[a-z0-9]+(?:-[a-z0-9]+)*$') {
    throw "release-identity.json platform '$platform' must be lowercase ASCII letters/digits"
}
if ($architecture -cnotmatch '^[a-z0-9]+(?:-[a-z0-9]+)*$') {
    throw "release-identity.json architecture '$architecture' must be lowercase ASCII letters/digits"
}
$artifactStem = "$productId-v$version-$platform-$architecture"
$leaf = "$artifactStem.exe"
Write-Host "artifact identity: $productId / $platform / $architecture -> $leaf"

if (-not $SkipBuild) {
    # Remove only the final build output to prove cargo regenerated it in this
    # invocation. Incremental artifacts/dependencies under target stay cached.
    if (Test-Path -LiteralPath $exe) { Remove-Item -LiteralPath $exe -Force }
    $buildStarted = [DateTime]::UtcNow
    Write-Host '== windows-native: cargo build --release --locked =='
    & cargo build --release --locked --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) { throw "windows-native cargo build failed (exit $LASTEXITCODE)" }
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw "release artifact missing after cargo build: $exe"
    }
    $exeItem = Get-Item -LiteralPath $exe
    if ($exeItem.LastWriteTimeUtc -lt $buildStarted.AddSeconds(-2)) {
        throw "release executable was not regenerated by this cargo build: $exe"
    }
    Write-Host "release exe: $exe ($($exeItem.Length) bytes, written $($exeItem.LastWriteTime.ToString('o')))"
}
else {
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "release executable missing: $exe" }
    Write-Host 'skip cargo build (-SkipBuild); using existing release executable'
}

$isccPath = Find-Iscc -Explicit $Iscc
$iss = Join-Path $root 'installer\SmsBridge.iss'
if (-not (Test-Path -LiteralPath $iss -PathType Leaf)) { throw "installer script missing: $iss" }

$DistDir = [System.IO.Path]::GetFullPath($DistDir)
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
$DistDir = (Resolve-Path -LiteralPath $DistDir).Path
$outfile = Join-Path $DistDir $leaf
# Never let a stale file from an earlier invocation satisfy the existence check.
if (Test-Path -LiteralPath $outfile) { Remove-Item -LiteralPath $outfile -Force }
if (Test-Path -LiteralPath "$outfile.sha256") { Remove-Item -LiteralPath "$outfile.sha256" -Force }

$compileStarted = [DateTime]::UtcNow
Write-Host "ISCC: $isccPath"
& $isccPath "/DAppVersion=$version" "/DArtifactProduct=$productId" "/DArtifactPlatform=$platform" "/DArtifactArchitecture=$architecture" "/DOutputDir=$DistDir" $iss
if ($LASTEXITCODE -ne 0) { throw "Inno Setup compile failed (exit $LASTEXITCODE)" }
$item = Get-Item -LiteralPath $outfile -ErrorAction SilentlyContinue
if (-not $item -or $item.PSIsContainer) { throw "expected installer was not produced: $outfile" }
if ($item.LastWriteTimeUtc -lt $compileStarted.AddSeconds(-2)) { throw "installer was not generated by this compile: $outfile" }
if ($item.Length -gt 8MB) { throw "installer over 8 MB: $($item.Length)" }

$sha = (Get-FileHash -LiteralPath $outfile -Algorithm SHA256).Hash.ToLowerInvariant()
$modified = $item.LastWriteTime
Set-Content -LiteralPath "$outfile.sha256" -Value "$sha  $leaf" -Encoding ascii

# Static version manifest shared by the Windows updater (top-level version,
# notes, asset), the Android server updater (android entry) and the Android
# reader updater (androidClient entry). All read it from
# releases/latest/download/latest.json on GitHub. Upload it as a release asset
# together with the installer and both APKs. The Windows asset name is the
# canonical <product>-v<version>-<platform>-<arch>.exe derived above: its
# product token keeps the legacy `Windows-SMSBridge-Client-Setup-` prefix, so
# already-installed pre-Inno updaters (prefix + .exe) still recognise it.
$updateManifest = [ordered]@{
    version = $version
    notes   = $Notes
    asset   = [ordered]@{
        name   = $leaf
        size   = $item.Length
        sha256 = $sha
        url    = "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v$version/$leaf"
    }
}

function Add-ApkManifestEntry {
    param(
        [string]$Key,
        [string]$ApkPath,
        [string]$ApkVersion,
        [string]$NamePattern
    )
    if (-not (Test-Path -LiteralPath $ApkPath -PathType Leaf)) {
        throw "missing Android APK: $ApkPath"
    }
    $apkItem = Get-Item -LiteralPath $ApkPath
    $apkLeaf = $apkItem.Name
    $ver = $ApkVersion.Trim().TrimStart('v')
    if (-not $ver -and $apkLeaf -match $NamePattern) { $ver = $Matches[1] }
    if (-not $ver) { throw "missing version for Android APK: $apkLeaf" }
    $apkSha = (Get-FileHash -LiteralPath $apkItem.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    # Every entry points at the release being published (the Windows version's
    # tag). Android version names can lag behind the tag.
    $updateManifest[$Key] = [ordered]@{
        version = $ver
        notes   = $Notes
        name    = $apkLeaf
        size    = $apkItem.Length
        sha256  = $apkSha
        url     = "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v$version/$apkLeaf"
    }
}

if ($AndroidApk) {
    Add-ApkManifestEntry -Key 'android' -ApkPath $AndroidApk -ApkVersion $AndroidVersion `
        -NamePattern '^SMSBridge-Server-Android-(.+)\.apk$'
}
if ($AndroidClientApk) {
    Add-ApkManifestEntry -Key 'androidClient' -ApkPath $AndroidClientApk -ApkVersion $AndroidClientVersion `
        -NamePattern '^SMSBridge-Client-Android-(.+)\.apk$'
}
$manifestPath = Join-Path $DistDir 'latest.json'
$updateManifest | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $manifestPath -Encoding utf8NoBOM

# Remove only superseded outputs of THIS version from staging:
#   - the retired NSIS name (<product>-<version>.exe);
#   - the previous Inno output that omitted the filename-only `v`
#     (<product>-<version>-win-x64.exe) and its sidecar.
# Historical releases of other versions are archival and are never touched.
$retiredSameVersion = @(
    "Windows-SMSBridge-Client-Setup-$version.exe",
    "Windows-SMSBridge-Client-Setup-$version-win-x64.exe"
)
foreach ($retiredLeaf in $retiredSameVersion) {
    if ($retiredLeaf -eq $leaf) { continue }
    $retired = Join-Path $DistDir $retiredLeaf
    if (Test-Path -LiteralPath $retired -PathType Leaf) {
        Remove-Item -LiteralPath $retired -Force
        if (Test-Path -LiteralPath "$retired.sha256") { Remove-Item -LiteralPath "$retired.sha256" -Force }
        Write-Host "removed superseded same-version artifact: $retired"
    }
}

[pscustomobject]@{
    Version  = $version
    Path     = $item.FullName
    Size     = $item.Length
    SHA256   = $sha
    Modified = $modified
} | Format-List
Write-Host "manifest: $manifestPath"
