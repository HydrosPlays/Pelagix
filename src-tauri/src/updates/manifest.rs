//! The signed update manifest, latest.json: where a build may read it from, what an answer to
//! that request means, and how the Tauri updater's failures map onto the kinds the page tells
//! apart. installer.rs connects this to tauri-plugin-updater.
//!
//! latest.json is a release asset (`npm run dist` writes it), so the stable address below always
//! leads to the one of the newest published, non-prerelease release.

use super::model::UpdateErrorKind;
use super::releases::user_agent;
use serde_json::Value;

pub const MANIFEST_URL: &str = "https://github.com/HydrosPlays/Pelagix/releases/latest/download/latest.json";
/// latest.json is well under a kilobyte.
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
/// The only host a test-identity build may use instead: the release test's own server.
pub const TEST_HOST: &str = "127.0.0.1";

/// The address of latest.json from the updater's configuration (`plugins > updater` in
/// tauri.conf.json), or None when this build must not update itself with that configuration.
///
/// A release build accepts exactly `MANIFEST_URL`, with a public key and none of the plugin's
/// "dangerous" switches. A test-identity build accepts instead one address on 127.0.0.1, so that
/// a test can serve its own updates; tauri.test.conf.json sets it, and nothing else may.
pub fn manifest_url(config: &Value, test_identity: bool) -> Option<String> {
    let config = config.as_object()?;
    let pubkey = config.get("pubkey")?.as_str()?;
    if pubkey.trim().is_empty() {
        return None;
    }
    let endpoints = config.get("endpoints")?.as_array()?;
    let [endpoint] = endpoints.as_slice() else { return None };
    let endpoint = endpoint.as_str()?;
    let flag = |name: &str| config.get(name).and_then(Value::as_bool).unwrap_or(false);
    if flag("dangerousAcceptInvalidCerts") || flag("dangerousAcceptInvalidHostnames") || flag("allowDowngrades") {
        return None;
    }
    if !test_identity {
        return (endpoint == MANIFEST_URL && !flag("dangerousInsecureTransportProtocol")).then(|| endpoint.to_string());
    }
    let url = url::Url::parse(endpoint).ok()?;
    (url.scheme() == "http" && url.host_str() == Some(TEST_HOST) && url.port().is_some()).then(|| endpoint.to_string())
}

/// What the request for latest.json sends: who asks, in a fixed language, and nothing else.
pub fn manifest_headers(app_version: &str) -> Vec<(&'static str, String)> {
    vec![("Accept", "application/json".to_string()), ("Accept-Language", "en".to_string()), ("User-Agent", user_agent(app_version))]
}

/// The parsed latest.json from an answer to its request, or what kind of failure the answer is.
/// `body` is None when the answer was larger than the request reads.
pub fn read_manifest_response(status: u16, body: Option<&[u8]>) -> Result<Value, UpdateErrorKind> {
    match status {
        200 => {}
        // No release yet, or the newest one has no latest.json (still being uploaded, or forgotten).
        404 => return Err(UpdateErrorKind::NotReady),
        403 | 429 => return Err(UpdateErrorKind::RateLimited),
        // GitHub having a bad moment looks the same from here as no connection: try again later.
        s if s >= 500 => return Err(UpdateErrorKind::Offline),
        _ => return Err(UpdateErrorKind::Unknown),
    }
    let body = body.filter(|b| b.len() <= MAX_MANIFEST_BYTES).ok_or(UpdateErrorKind::NotReady)?;
    let json: Value = serde_json::from_slice(body).map_err(|_| UpdateErrorKind::NotReady)?;
    if json.is_object() {
        Ok(json)
    } else {
        Err(UpdateErrorKind::NotReady)
    }
}

/// The status in tauri-plugin-updater's "Download request failed with status: 404 Not Found".
fn status_in(message: &str) -> Option<u16> {
    let rest = message.split("status:").nth(1)?;
    rest.trim_start().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// What a failure of the Tauri updater means for the user.
pub fn classify_updater_error(err: &tauri_plugin_updater::Error) -> UpdateErrorKind {
    use tauri_plugin_updater::Error as E;
    match err {
        // The file does not match its signature, or the signature not the version: never installed.
        E::Minisign(_) | E::Base64(_) | E::SignatureUtf8(_) | E::SignedVersionMismatch { .. } | E::MissingSignedVersion | E::InvalidUpdaterFormat => UpdateErrorKind::Corrupt,
        // latest.json does not describe a release for this copy.
        E::ReleaseNotFound | E::TargetNotFound(_) | E::TargetsNotFound(_) | E::Serialization(_) | E::Semver(_) | E::UrlParse(_) => UpdateErrorKind::NotReady,
        E::Network(message) => match status_in(message) {
            Some(404) => UpdateErrorKind::NotReady,
            Some(403 | 429) => UpdateErrorKind::RateLimited,
            Some(s) if s >= 500 => UpdateErrorKind::Offline,
            _ => UpdateErrorKind::Unknown,
        },
        E::Reqwest(e) if e.is_timeout() || e.is_connect() || e.is_request() || e.is_body() => UpdateErrorKind::Offline,
        E::Io(_) | E::TempDirNotFound => UpdateErrorKind::Disk,
        _ => UpdateErrorKind::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tauri_plugin_updater::Error as E;

    fn release_config() -> Value {
        let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json")).unwrap();
        let config: Value = serde_json::from_str(&text).unwrap();
        config["plugins"]["updater"].clone()
    }

    fn with(mut base: Value, patch: Value) -> Value {
        for (key, value) in patch.as_object().unwrap() {
            base[key] = value.clone();
        }
        base
    }

    #[test]
    fn the_release_config_reads_latest_json_from_the_newest_github_release() {
        let config = release_config();
        assert_eq!(manifest_url(&config, false).as_deref(), Some(MANIFEST_URL));
        assert_eq!(config["windows"]["installMode"], "passive");
        assert_eq!(config["requireSignedVersion"], true);
    }

    #[test]
    fn a_release_build_accepts_no_other_address_and_no_dangerous_switch() {
        let config = release_config();
        for patch in [
            json!({ "endpoints": ["http://127.0.0.1:47613/latest.json"] }),
            json!({ "endpoints": ["https://example.com/latest.json"] }),
            json!({ "endpoints": [MANIFEST_URL, "https://example.com/latest.json"] }),
            json!({ "endpoints": [] }),
            json!({ "dangerousInsecureTransportProtocol": true }),
            json!({ "dangerousAcceptInvalidCerts": true }),
            json!({ "dangerousAcceptInvalidHostnames": true }),
            json!({ "allowDowngrades": true }),
            json!({ "pubkey": " " }),
        ] {
            assert_eq!(manifest_url(&with(config.clone(), patch.clone()), false), None, "{patch}");
        }
        assert_eq!(manifest_url(&Value::Null, false), None);
    }

    #[test]
    fn only_a_test_build_accepts_a_local_test_server() {
        let test = with(release_config(), json!({ "endpoints": ["http://127.0.0.1:47613/latest.json"], "dangerousInsecureTransportProtocol": true }));
        assert_eq!(manifest_url(&test, true).as_deref(), Some("http://127.0.0.1:47613/latest.json"));
        assert_eq!(manifest_url(&test, false), None);
        for endpoint in ["http://localhost:47613/latest.json", "http://10.0.0.2:47613/latest.json", "https://github.com/x/latest.json", "http://127.0.0.1/latest.json"] {
            assert_eq!(manifest_url(&with(test.clone(), json!({ "endpoints": [endpoint] })), true), None, "{endpoint}");
        }
    }

    #[test]
    fn the_test_overlay_points_only_at_the_local_server() {
        let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.test.conf.json")).unwrap();
        let overlay: Value = serde_json::from_str(&text).unwrap();
        let merged = with(release_config(), overlay["plugins"]["updater"].clone());
        assert_eq!(manifest_url(&merged, true).as_deref(), Some("http://127.0.0.1:47613/latest.json"));
        assert_ne!(overlay["identifier"], "com.pelagix.app");
        assert_ne!(overlay["productName"], "Pelagix");
    }

    #[test]
    fn asks_for_json_and_says_only_who_asks() {
        assert_eq!(manifest_headers("1.0.0"), vec![("Accept", "application/json".to_string()), ("Accept-Language", "en".to_string()), ("User-Agent", "Pelagix/1.0.0".to_string())]);
    }

    #[test]
    fn reads_the_answer_to_the_manifest_request() {
        assert_eq!(read_manifest_response(200, Some(br#"{"version":"1.0.1"}"#)), Ok(json!({ "version": "1.0.1" })));
        assert_eq!(read_manifest_response(404, Some(b"")), Err(UpdateErrorKind::NotReady));
        assert_eq!(read_manifest_response(403, Some(b"")), Err(UpdateErrorKind::RateLimited));
        assert_eq!(read_manifest_response(429, Some(b"")), Err(UpdateErrorKind::RateLimited));
        assert_eq!(read_manifest_response(502, Some(b"")), Err(UpdateErrorKind::Offline));
        assert_eq!(read_manifest_response(401, Some(b"")), Err(UpdateErrorKind::Unknown));
        for broken in [&b"<html>"[..], b"[1,2]", b"\"1.0.1\"", b""] {
            assert_eq!(read_manifest_response(200, Some(broken)), Err(UpdateErrorKind::NotReady));
        }
        assert_eq!(read_manifest_response(200, None), Err(UpdateErrorKind::NotReady));
        let big = format!("{{\"notes\":\"{}\"}}", "x".repeat(MAX_MANIFEST_BYTES));
        assert_eq!(read_manifest_response(200, Some(big.as_bytes())), Err(UpdateErrorKind::NotReady));
    }

    #[test]
    fn tells_the_updaters_failures_apart() {
        assert_eq!(classify_updater_error(&E::Network("Download request failed with status: 404 Not Found".into())), UpdateErrorKind::NotReady);
        assert_eq!(classify_updater_error(&E::Network("Download request failed with status: 403 Forbidden".into())), UpdateErrorKind::RateLimited);
        assert_eq!(classify_updater_error(&E::Network("Download request failed with status: 503 Service Unavailable".into())), UpdateErrorKind::Offline);
        assert_eq!(classify_updater_error(&E::Network("something else".into())), UpdateErrorKind::Unknown);
        assert_eq!(classify_updater_error(&E::SignedVersionMismatch { signed: "1.0.0".into(), announced: "1.0.1".into() }), UpdateErrorKind::Corrupt);
        assert_eq!(classify_updater_error(&E::MissingSignedVersion), UpdateErrorKind::Corrupt);
        assert_eq!(classify_updater_error(&E::InvalidUpdaterFormat), UpdateErrorKind::Corrupt);
        assert_eq!(classify_updater_error(&E::SignatureUtf8("x".into())), UpdateErrorKind::Corrupt);
        assert_eq!(classify_updater_error(&E::TargetsNotFound(vec!["windows-x86_64".into()])), UpdateErrorKind::NotReady);
        assert_eq!(classify_updater_error(&E::ReleaseNotFound), UpdateErrorKind::NotReady);
        assert_eq!(classify_updater_error(&E::Io(std::io::Error::other("disk full"))), UpdateErrorKind::Disk);
        assert_eq!(classify_updater_error(&E::UnsupportedArch), UpdateErrorKind::Unknown);
    }
}
