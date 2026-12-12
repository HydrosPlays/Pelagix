//! The Tauri updater (tauri-plugin-updater) behind mode `auto`: reads latest.json, downloads the
//! setup exe it names, verifies it against the public key in tauri.conf.json, and starts it.
//!
//! latest.json is fetched with the app's own HTTP client (releases.rs: Windows' TLS, a time limit,
//! a size cap, the same few headers as every other request) and handed to the plugin, which
//! picks this platform's entry, compares the versions and requires the signature to name the
//! announced version (`restore_update`). The download and the signature check are the plugin's.
//! The setup runs passive with /UPDATE and /R: a progress bar, no questions, the same folder,
//! and the app opens again with the arguments it had.
//!
//! The plugin writes the setup to `%TEMP%\<productName>-<version>-updater-<random>\` and leaves it
//! there (it has to exist while the setup runs); `remove_old_setups` clears those folders later.

use super::manifest::{classify_updater_error, manifest_headers, read_manifest_response};
use super::model::UpdateErrorKind;
use super::releases::{user_agent, HttpGet};
use super::service::{CheckManifest, DownloadFn, InstallFn, ManifestCheck, ManifestUpdate, ProgressSink};
use futures_util::FutureExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tauri::http::header::{HeaderValue, USER_AGENT};
use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};

/// A connection that does not open, or a download that stalls, ends in an error the user sees
/// instead of a progress bar that never moves.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// One request for latest.json at `url`, answered as a `ManifestCheck`.
pub fn manifest_checker(app: AppHandle, get: HttpGet, url: String, app_version: String) -> CheckManifest {
    Arc::new(move || {
        let (app, get, url, app_version) = (app.clone(), get.clone(), url.clone(), app_version.clone());
        async move {
            let Ok(response) = get(url, manifest_headers(&app_version)).await else { return ManifestCheck::Failed(UpdateErrorKind::Offline) };
            let json = match read_manifest_response(response.status, response.body.as_deref()) {
                Ok(json) => json,
                Err(kind) => return ManifestCheck::Failed(kind),
            };
            let updater = match app.updater_builder().configure_client(|client| client.connect_timeout(CONNECT_TIMEOUT).read_timeout(READ_TIMEOUT)).build() {
                Ok(updater) => updater,
                Err(err) => {
                    log::error!("updater: {err}");
                    return ManifestCheck::Failed(classify_updater_error(&err));
                }
            };
            match updater.restore_update(json) {
                Ok(None) => ManifestCheck::UpToDate,
                Ok(Some(mut update)) => {
                    // The plugin calls itself "tauri-plugin-updater/<version>"; every request of this app says only "Pelagix/<version>".
                    if let Ok(agent) = HeaderValue::from_str(&user_agent(&app_version)) {
                        update.headers.insert(USER_AGENT, agent);
                    }
                    ManifestCheck::Newer(ManifestUpdate { version: update.version.clone(), notes: update.body.clone(), download: downloader(update) })
                }
                Err(err) => {
                    log::error!("updater: {err}");
                    ManifestCheck::Failed(classify_updater_error(&err))
                }
            }
        }
        .boxed()
    })
}

fn downloader(update: Update) -> DownloadFn {
    let update = Arc::new(update);
    Arc::new(move |mut sink: ProgressSink| {
        let update = Arc::clone(&update);
        async move {
            // Verified against the public key before it is handed back.
            let bytes = update.download(|piece, total| sink(piece as u64, total), || {}).await.map_err(|err| {
                log::error!("updater: {err}");
                classify_updater_error(&err)
            })?;
            let bytes = Arc::new(bytes);
            let start: InstallFn = Arc::new(move || {
                // Verifies once more, writes the setup to a temporary folder, starts it and ends
                // the app; it only returns when Windows would not start it.
                update.install(bytes.as_slice()).map_err(|err| {
                    log::error!("updater: {err}");
                    classify_updater_error(&err)
                })
            });
            Ok(start)
        }
        .boxed()
    })
}

/// Removes the folders in `temp` that the plugin left the setup of an earlier update in:
/// `<product>-<version>-updater-<random>`. Nothing else, and a setup still running keeps its file.
/// Returns how many folders went.
pub fn remove_old_setups(temp: &Path, product: &str) -> usize {
    let Ok(entries) = std::fs::read_dir(temp) else { return 0 };
    let prefix = format!("{product}-");
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(&prefix) else { continue };
        let Some((version, random)) = rest.split_once("-updater-") else { continue };
        let ours = super::version::parse_version(version).is_some() && !random.is_empty() && random.chars().all(|c| c.is_ascii_alphanumeric());
        if ours && entry.file_type().is_ok_and(|t| t.is_dir()) && std::fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// The folder where the Electron versions' updater (electron-updater) kept the setup it downloaded:
/// PELAGIX_ELECTRON_UPDATER_CACHE of nsis/installer-hooks.nsh, or of installer-hooks.test.nsh for
/// the test identity. A 0.x copy that updates to this version runs the new setup from that folder,
/// so the installer hook removes all of it but the running setup; the app removes the rest.
pub fn electron_updater_cache(local_data: &Path, temp: &Path, test_identity: bool) -> std::path::PathBuf {
    if test_identity {
        temp.join("pelagix-test").join("pelagix-updater")
    } else {
        local_data.join("pelagix-updater")
    }
}

/// Removes electron-updater's folder (see `electron_updater_cache`), if it is there. Returns
/// whether it was there and is gone.
pub fn remove_electron_updater_cache(dir: &Path) -> bool {
    dir.is_dir() && std::fs::remove_dir_all(dir).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_the_setup_folders_the_updater_left() {
        let temp = tempfile::tempdir().unwrap();
        let make = |name: &str| {
            std::fs::create_dir_all(temp.path().join(name)).unwrap();
            std::fs::write(temp.path().join(name).join("setup.exe"), b"x").unwrap();
        };
        make("Pelagix-1.0.1-updater-nWDcTI");
        make("Pelagix-1.1.0-beta.1-updater-Ab12");
        make("Pelagix Test-1.0.1-updater-nWDcTI");
        make("Pelagix-notes-updater-x");
        make("Pelagix-1.0.1-updater-");
        make("Other-1.0.1-updater-abc");
        std::fs::write(temp.path().join("Pelagix-1.0.2-updater-file"), b"a file").unwrap();
        assert_eq!(remove_old_setups(temp.path(), "Pelagix"), 2);
        let mut left: Vec<String> = std::fs::read_dir(temp.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, vec!["Other-1.0.1-updater-abc", "Pelagix Test-1.0.1-updater-nWDcTI", "Pelagix-1.0.1-updater-", "Pelagix-1.0.2-updater-file", "Pelagix-notes-updater-x"]);
        assert_eq!(remove_old_setups(temp.path(), "Pelagix Test"), 1);
    }

    #[test]
    fn the_electron_updater_cache_is_the_folder_the_installer_hook_names() {
        let local = Path::new(r"C:\Users\me\AppData\Local");
        let temp = Path::new(r"C:\Users\me\AppData\Local\Temp");
        assert_eq!(electron_updater_cache(local, temp, false), Path::new(r"C:\Users\me\AppData\Local\pelagix-updater"));
        assert_eq!(electron_updater_cache(local, temp, true), Path::new(r"C:\Users\me\AppData\Local\Temp\pelagix-test\pelagix-updater"));
        let hooks = include_str!("../../nsis/installer-hooks.nsh");
        assert!(hooks.contains(r#"!define PELAGIX_ELECTRON_UPDATER_CACHE "$LOCALAPPDATA\pelagix-updater""#));
        let test_hooks = include_str!("../../nsis/installer-hooks.test.nsh");
        assert!(test_hooks.contains(r#"!define PELAGIX_ELECTRON_UPDATER_CACHE "$TEMP\pelagix-test\pelagix-updater""#));
    }

    #[test]
    fn removes_what_is_left_of_the_electron_updater_cache() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("pelagix-updater");
        std::fs::create_dir_all(cache.join("pending")).unwrap();
        std::fs::write(cache.join("pending").join("Pelagix-1.0.0-setup.exe"), b"x").unwrap();
        assert!(remove_electron_updater_cache(&cache));
        assert!(!cache.exists());
        assert!(!remove_electron_updater_cache(&cache));
        assert!(temp.path().exists());
    }
}
