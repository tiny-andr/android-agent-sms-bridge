fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("FileDescription", "Windows SMS Bridge");
        res.set("ProductName", "Windows SMS Bridge");
        res.set("FileVersion", &format!("{version}.0"));
        res.set("ProductVersion", &version);
        res.set("OriginalFilename", "Windows SMS Bridge.exe");
        res.set("LegalCopyright", "MIT licensed");
        res.compile().expect("embed Windows resources");
    }
}
