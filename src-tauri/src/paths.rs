//! Where the app keeps its files.
//!
//! A release build uses `%APPDATA%\Pelagix`, the folder the Electron build used (Electron's
//! userData for productName "Pelagix"), so save.json, backups, window.json, updates.json and the
//! sprite cache carry over as they are. The installed copy and the portable exe both use it, as
//! the Electron installer and portable did. `PELAGIX_DATA_DIR` points any build somewhere else;
//! every development and test run sets it. A debug build without it uses `dev-data` beside its
//! exe, and a test-identity build `%TEMP%\pelagix-test\data`: neither ever uses the real folder,
//! also when the setup opens a test build again after an update, without the variable.

use std::path::{Path, PathBuf};

pub const DATA_DIR_ENV: &str = "PELAGIX_DATA_DIR";

/// Where a test-identity build keeps its data when no folder is given.
pub fn test_data_dir(temp: &Path) -> PathBuf {
    temp.join("pelagix-test").join("data")
}

/// The kind of build, as far as the data folder goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuildKind {
    Release,
    Debug,
    TestIdentity,
}

impl BuildKind {
    pub fn current() -> Self {
        if crate::distribution::TEST_IDENTITY {
            BuildKind::TestIdentity
        } else if cfg!(debug_assertions) {
            BuildKind::Debug
        } else {
            BuildKind::Release
        }
    }
}

/// Resolves the data folder from the environment value, the build type and the exe's folder.
pub fn data_dir_from(env_value: Option<&str>, kind: BuildKind, roaming: Option<&Path>, exe_dir: &Path, cwd: &Path, temp: &Path) -> Result<PathBuf, String> {
    if let Some(value) = env_value.map(str::trim).filter(|v| !v.is_empty()) {
        let path = PathBuf::from(value);
        return Ok(if path.is_absolute() { path } else { cwd.join(path) });
    }
    if kind == BuildKind::TestIdentity {
        return Ok(test_data_dir(temp));
    }
    if kind == BuildKind::Debug {
        return Ok(exe_dir.join("dev-data"));
    }
    roaming.map(|r| r.join("Pelagix")).ok_or_else(|| "The application data folder could not be found.".to_string())
}

pub fn data_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let cwd = std::env::current_dir().unwrap_or_else(|_| exe_dir.clone());
    let env_value = std::env::var(DATA_DIR_ENV).ok();
    // FOLDERID_RoamingAppData, which is also what Electron's app.getPath('appData') reads.
    let roaming = dirs::config_dir();
    data_dir_from(env_value.as_deref(), BuildKind::current(), roaming.as_deref(), &exe_dir, &cwd, &std::env::temp_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_builds_use_the_electron_folder_and_the_override_wins_everywhere() {
        use BuildKind::*;
        let roaming = Path::new("C:\\Users\\u\\AppData\\Roaming");
        let exe = Path::new("C:\\app");
        let cwd = Path::new("C:\\work");
        let temp = Path::new("C:\\Users\\u\\AppData\\Local\\Temp");
        // The installed copy and the portable exe alike: nothing about where the exe is changes it.
        assert_eq!(data_dir_from(None, Release, Some(roaming), exe, cwd, temp).unwrap(), PathBuf::from("C:\\Users\\u\\AppData\\Roaming\\Pelagix"));
        assert_eq!(data_dir_from(None, Release, Some(roaming), Path::new("D:\\usb stick"), cwd, temp).unwrap(), PathBuf::from("C:\\Users\\u\\AppData\\Roaming\\Pelagix"));
        assert_eq!(data_dir_from(Some("D:\\scratch"), Release, Some(roaming), exe, cwd, temp).unwrap(), PathBuf::from("D:\\scratch"));
        assert_eq!(data_dir_from(Some("D:\\scratch"), Debug, Some(roaming), exe, cwd, temp).unwrap(), PathBuf::from("D:\\scratch"));
        assert_eq!(data_dir_from(Some("D:\\scratch"), TestIdentity, Some(roaming), exe, cwd, temp).unwrap(), PathBuf::from("D:\\scratch"));
        assert_eq!(data_dir_from(Some("rel"), Release, Some(roaming), exe, cwd, temp).unwrap(), PathBuf::from("C:\\work\\rel"));
        // Debug and test builds never fall back to the real folder.
        assert_eq!(data_dir_from(None, Debug, Some(roaming), exe, cwd, temp).unwrap(), PathBuf::from("C:\\app\\dev-data"));
        assert_eq!(data_dir_from(Some("  "), Debug, Some(roaming), exe, cwd, temp).unwrap(), PathBuf::from("C:\\app\\dev-data"));
        assert_eq!(data_dir_from(None, TestIdentity, Some(roaming), exe, cwd, temp).unwrap(), PathBuf::from("C:\\Users\\u\\AppData\\Local\\Temp\\pelagix-test\\data"));
        assert!(data_dir_from(None, Release, None, exe, cwd, temp).is_err());
    }
}
