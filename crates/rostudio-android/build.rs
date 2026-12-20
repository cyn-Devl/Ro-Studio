//! Clean-room build script for the `rostudio-android` cdylib crate.
//!
//! Tracks Android manifest and Java sources for Cargo rebuild detection and
//! links standard Android platform libraries when targeting Android.

fn main() {
    println!("cargo:rerun-if-changed=manifest.yaml");
    println!("cargo:rerun-if-changed=java/com/logosforge/studios/rostudio/RoStudioActivity.java");
    println!(
        "cargo:rerun-if-changed=java/com/logosforge/studios/rostudio/RoStudioDocumentsProvider.java"
    );
    println!(
        "cargo:rerun-if-changed=java/com/logosforge/studios/rostudio/McpForegroundService.java"
    );

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-lib=android");
        println!("cargo:rustc-link-lib=log");
    }
}
