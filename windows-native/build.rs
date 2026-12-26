use std::path::PathBuf;

/// Share the release artifact identity from `release-identity.json` with Rust
/// (`core::release_identity`) and therefore with the updater's asset-name
/// validator. The PowerShell build reads the very same file for Inno/manifest.
fn embed_release_identity() {
    println!("cargo:rerun-if-changed=release-identity.json");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("release-identity.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
    let value: serde_json::Value = serde_json::from_str(&raw)
        .unwrap_or_else(|err| panic!("invalid JSON in {}: {err}", path.display()));
    let field = |name: &str| -> String {
        value
            .get(name)
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| panic!("release-identity.json is missing string field `{name}`"))
            .to_string()
    };
    let product = field("product");
    let platform = field("platform");
    let architecture = field("architecture");
    let product_ok = !product.is_empty()
        && product
            .split(['.', '-'])
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()));
    let token_ok = |value: &str| {
        !value.is_empty()
            && value
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    assert!(
        product_ok,
        "release-identity.json product must use ASCII letters/digits with single '.' or '-' separators"
    );
    assert!(token_ok(&platform), "release-identity.json platform must be lowercase ASCII letters/digits");
    assert!(
        token_ok(&architecture),
        "release-identity.json architecture must be lowercase ASCII letters/digits"
    );
    println!("cargo:rustc-env=SMSBRIDGE_RELEASE_PRODUCT={product}");
    println!("cargo:rustc-env=SMSBRIDGE_RELEASE_PLATFORM={platform}");
    println!("cargo:rustc-env=SMSBRIDGE_RELEASE_ARCHITECTURE={architecture}");
}

fn main() {
    println!("cargo:rerun-if-changed=release-identity.json");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/tray.ico");
    embed_release_identity();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        // Tray icon is loaded from the executable's own resources so the
        // installed binary never depends on the build-time source tree.
        res.set_icon_with_id("assets/tray.ico", "2");
        res.set("FileDescription", "Windows SMS Bridge");
        res.set("ProductName", "Windows SMS Bridge");
        res.set("CompanyName", "tiny-andr");
        // Windows PE version resources are numeric four-part values; the
        // user-facing Cargo version remains the single x.y.z source.
        res.set("FileVersion", &format!("{version}.0"));
        res.set("ProductVersion", &format!("{version}.0"));
        res.set("OriginalFilename", "Windows SMS Bridge.exe");
        res.set("LegalCopyright", "MIT licensed");
        res.compile().expect("embed Windows resources");
    }
}
