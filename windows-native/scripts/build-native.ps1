param(
    [string]$DistDir = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'dist'),
    [string]$Notes = '',
    [string]$AndroidApk = '',
    [string]$AndroidVersion = '',
    [string]$AndroidClientApk = '',
    [string]$AndroidClientVersion = '',
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $root 'Cargo.toml'
$version = (Select-String -Path $manifest -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
$exe = Join-Path $root 'target\release\windows-native.exe'

if (-not $SkipBuild) {
    Write-Host '== windows-native: cargo build --release =='
    & cargo build --release --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) { throw 'windows-native cargo build failed' }
}
if (-not (Test-Path $exe)) { throw "missing exe: $exe" }

$nsisCandidates = @(
    (Join-Path $env:LOCALAPPDATA 'tauri\NSIS\makensis.exe'),
    (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
)
$makensis = $nsisCandidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $makensis) { throw 'makensis not found (install Tauri CLI or NSIS)' }

New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
$DistDir = (Resolve-Path -LiteralPath $DistDir).Path
$outfile = Join-Path $DistDir "Windows-SMSBridge-Client-Setup-$version.exe"
$icon = Join-Path $root 'assets\icon.ico'
$script = Join-Path $root 'installer\installer.nsi'

$argsList = @(
    "/DVERSION=$version",
    "/DSOURCE_EXE=$exe",
    "/DOUTFILE=$outfile",
    "/DINSTALLER_ICON=$icon",
    $script
)
& $makensis @argsList
if ($LASTEXITCODE -ne 0) { throw "NSIS build failed (exit $LASTEXITCODE)" }
if (-not (Test-Path $outfile)) { throw "installer not found: $outfile" }

$item = Get-Item $outfile
$sha = (Get-FileHash $outfile -Algorithm SHA256).Hash.ToLowerInvariant()
$leaf = Split-Path -Leaf $outfile
Set-Content -Path "$outfile.sha256" -Value "$sha  $leaf" -Encoding ascii

# Static version manifest shared by the Windows updater (top-level version,
# notes, asset), the Android server updater (android entry) and the Android
# reader updater (androidClient entry). All read it from
# releases/latest/download/latest.json on GitHub. Upload it as a release asset
# together with the installer and both APKs.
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
$updateManifest | ConvertTo-Json -Depth 4 | Set-Content -Path $manifestPath -Encoding utf8NoBOM

Write-Host "installer: $outfile"
Write-Host "size: $($item.Length) bytes"
Write-Host "sha256: $sha"
Write-Host "manifest: $manifestPath"
if ($item.Length -gt 8MB) { throw "installer over 8 MB: $($item.Length)" }
