//! Single source for the Windows release artifact identity.
//!
//! `release-identity.json` is the only place the product token, platform and
//! architecture are written down. `build.rs` exposes those values to Rust, and
//! `scripts/build-native.ps1` reads the same file for the Inno output name and
//! the update manifest. Version stays owned by `Cargo.toml`.
//!
//! Windows installer names follow the fixed skill rule:
//! `<product>-v<major>.<minor>.<patch>-<platform>-<architecture>.exe`.
//! The filename-only `v` is added here; manifest `version` and PE metadata keep
//! the plain numeric version.

pub const PRODUCT: &str = env!("SMSBRIDGE_RELEASE_PRODUCT");
pub const PLATFORM: &str = env!("SMSBRIDGE_RELEASE_PLATFORM");
pub const ARCHITECTURE: &str = env!("SMSBRIDGE_RELEASE_ARCHITECTURE");

/// Installer base name without `.exe`, e.g.
/// `Windows-SMSBridge-Client-Setup-v2.2.6-win-x64`.
pub fn installer_stem(version: &str) -> String {
    format!("{PRODUCT}-v{version}-{PLATFORM}-{ARCHITECTURE}")
}

/// Canonical Windows installer filename for an already validated numeric
/// version, e.g. `Windows-SMSBridge-Client-Setup-v2.2.6-win-x64.exe`.
pub fn installer_asset_name(version: &str) -> String {
    format!("{}.exe", installer_stem(version))
}

/// Three non-empty ASCII numeric groups, each fitting in `u64`; no `v`, signs,
/// whitespace, prerelease or build suffix. The filename always has all three
/// major/minor/patch components even though the manifest version parser is
/// deliberately a little more permissive for comparisons.
fn is_filename_version(version: &str) -> bool {
    let mut groups = 0usize;
    for part in version.split('.') {
        if part.is_empty()
            || !part.bytes().all(|b| b.is_ascii_digit())
            || part.parse::<u64>().is_err()
        {
            return false;
        }
        groups += 1;
    }
    groups == 3
}

/// True only for the exact canonical filename derived from this build's
/// identity and a three-part numeric version. Missing `v`, a different
/// platform/architecture, extra decoration or anything outside a plain ASCII
/// filename is rejected.
pub fn is_canonical_installer_asset_name(name: &str) -> bool {
    let prefix = format!("{PRODUCT}-v");
    let suffix = format!("-{PLATFORM}-{ARCHITECTURE}.exe");
    let Some(version) = name.strip_prefix(&prefix).and_then(|rest| rest.strip_suffix(&suffix)) else {
        return false;
    };
    is_filename_version(version) && installer_asset_name(version) == name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_name_is_derived_from_the_shared_identity() {
        assert_eq!(PRODUCT, "Windows-SMSBridge-Client-Setup");
        assert_eq!(PLATFORM, "win");
        assert_eq!(ARCHITECTURE, "x64");
        assert_eq!(
            installer_asset_name("2.2.6"),
            "Windows-SMSBridge-Client-Setup-v2.2.6-win-x64.exe"
        );
        assert_eq!(
            installer_stem("0.0.3"),
            "Windows-SMSBridge-Client-Setup-v0.0.3-win-x64"
        );
    }

    #[test]
    fn canonical_validator_requires_the_exact_fixed_schema() {
        for good in [
            "Windows-SMSBridge-Client-Setup-v2.1.0-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.2.6-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v10.0.1-win-x64.exe",
        ] {
            assert!(is_canonical_installer_asset_name(good), "{good}");
        }
        for bad in [
            "Windows-SMSBridge-Client-Setup-v2.1.0-win-x64.EXE",
            "Windows-SMSBridge-Client-Setup-v2.1.0-win-x64.exe.part",
            "Windows-SMSBridge-Client-Setup-v2.1.0-win-arm64.exe",
            "Windows-SMSBridge-Client-Setup-v2.1.0-linux-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.1.0-win64.exe",
            "Windows-SMSBridge-Client-Setup-v2.1.0-win-x86.exe",
            "Windows-SMSBridge-Client-Setup-v2.1.0-win-x64-Setup.exe",
            "windows-smsbridge-client-setup-v2.1.0-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.1-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.1.0.0-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.1.0-beta-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-vv2.1.0-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2..0-win-x64.exe",
            "Windows-SMSBridge-Client-Setup-v2.1.0-win-x64 extra.exe",
            "Windows-SMSBridge-Client-Setup-v2.1.0-win-x64.exe:ads",
            "Windows-SMSBridge-Client-Setup-v2.1.0-win-x64.exe\\..\\evil.exe",
            // Canonical Android release names share the skeleton but not this
            // Windows identity, extension or platform/architecture labels.
            "SMSBridge-Server-v2.2.6-android-universal.apk",
            "SMSBridge-Client-v2.2.6-android-universal.apk",
            "SMSBridge-Server-Android-2.2.6.apk",
        ] {
            assert!(!is_canonical_installer_asset_name(bad), "{bad:?}");
        }
    }
}
