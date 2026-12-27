#requires -Version 7
# Shared Android release-artifact identity and naming helpers.
#
# android/release-identity.json is the single source for both Android apps'
# release identity (product token, platform, architecture, extension and the
# latest.json entry key). The updater Gradle module embeds the same file into
# Kotlin BuildConfig; root build.ps1 uses these helpers to stage the APKs and
# windows-native/scripts/build-native.ps1 uses them to write latest.json.
#
# Canonical name: <product>-v<version>-<platform>-<architecture>.<extension>
# e.g. SMSBridge-Server-v2.2.6-android-universal.apk
# The filename-only `v` is added here; manifest `version` stays plain x.y.z.

function Get-AndroidReleaseIdentity {
    [CmdletBinding()]
    param([Parameter(Mandatory)][string]$RepoRoot)

    $identityFile = Join-Path $RepoRoot 'android\release-identity.json'
    if (-not (Test-Path -LiteralPath $identityFile -PathType Leaf)) {
        throw "Android release identity file missing: $identityFile"
    }
    try {
        $raw = Get-Content -LiteralPath $identityFile -Raw | ConvertFrom-Json
    } catch {
        throw "cannot parse ${identityFile}: $($_.Exception.Message)"
    }

    # The manifest entry keys and role -> app mapping are part of the updater
    # contract; the identity file may not rename them.
    $expectedEntryKeys = @{ server = 'android'; client = 'androidClient' }
    $allowedArchitectures = @('arm64', 'armv7', 'x64', 'x86', 'universal')
    $result = @{}
    foreach ($role in @('server', 'client')) {
        $roleProperty = $raw.PSObject.Properties[$role]
        if (-not $roleProperty -or $null -eq $roleProperty.Value) {
            throw "release-identity.json is missing the '$role' section: $identityFile"
        }
        $section = $roleProperty.Value
        $entryKey = [string]$section.entryKey
        $product = [string]$section.product
        $platform = [string]$section.platform
        $architecture = [string]$section.architecture
        $extension = [string]$section.extension

        if ($entryKey -cne $expectedEntryKeys[$role]) {
            throw "release-identity.json $role.entryKey must be '$($expectedEntryKeys[$role])' (got '$entryKey')"
        }
        if ($product -cnotmatch '^[A-Za-z0-9]+(?:[.-][A-Za-z0-9]+)*$') {
            throw "release-identity.json $role.product '$product' must use ASCII letters/digits with single '.' or '-' separators (no spaces/underscores)"
        }
        if ($platform -cne 'android') {
            throw "release-identity.json $role.platform must be the lowercase label 'android' (got '$platform')"
        }
        if (-not ($allowedArchitectures -ccontains $architecture)) {
            throw "release-identity.json $role.architecture '$architecture' is not an Android architecture label ($($allowedArchitectures -join ', '))"
        }
        if ($extension -cne 'apk') {
            throw "release-identity.json $role.extension must be 'apk' (got '$extension')"
        }
        $result[$role] = [pscustomobject]@{
            Role         = $role
            EntryKey     = $entryKey
            Product      = $product
            Platform     = $platform
            Architecture = $architecture
            Extension    = $extension
            IdentityFile = $identityFile
        }
    }
    return $result
}

function ConvertTo-AndroidReleaseVersion {
    [CmdletBinding()]
    param([AllowEmptyString()][AllowNull()][string]$Version)

    $text = if ($null -eq $Version) { '' } else { $Version.Trim() }
    if ($text -cnotmatch '^v?(\d+\.\d+\.\d+)$') {
        throw "Android release version '$Version' must be plain numeric x.y.z"
    }
    return $Matches[1]
}

function Get-AndroidGradleVersionName {
    [CmdletBinding()]
    param([Parameter(Mandatory)][string]$BuildFile)

    if (-not (Test-Path -LiteralPath $BuildFile -PathType Leaf)) {
        throw "Android Gradle build file missing: $BuildFile"
    }
    $match = Select-String -LiteralPath $BuildFile -Pattern 'versionName\s*=\s*"([^"]+)"' | Select-Object -First 1
    if (-not $match) { throw "cannot read versionName from $BuildFile" }
    return (ConvertTo-AndroidReleaseVersion -Version $match.Matches[0].Groups[1].Value)
}

function Get-AndroidArtifactFileName {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]$Identity,
        [Parameter(Mandatory)][AllowEmptyString()][string]$Version
    )

    $ver = ConvertTo-AndroidReleaseVersion -Version $Version
    return "$($Identity.Product)-v$ver-$($Identity.Platform)-$($Identity.Architecture).$($Identity.Extension)"
}

# Verify that the APK bytes agree with the architecture label before staging.
# universal is only valid when the APK carries no native ABI libraries at all
# or more than one ABI; a single-ABI package must use its mapped label instead.
# Returns the measured ABI list (empty for a pure Java/Kotlin APK).
function Assert-AndroidApkMatchesIdentity {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)][string]$ApkPath,
        [Parameter(Mandatory)]$Identity
    )

    if (-not (Test-Path -LiteralPath $ApkPath -PathType Leaf)) {
        throw "missing Android APK: $ApkPath"
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem -ErrorAction SilentlyContinue
    $resolved = (Resolve-Path -LiteralPath $ApkPath).Path
    $zip = [System.IO.Compression.ZipFile]::OpenRead($resolved)
    try {
        $abis = @()
        foreach ($entry in $zip.Entries) {
            if ($entry.FullName -match '^lib/([^/]+)/') {
                $abi = $Matches[1]
                if ($abis -notcontains $abi) { $abis += $abi }
            }
        }
    } finally {
        $zip.Dispose()
    }

    $architecture = [string]$Identity.Architecture
    if ($architecture -ceq 'universal') {
        if ($abis.Count -eq 1) {
            throw "$([System.IO.Path]::GetFileName($ApkPath)) contains exactly one native ABI ($($abis[0])); it cannot be labelled 'universal'"
        }
    } else {
        $expectedAbi = switch -CaseSensitive ($architecture) {
            'arm64' { 'arm64-v8a' }
            'armv7' { 'armeabi-v7a' }
            'x64' { 'x86_64' }
            'x86' { 'x86' }
            default { throw "unsupported Android architecture label '$architecture'" }
        }
        if ($abis.Count -ne 1 -or $abis[0] -cne $expectedAbi) {
            throw "$([System.IO.Path]::GetFileName($ApkPath)) native ABIs [$($abis -join ', ')] do not match architecture label '$architecture' (expected only $expectedAbi)"
        }
    }
    return [pscustomobject]@{
        Architecture = $architecture
        Abis         = @($abis)
    }
}

# Build one latest.json Android entry (ordered) for the release being staged.
# [ApkPath] must already carry the canonical name derived from [Role],
# [ApkVersion] (or, when omitted, the version embedded in that name) and the
# shared identity. Legacy names such as SMSBridge-Server-Android-2.2.5.apk are
# rejected instead of being republished. The URL points at the release tag
# [ReleaseVersion] (the Windows version currently being published); the entry's
# own `version` is the Android version and may lag behind that tag.
function New-AndroidManifestEntry {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)][string]$RepoRoot,
        [Parameter(Mandatory)][ValidateSet('server', 'client')][string]$Role,
        [Parameter(Mandatory)][string]$ApkPath,
        [AllowEmptyString()][string]$ApkVersion = '',
        [Parameter(Mandatory)][string]$ReleaseVersion,
        [AllowEmptyString()][string]$Notes = ''
    )

    $releaseTagVersion = ConvertTo-AndroidReleaseVersion -Version $ReleaseVersion
    $identities = Get-AndroidReleaseIdentity -RepoRoot $RepoRoot
    $identity = $identities[$Role]
    if (-not (Test-Path -LiteralPath $ApkPath -PathType Leaf)) {
        throw "missing Android APK: $ApkPath"
    }
    $apkItem = Get-Item -LiteralPath $ApkPath
    $requestedVersion = if ($null -eq $ApkVersion) { '' } else { $ApkVersion.Trim() }
    if (-not $requestedVersion) {
        $pattern = '^' + [regex]::Escape("$($identity.Product)-v") + '(.+)' +
            [regex]::Escape("-$($identity.Platform)-$($identity.Architecture).$($identity.Extension)") + '$'
        if ($apkItem.Name -match $pattern) {
            $requestedVersion = $Matches[1]
        } else {
            throw "missing version for Android APK: $($apkItem.Name)"
        }
    }
    $ver = ConvertTo-AndroidReleaseVersion -Version $requestedVersion
    $expectedLeaf = Get-AndroidArtifactFileName -Identity $identity -Version $ver
    if ($apkItem.Name -cne $expectedLeaf) {
        throw "Android APK name '$($apkItem.Name)' is not canonical; expected '$expectedLeaf'. Rebuild and stage with build.ps1 -Android; legacy names are not publishable."
    }

    # Measure the final staged bytes once; name, size, digest and URL all come
    # from this item and the shared identity.
    $apkSha = (Get-FileHash -LiteralPath $apkItem.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $entry = [ordered]@{
        version = $ver
        notes   = $Notes
        name    = $expectedLeaf
        size    = $apkItem.Length
        sha256  = $apkSha
        url     = "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v$releaseTagVersion/$expectedLeaf"
    }
    return $entry
}
