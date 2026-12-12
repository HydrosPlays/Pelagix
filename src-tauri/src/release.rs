//! Checks of what the release is made of: the installer settings in tauri.conf.json, the Electron
//! uninstall key the installer hook looks for, the updater's public key, and the files
//! `npm run dist` wrote (dist/latest.json and the setup exe it signs), verified with the library
//! the updater itself uses.

use base64::Engine;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn tauri_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn config() -> Value {
    read_json(&tauri_dir().join("tauri.conf.json"))
}

fn package_version() -> String {
    read_json(&tauri_dir().join("..").join("package.json"))["version"].as_str().unwrap().to_string()
}

fn decode_base64_text(text: &str) -> String {
    String::from_utf8(base64::engine::general_purpose::STANDARD.decode(text.trim()).unwrap()).unwrap()
}

#[test]
fn the_installer_is_per_user_in_the_apps_languages_with_the_hook() {
    let config = config();
    assert_eq!(config["version"], "../package.json", "the version is package.json's, and only there");
    let bundle = &config["bundle"];
    assert_eq!(bundle["targets"], serde_json::json!(["nsis"]));
    assert_eq!(bundle["createUpdaterArtifacts"], true);
    let windows = &bundle["windows"];
    // Downloaded on the user's machine only when WebView2 is missing; nothing at build time.
    assert_eq!(windows["webviewInstallMode"]["type"], "downloadBootstrapper");
    let nsis = &windows["nsis"];
    assert_eq!(nsis["installMode"], "currentUser");
    assert_eq!(nsis["displayLanguageSelector"], true);
    let languages: Vec<&str> = nsis["languages"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    assert_eq!(languages, vec!["English", "Japanese", "French", "Italian", "German", "Spanish", "Korean", "SimpChinese", "TradChinese"]);
    assert!(tauri_dir().join(nsis["installerHooks"].as_str().unwrap()).is_file());
    assert!(tauri_dir().join(nsis["installerIcon"].as_str().unwrap()).is_file());
    assert_eq!(bundle["externalBin"], serde_json::json!(["binaries/pelagix-save-reader"]));
}

#[test]
fn the_hook_looks_for_the_uninstall_key_electron_builder_wrote_for_pelagix() {
    // app-builder-lib out/targets/nsis/NsisTarget.js: UUID.v5(appId, ELECTRON_BUILDER_NS_UUID).
    let namespace = uuid::Uuid::parse_str("50e065bc-3134-11e6-9bab-38c9862bdaf3").unwrap();
    let guid = uuid::Uuid::new_v5(&namespace, b"com.pelagix.app").to_string();
    assert_eq!(guid, "00399ba2-579d-5754-a9bc-eeb6d37e4983");
    let hooks = std::fs::read_to_string(tauri_dir().join("nsis").join("installer-hooks.nsh")).unwrap();
    assert!(hooks.contains(&format!("!define PELAGIX_ELECTRON_GUID \"{guid}\"")));
    assert!(hooks.contains(r#"!define PELAGIX_ELECTRON_DATA "$APPDATA\Pelagix""#));
    assert!(hooks.contains(r#"!define PELAGIX_ELECTRON_UPDATER_CACHE "$LOCALAPPDATA\pelagix-updater""#));
    // The data folder is copied and put back, never removed; only the updater cache is.
    let removals: Vec<&str> = hooks.lines().map(str::trim).filter(|l| l.starts_with("RMDir") || l.starts_with("Delete ")).collect();
    assert_eq!(
        removals,
        vec![
            r#"RMDir /r "${PELAGIX_ELECTRON_UPDATER_CACHE}""#,
            // On uninstall: the portable exe's unpacked reader, then the folder only if it is empty.
            r#"RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}\save-reader""#,
            r#"RMDir "$LOCALAPPDATA\${PRODUCTNAME}""#,
        ]
    );
    // Silent, the per-user install, app data kept whatever the build says, shortcuts removed.
    let runs: Vec<&str> = hooks.lines().map(str::trim).filter(|l| l.starts_with("ExecWait")).collect();
    assert_eq!(runs, vec![r#"ExecWait '"$1" /S /currentuser --updated _?=$PelagixOldDir' $2"#]);
}

#[test]
fn the_test_hooks_replace_every_real_location() {
    let hooks = std::fs::read_to_string(tauri_dir().join("nsis").join("installer-hooks.test.nsh")).unwrap();
    for name in ["PELAGIX_ELECTRON_GUID", "PELAGIX_ELECTRON_DATA", "PELAGIX_ELECTRON_UPDATER_CACHE"] {
        let line = hooks.lines().find(|l| l.starts_with(&format!("!define {name} "))).unwrap_or_else(|| panic!("{name}"));
        assert!(!line.contains("00399ba2") && !line.contains("$APPDATA") && !line.contains("$LOCALAPPDATA"), "{line}");
    }
    let overlay = read_json(&tauri_dir().join("tauri.test.conf.json"));
    assert_eq!(overlay["bundle"]["windows"]["nsis"]["installerHooks"], "nsis/installer-hooks.test.nsh");
}

#[test]
fn the_updater_key_is_a_minisign_public_key() {
    let pubkey = config()["plugins"]["updater"]["pubkey"].as_str().unwrap().to_string();
    let text = decode_base64_text(&pubkey);
    assert!(text.starts_with("untrusted comment: minisign public key"));
    minisign_verify::PublicKey::decode(&text).unwrap();
}

/// What `npm run dist` writes, when it has been run: the signature in latest.json must verify the
/// setup exe next to it against the public key the installed app carries, and name its version.
#[test]
fn latest_json_signs_the_setup_it_points_at() {
    let dist = tauri_dir().join("..").join("dist");
    let manifest_path = dist.join("latest.json");
    if !manifest_path.is_file() {
        eprintln!("skipped: {} is not there (npm run dist writes it)", manifest_path.display());
        return;
    }
    let manifest = read_json(&manifest_path);
    let version = manifest["version"].as_str().unwrap().to_string();
    assert_eq!(version, package_version(), "dist/ is from another version: run npm run dist again");
    assert!(manifest["pub_date"].as_str().is_some_and(|d| d.ends_with('Z')));
    let setup_name = format!("Pelagix-{version}-setup.exe");
    let setup: PathBuf = dist.join(&setup_name);
    let bytes = std::fs::read(&setup).unwrap();
    let pubkey = minisign_verify::PublicKey::decode(&decode_base64_text(config()["plugins"]["updater"]["pubkey"].as_str().unwrap())).unwrap();
    let platforms = manifest["platforms"].as_object().unwrap();
    assert_eq!(platforms.keys().collect::<Vec<_>>(), vec!["windows-x86_64", "windows-x86_64-nsis"]);
    for (target, platform) in platforms {
        assert_eq!(platform["url"], format!("https://github.com/HydrosPlays/Pelagix/releases/download/v{version}/{setup_name}"), "{target}");
        let signature = minisign_verify::Signature::decode(&decode_base64_text(platform["signature"].as_str().unwrap())).unwrap();
        pubkey.verify(&bytes, &signature, false).unwrap_or_else(|e| panic!("{target}: {e}"));
        assert!(signature.trusted_comment().split('\t').any(|field| field == format!("version:{version}")), "{}", signature.trusted_comment());
        // A different file does not pass.
        let mut other = bytes.clone();
        other[1000] ^= 1;
        assert!(pubkey.verify(&other, &signature, false).is_err());
    }
}
