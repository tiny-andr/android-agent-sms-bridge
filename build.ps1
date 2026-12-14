# Builds every installable artifact into dist/.
#
#   .\build.ps1              # all three
#   .\build.ps1 -Android     # both APKs (server + reader)
#   .\build.ps1 -Windows     # desktop client only
#   .\build.ps1 -Reader      # reader (查短信) APK only
#
# Artifacts:
#   dist\SMSBridge-Server-Android-<version>.apk  phone app that serves the API
#   dist\SMSBridge-Client-Android-<version>.apk  phone app that reads from it
#   dist\Windows-SMSBridge-Client-Setup-<version>.exe   desktop client

param(
    [switch]$Android,
    [switch]$Windows,
    [switch]$Reader
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$dist = Join-Path $root 'dist'

if (-not $Android -and -not $Windows -and -not $Reader) { $Android = $true; $Windows = $true }
if ($Reader) { $Android = $true }

New-Item -ItemType Directory -Force -Path $dist | Out-Null

if ($Android) {
    $gradle = Join-Path $root 'android\gradlew.bat'
    if (Test-Path $gradle) { $gradleExe = $gradle; $gradleArgs = @('-q') }
    else {
        $gradleExe = 'gradle'
        $gradleArgs = @('-q')
    }
    Write-Host '== Android (server) =='
    & $gradleExe @gradleArgs '-p' (Join-Path $root 'android') ':app:assembleRelease'
    if ($LASTEXITCODE -ne 0) { throw 'Android build failed' }

    $apk = Get-ChildItem (Join-Path $root 'android\app\build\outputs\apk\release\*.apk') |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    $version = (Select-String -Path (Join-Path $root 'android\app\build.gradle.kts') -Pattern 'versionName\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
    Copy-Item $apk.FullName (Join-Path $dist "SMSBridge-Server-Android-$version.apk") -Force
    Write-Host "  -> dist\SMSBridge-Server-Android-$version.apk"

    Write-Host '== Android (reader) =='
    & $gradleExe @gradleArgs '-p' (Join-Path $root 'android') ':client:assembleRelease'
    if ($LASTEXITCODE -ne 0) { throw 'Android reader build failed' }

    $readerApk = Get-ChildItem (Join-Path $root 'android\client\build\outputs\apk\release\*.apk') |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    $readerVersion = (Select-String -Path (Join-Path $root 'android\client\build.gradle.kts') -Pattern 'versionName\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
    Copy-Item $readerApk.FullName (Join-Path $dist "SMSBridge-Client-Android-$readerVersion.apk") -Force
    Write-Host "  -> dist\SMSBridge-Client-Android-$readerVersion.apk"
}

if ($Windows) {
    Write-Host '== Windows =='
    $win = Join-Path $root 'windows-rust'
    $cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
    if (-not $cargo) {
        $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
        if (-not (Test-Path $cargo)) { throw 'cargo not found — install the Rust toolchain first' }
    }
    Push-Location $win
    try {
        if (-not (Test-Path (Join-Path $win 'node_modules'))) {
            & npm install --no-audit --no-fund
            if ($LASTEXITCODE -ne 0) { throw 'npm install failed' }
        }
        $env:PATH = (Join-Path $env:USERPROFILE '.cargo\bin') + ';' + $env:PATH
        & npm run dist
        if ($LASTEXITCODE -ne 0) { throw 'Windows build failed' }
    } finally {
        Pop-Location
    }
    $version = (Get-Content (Join-Path $win 'package.json') -Raw | ConvertFrom-Json).version
    $installer = Join-Path $win "target\release\bundle\nsis\Windows-SMSBridge-Client-Setup-$version.exe"
    if (-not (Test-Path $installer)) { throw "installer not found: $installer" }
    Copy-Item $installer (Join-Path $dist "Windows-SMSBridge-Client-Setup-$version.exe") -Force
    Write-Host "  -> dist\Windows-SMSBridge-Client-Setup-$version.exe"
}

Write-Host 'Done.'
