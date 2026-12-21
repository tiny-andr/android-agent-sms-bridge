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
    [switch]$Reader,
    [string]$Notes = ''
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$dist = Join-Path $root 'dist'

if (-not $Android -and -not $Windows -and -not $Reader) { $Android = $true; $Windows = $true }
if ($Reader) { $Android = $true }

New-Item -ItemType Directory -Force -Path $dist | Out-Null
$androidApk = ''
$androidVersion = ''
$androidClientApk = ''
$androidClientVersion = ''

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
    Copy-Item -LiteralPath $apk.FullName -Destination (Join-Path $dist "SMSBridge-Server-Android-$version.apk") -Force
    $androidApk = Join-Path $dist "SMSBridge-Server-Android-$version.apk"
    $androidVersion = $version
    Write-Host "  -> dist\SMSBridge-Server-Android-$version.apk"

    Write-Host '== Android (reader) =='
    & $gradleExe @gradleArgs '-p' (Join-Path $root 'android') ':client:assembleRelease'
    if ($LASTEXITCODE -ne 0) { throw 'Android reader build failed' }

    $readerApk = Get-ChildItem (Join-Path $root 'android\client\build\outputs\apk\release\*.apk') |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    $readerVersion = (Select-String -Path (Join-Path $root 'android\client\build.gradle.kts') -Pattern 'versionName\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
    $androidClientApk = Join-Path $dist "SMSBridge-Client-Android-$readerVersion.apk"
    Copy-Item -LiteralPath $readerApk.FullName -Destination $androidClientApk -Force
    $androidClientVersion = $readerVersion
    Write-Host "  -> dist\SMSBridge-Client-Android-$readerVersion.apk"
}

if ($Windows) {
    Write-Host '== Windows =='
    & (Join-Path $root 'windows-native\scripts\build-native.ps1') -DistDir $dist -Notes $Notes -AndroidApk $androidApk -AndroidVersion $androidVersion -AndroidClientApk $androidClientApk -AndroidClientVersion $androidClientVersion
    if ($LASTEXITCODE -ne 0) { throw 'Windows build failed' }
}

Write-Host 'Done.'
