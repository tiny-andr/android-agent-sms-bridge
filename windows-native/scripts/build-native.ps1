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
name is used for .sha256 and the update manifest. Android manifest entries use
android\release-identity.json (through scripts\release-artifacts.ps1): each
entry is written only for an already canonically named APK, with its own
Android version and the measured size/SHA-256 of the staged bytes. This script
never installs, launches, signs or uploads anything.

.PARAMETER Iscc
Optional path to ISCC.exe. Otherwise ISCC_EXE, PATH and common install folders
are tried (including the per-user Inno Setup 6 and InnoSetup6 locations).

.PARAMETER ManifestOnly
Refresh latest.json in DistDir without building or touching the Windows
artifact: reuse the already staged installer (<product>-v<version>-win-x64.exe
plus its .sha256 sidecar), keep the existing top-level version/notes/asset
intact and rewrite only the android/androidClient entries supplied. Used by
build.ps1 -Android so an Android-only rebuild still updates the manifest.
#>
param(
    [string]$DistDir = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'dist'),
    [string]$Notes = '',
    [string]$AndroidApk = '',
    [string]$AndroidVersion = '',
    [string]$AndroidClientApk = '',
    [string]$AndroidClientVersion = '',
    [switch]$SkipBuild,
    [switch]$ManifestOnly,
    [string]$Iscc = ''
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$repoRoot = Split-Path -Parent $root
. (Join-Path $repoRoot 'scripts\release-artifacts.ps1')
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

$DistDir = [System.IO.Path]::GetFullPath($DistDir)
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
$DistDir = (Resolve-Path -LiteralPath $DistDir).Path
$outfile = Join-Path $DistDir $leaf
$sidecar = "$outfile.sha256"
$existingManifest = $null
$existingManifestPath = Join-Path $DistDir 'latest.json'

if ($ManifestOnly) {
    # Never rebuild or rewrite the Windows artifact in this mode. Reuse exactly
    # what was staged earlier, prove it still matches its sidecar and the
    # existing manifest, and only rewrite the Android entries afterwards.
    if (-not (Test-Path -LiteralPath $outfile -PathType Leaf)) {
        throw "-ManifestOnly: no staged Windows installer at $outfile"
    }
    if (-not (Test-Path -LiteralPath $sidecar -PathType Leaf)) {
        throw "-ManifestOnly: staged installer checksum missing: $sidecar"
    }
    $item = Get-Item -LiteralPath $outfile
    $sha = (Get-FileHash -LiteralPath $outfile -Algorithm SHA256).Hash.ToLowerInvariant()
    $sidecarText = (Get-Content -LiteralPath $sidecar -Raw).Trim()
    if ($sidecarText -cne "$sha  $leaf") {
        throw "-ManifestOnly: staged installer does not match $sidecar ($sidecarText); rebuild Windows instead"
    }
    if (Test-Path -LiteralPath $existingManifestPath -PathType Leaf) {
        try {
            $existingManifest = Get-Content -LiteralPath $existingManifestPath -Raw | ConvertFrom-Json
        } catch {
            throw "cannot parse staged ${existingManifestPath}: $($_.Exception.Message)"
        }
        if ([string]$existingManifest.version -cne $version -or
            [string]$existingManifest.asset.name -cne $leaf -or
            [long]$existingManifest.asset.size -ne $item.Length -or
            [string]$existingManifest.asset.sha256 -ine $sha) {
            throw "-ManifestOnly: staged latest.json top-level version/asset no longer matches $leaf and its bytes; rebuild Windows instead"
        }
    }
    # Existing release notes belong to the staged Windows release and stay
    # untouched; -Notes is only a fallback when no manifest was staged yet.
    $effectiveNotes = if ($existingManifest) { [string]$existingManifest.notes } else { $Notes }
    $modified = $item.LastWriteTime
    Write-Host "manifest-only refresh: reusing staged $leaf ($($item.Length) bytes, sha256 $sha); Windows artifact untouched"
}
else {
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

    # Never let a stale file from an earlier invocation satisfy the existence check.
    if (Test-Path -LiteralPath $outfile) { Remove-Item -LiteralPath $outfile -Force }
    if (Test-Path -LiteralPath $sidecar) { Remove-Item -LiteralPath $sidecar -Force }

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
    Set-Content -LiteralPath $sidecar -Value "$sha  $leaf" -Encoding ascii
    $effectiveNotes = $Notes
}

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
    notes   = $effectiveNotes
    asset   = [ordered]@{
        name   = $leaf
        size   = $item.Length
        sha256 = $sha
        url    = "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v$version/$leaf"
    }
}

# Android entries come only from android\release-identity.json + the staged
# APK bytes, via scripts\release-artifacts.ps1. Each entry keeps its own
# Android version (which may lag the Windows top-level version); its name must
# already equal the canonical <product>-v<androidVersion>-android-<arch>.apk,
# otherwise the generator fails instead of publishing a legacy filename. The
# URL points at the release being published (the Windows version's tag).
if ($AndroidApk) {
    $updateManifest['android'] = New-AndroidManifestEntry -RepoRoot $repoRoot -Role 'server' `
        -ApkPath $AndroidApk -ApkVersion $AndroidVersion -ReleaseVersion $version -Notes $effectiveNotes
}
if ($AndroidClientApk) {
    $updateManifest['androidClient'] = New-AndroidManifestEntry -RepoRoot $repoRoot -Role 'client' `
        -ApkPath $AndroidClientApk -ApkVersion $AndroidClientVersion -ReleaseVersion $version -Notes $effectiveNotes
}

if ($ManifestOnly) {
    # Only the Android entries of a staged manifest may change here. Rebuild
    # the top-level object from the already verified staged facts and refuse to
    # write if it differs from what was staged (e.g. notes edited elsewhere).
    if ($existingManifest) {
        $topLevel = [ordered]@{
            version = [string]$existingManifest.version
            notes   = [string]$existingManifest.notes
            asset   = [ordered]@{
                name   = [string]$existingManifest.asset.name
                size   = [long]$existingManifest.asset.size
                sha256 = ([string]$existingManifest.asset.sha256).ToLowerInvariant()
                url    = [string]$existingManifest.asset.url
            }
        }
        $expectedTopLevel = [ordered]@{
            version = $version
            notes   = $effectiveNotes
            asset   = [ordered]@{
                name   = $leaf
                size   = $item.Length
                sha256 = $sha
                url    = "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v$version/$leaf"
            }
        }
        $topLevelJson = $topLevel | ConvertTo-Json -Depth 4 -Compress
        $expectedTopLevelJson = $expectedTopLevel | ConvertTo-Json -Depth 4 -Compress
        if ($topLevelJson -cne $expectedTopLevelJson) {
            throw "-ManifestOnly: staged latest.json top-level fields are not self-consistent; rebuild Windows instead"
        }
        # Emit the staged top-level values verbatim, then the refreshed Android entries.
        $updateManifest = [ordered]@{
            version = $topLevel.version
            notes   = $topLevel.notes
            asset   = $topLevel.asset
        }
        if ($AndroidApk) {
            $updateManifest['android'] = New-AndroidManifestEntry -RepoRoot $repoRoot -Role 'server' `
                -ApkPath $AndroidApk -ApkVersion $AndroidVersion -ReleaseVersion $version -Notes $effectiveNotes
        }
        if ($AndroidClientApk) {
            $updateManifest['androidClient'] = New-AndroidManifestEntry -RepoRoot $repoRoot -Role 'client' `
                -ApkPath $AndroidClientApk -ApkVersion $AndroidClientVersion -ReleaseVersion $version -Notes $effectiveNotes
        }
    }
}
$manifestPath = Join-Path $DistDir 'latest.json'
$manifestJson = $updateManifest | ConvertTo-Json -Depth 4
Set-Content -LiteralPath $manifestPath -Value $manifestJson -Encoding utf8NoBOM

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
