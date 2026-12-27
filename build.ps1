# Builds every installable artifact into dist/.
#
#   .\build.ps1              # all three
#   .\build.ps1 -Android     # both APKs (server + reader)
#   .\build.ps1 -Windows     # desktop client only
#   .\build.ps1 -Reader      # reader (查短信) APK only
#
# Artifacts (all platforms share <product>-v<version>-<platform>-<architecture>.<extension>):
#   dist\SMSBridge-Server-v<version>-android-universal.apk  phone app that serves the API
#   dist\SMSBridge-Client-v<version>-android-universal.apk  phone app that reads from it
#   dist\Windows-SMSBridge-Client-Setup-v<version>-win-x64.exe  desktop client (Inno Setup)
#
# Android product token, platform, architecture and extension come from
# android\release-identity.json (single source, shared with the updater via
# Gradle BuildConfig and with scripts\release-artifacts.ps1); each Android
# version comes from its module's versionName. The Windows identity comes from
# windows-native\release-identity.json and its version from windows-native\Cargo.toml.
#
# Building only Android also refreshes the android/androidClient entries of an
# already staged dist\latest.json (top-level Windows version/notes/asset stay
# exactly as staged); a full build writes the whole manifest.

param(
    [switch]$Android,
    [switch]$Windows,
    [switch]$Reader,
    [string]$Notes = '',
    [string]$Iscc = ''
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$dist = Join-Path $root 'dist'
. (Join-Path $root 'scripts\release-artifacts.ps1')

if (-not $Android -and -not $Windows -and -not $Reader) { $Android = $true; $Windows = $true }
if ($Reader) { $Android = $true }

New-Item -ItemType Directory -Force -Path $dist | Out-Null
$androidApk = ''
$androidVersion = ''
$androidClientApk = ''
$androidClientVersion = ''

if ($Android) {
    $identities = Get-AndroidReleaseIdentity -RepoRoot $root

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
    if (-not $apk) { throw 'Android server release APK output not found' }
    $version = Get-AndroidGradleVersionName -BuildFile (Join-Path $root 'android\app\build.gradle.kts')
    $serverLeaf = Get-AndroidArtifactFileName -Identity $identities['server'] -Version $version
    $serverAbi = Assert-AndroidApkMatchesIdentity -ApkPath $apk.FullName -Identity $identities['server']
    $serverAbiText = if ($serverAbi.Abis.Count -gt 0) { $serverAbi.Abis -join ', ' } else { 'none' }
    Write-Host "  built: $($apk.FullName) ($($apk.Length) bytes, native ABIs: $serverAbiText)"

    $androidApk = Join-Path $dist $serverLeaf
    Copy-Item -LiteralPath $apk.FullName -Destination $androidApk -Force
    if ((Get-FileHash -LiteralPath $apk.FullName -Algorithm SHA256).Hash -ne
        (Get-FileHash -LiteralPath $androidApk -Algorithm SHA256).Hash) {
        Remove-Item -LiteralPath $androidApk -Force -ErrorAction SilentlyContinue
        throw "staged APK does not match the freshly built output: $androidApk"
    }
    $androidVersion = $version
    Write-Host "  -> dist\$serverLeaf"

    # Only after the newly built, verified APK is staged: retire the legacy
    # misnamed local file of this same version. Other versions stay archival.
    $legacyServer = Join-Path $dist "SMSBridge-Server-Android-$version.apk"
    if ($legacyServer -ne $androidApk -and (Test-Path -LiteralPath $legacyServer -PathType Leaf)) {
        Remove-Item -LiteralPath $legacyServer -Force
        Write-Host "  removed superseded same-version staging artifact: dist\SMSBridge-Server-Android-$version.apk"
    }

    Write-Host '== Android (reader) =='
    & $gradleExe @gradleArgs '-p' (Join-Path $root 'android') ':client:assembleRelease'
    if ($LASTEXITCODE -ne 0) { throw 'Android reader build failed' }

    $readerApk = Get-ChildItem (Join-Path $root 'android\client\build\outputs\apk\release\*.apk') |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $readerApk) { throw 'Android reader release APK output not found' }
    $readerVersion = Get-AndroidGradleVersionName -BuildFile (Join-Path $root 'android\client\build.gradle.kts')
    $clientLeaf = Get-AndroidArtifactFileName -Identity $identities['client'] -Version $readerVersion
    $clientAbi = Assert-AndroidApkMatchesIdentity -ApkPath $readerApk.FullName -Identity $identities['client']
    $clientAbiText = if ($clientAbi.Abis.Count -gt 0) { $clientAbi.Abis -join ', ' } else { 'none' }
    Write-Host "  built: $($readerApk.FullName) ($($readerApk.Length) bytes, native ABIs: $clientAbiText)"

    $androidClientApk = Join-Path $dist $clientLeaf
    Copy-Item -LiteralPath $readerApk.FullName -Destination $androidClientApk -Force
    if ((Get-FileHash -LiteralPath $readerApk.FullName -Algorithm SHA256).Hash -ne
        (Get-FileHash -LiteralPath $androidClientApk -Algorithm SHA256).Hash) {
        Remove-Item -LiteralPath $androidClientApk -Force -ErrorAction SilentlyContinue
        throw "staged reader APK does not match the freshly built output: $androidClientApk"
    }
    $androidClientVersion = $readerVersion
    Write-Host "  -> dist\$clientLeaf"

    $legacyClient = Join-Path $dist "SMSBridge-Client-Android-$readerVersion.apk"
    if ($legacyClient -ne $androidClientApk -and (Test-Path -LiteralPath $legacyClient -PathType Leaf)) {
        Remove-Item -LiteralPath $legacyClient -Force
        Write-Host "  removed superseded same-version staging artifact: dist\SMSBridge-Client-Android-$readerVersion.apk"
    }
}

if ($Windows) {
    Write-Host '== Windows =='
    & (Join-Path $root 'windows-native\scripts\build-native.ps1') -DistDir $dist -Notes $Notes -AndroidApk $androidApk -AndroidVersion $androidVersion -AndroidClientApk $androidClientApk -AndroidClientVersion $androidClientVersion -Iscc $Iscc
    if ($LASTEXITCODE -ne 0) { throw 'Windows build failed' }
}
elseif ($Android) {
    # Android-only rebuild: refresh only the Android entries of the staged
    # manifest. build-native.ps1 verifies the staged Windows installer and its
    # sidecar against the existing top-level fields and never rewrites them.
    $stagedManifest = Join-Path $dist 'latest.json'
    if (Test-Path -LiteralPath $stagedManifest -PathType Leaf) {
        Write-Host '== Update manifest (android/androidClient entries only) =='
        & (Join-Path $root 'windows-native\scripts\build-native.ps1') -DistDir $dist -ManifestOnly -AndroidApk $androidApk -AndroidVersion $androidVersion -AndroidClientApk $androidClientApk -AndroidClientVersion $androidClientVersion
        if ($LASTEXITCODE -ne 0) { throw 'Android manifest refresh failed' }
    }
    else {
        Write-Host 'No staged dist\latest.json yet; run a full build (or -Windows) to generate the manifest.'
    }
}

Write-Host 'Done.'
