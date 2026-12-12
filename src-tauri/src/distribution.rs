//! What kind of build this is: the installed copy, the single-file portable copy (the `portable`
//! feature), or a build for the release tests (the `test-identity` feature, with the identity of
//! tauri.test.conf.json). Decided at compile time, apart from where the exe was installed.

/// The identifier of the real app, as Electron's AppUserModelID and appId had it.
pub const RELEASE_IDENTIFIER: &str = "com.pelagix.app";
pub const PORTABLE: bool = cfg!(feature = "portable");
pub const TEST_IDENTITY: bool = cfg!(feature = "test-identity");

/// A test build must never carry the real identity, and a build with another identity must be a
/// test build: only a test build keeps away from the real data folder when no folder is given
/// (paths.rs). Either mismatch means a build was made the wrong way, so the app does not start.
pub fn check_identity(identifier: &str, test_identity: bool) -> Result<(), String> {
    match (identifier == RELEASE_IDENTIFIER, test_identity) {
        (true, false) | (false, true) => Ok(()),
        (true, true) => Err(format!("this test build carries the real identity {identifier}; build it with tauri.test.conf.json")),
        (false, false) => Err(format!("this build has the identity {identifier}, which only a build with the test-identity feature may have")),
    }
}

/// What a test drive asks of a test build on its command line. The setup passes a running copy's
/// arguments on to the copy it opens after an update (/ARGS), so these survive the restart that
/// environment variables do not (the setup opens the app through Explorer).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TestArgs {
    /// --test-offscreen: as PELAGIX_TEST_OFFSCREEN=1.
    pub offscreen: bool,
    /// --test-cdp-port=<port>: WebView2's DevTools protocol on 127.0.0.1:<port>.
    pub cdp_port: Option<u16>,
}

pub fn read_test_args<I: IntoIterator<Item = String>>(args: I) -> TestArgs {
    let mut out = TestArgs::default();
    for arg in args {
        if arg == "--test-offscreen" {
            out.offscreen = true;
        } else if let Some(port) = arg.strip_prefix("--test-cdp-port=") {
            out.cdp_port = port.parse().ok().filter(|p| *p >= 1024);
        }
    }
    out
}

/// The test arguments of this run; none at all outside a test build.
pub fn test_args() -> TestArgs {
    if TEST_IDENTITY {
        read_test_args(std::env::args().skip(1))
    } else {
        TestArgs::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_matching_identities_start() {
        assert!(check_identity(RELEASE_IDENTIFIER, false).is_ok());
        assert!(check_identity("com.pelagix.releasetest", true).is_ok());
        assert!(check_identity(RELEASE_IDENTIFIER, true).is_err());
        assert!(check_identity("com.pelagix.releasetest", false).is_err());
    }

    #[test]
    fn the_shipped_config_has_the_real_identity_and_the_test_overlay_another() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |name: &str| serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap();
        assert_eq!(read("tauri.conf.json")["identifier"], RELEASE_IDENTIFIER);
        let test = read("tauri.test.conf.json");
        assert!(check_identity(test["identifier"].as_str().unwrap(), true).is_ok());
    }

    #[test]
    fn reads_the_test_arguments_and_ignores_the_rest() {
        let args = |list: &[&str]| read_test_args(list.iter().map(|s| s.to_string()));
        assert_eq!(args(&[]), TestArgs::default());
        assert_eq!(args(&["--test-offscreen", "--test-cdp-port=9333", "x"]), TestArgs { offscreen: true, cdp_port: Some(9333) });
        assert_eq!(args(&["--test-cdp-port=80"]).cdp_port, None);
        assert_eq!(args(&["--test-cdp-port=abc"]).cdp_port, None);
    }
}
