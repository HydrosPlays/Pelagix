use sha2::{Digest, Sha256};

/// The save reader that ships with the app: beside the exe in the installer (externalBin in
/// tauri.conf.json) and inside the exe in the portable build (src/portable_reader.rs).
const READER: &str = "binaries/pelagix-save-reader-x86_64-pc-windows-msvc.exe";

fn main() {
    // The portable exe checks the reader it unpacks against this before every run.
    println!("cargo:rerun-if-changed={READER}");
    let reader = std::fs::read(READER).unwrap_or_else(|err| panic!("{READER}: {err} (build it with npm run reader:build)"));
    let hash: String = Sha256::digest(&reader).iter().map(|b| format!("{b:02x}")).collect();
    println!("cargo:rustc-env=PELAGIX_READER_SHA256={hash}");

    // tauri-build's default Windows manifest, plus the supported Windows versions (see the file).
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("windows-app-manifest.xml"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("failed to run tauri-build");
}
