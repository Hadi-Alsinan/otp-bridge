//! Puts the packed files (scripts/make-windows-app.js makes them) into the
//! app, and on Windows its icon, version and manifest.

use std::path::PathBuf;

fn main() {
    // The packed files: Node.js, the companion and the extension. Without
    // them (`cargo test`, `cargo check`) the app says it was built without them.
    println!("cargo:rerun-if-env-changed=OTP_BRIDGE_PAYLOAD_FILE");
    let payload = match std::env::var_os("OTP_BRIDGE_PAYLOAD_FILE") {
        Some(file) => PathBuf::from(file),
        None => {
            let empty = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("no-payload");
            std::fs::write(&empty, b"").unwrap();
            empty
        }
    };
    println!("cargo:rerun-if-changed={}", payload.display());
    println!("cargo:rustc-env=OTP_BRIDGE_PAYLOAD={}", payload.display());

    // Windows' resource compiler is only there when building on Windows.
    let for_windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if for_windows && cfg!(windows) {
        println!("cargo:rerun-if-changed=AppIcon.ico");
        println!("cargo:rerun-if-changed=app.manifest");
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("AppIcon.ico")
            .set_manifest_file("app.manifest")
            .set("FileDescription", "OTP Bridge")
            .set("ProductName", "OTP Bridge")
            .set("LegalCopyright", "© 2026 Hadi Alsinan. MIT License.")
            .set("OriginalFilename", "OTP-Bridge-windows.exe");
        resource
            .compile()
            .expect("the icon, version and manifest could not be added");
    }
}
