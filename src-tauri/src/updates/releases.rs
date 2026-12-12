//! GitHub release data as the updater uses it: the one request made for the release list, and a
//! strict reading of what comes back. Nothing here trusts the response: every field is checked and
//! sized, and release URLs are built here, never taken from the response.

use super::version::{compare_versions, format_version, parse_version, plain_version, SemVer};
use crate::fs_util::{slice_utf16, utf16_len};
use futures_util::future::BoxFuture;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

pub const REPO_SLUG: &str = "HydrosPlays/Pelagix";
pub const RELEASES_URL: &str = "https://github.com/HydrosPlays/Pelagix/releases";

/// Both '2026-03-10' and '2022-11-28' were accepted on 2026-10-09 and return the same release
/// shape. An unsupported value is answered with 400, which is retried once without the header.
pub const GITHUB_API_VERSION: &str = "2026-03-10";
/// Release bodies are capped by GitHub at 125 000 characters; anything longer is not a release body.
pub const MAX_BODY_LENGTH: usize = 125_000;
/// Refuse to read more than this from the API for one page of releases.
pub const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_RELEASES: usize = 100;
const MAX_NAME_LENGTH: usize = 200;
/// How long to stay away after a 403 that does not say when to come back.
const FORBIDDEN_BACKOFF_MS: i64 = 60 * 60 * 1000;
static REPO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9-]{1,39}/[A-Za-z0-9._-]{1,100}$").unwrap());
static ISO_TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]{1,6})?Z$").unwrap());

/// One published release. Also the shape kept in updates.json.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRelease {
    /// The tag as written on GitHub: "v0.2.0". Always a version.
    pub tag: String,
    /// The tag as a plain version: "0.2.0".
    pub version: String,
    pub name: String,
    /// ISO 8601, or None.
    pub published_at: Option<String>,
    /// Markdown, exactly as the owner wrote it (CRLF line endings included). Untrusted text.
    pub body: String,
    pub prerelease: bool,
}

pub fn releases_api_url(repo: &str, per_page: u32) -> Result<String, String> {
    if !REPO.is_match(repo) {
        return Err("repo must be \"owner/name\"".into());
    }
    Ok(format!("https://api.github.com/repos/{repo}/releases?per_page={}", per_page.clamp(1, 100)))
}

/// JavaScript's encodeURIComponent.
pub fn encode_uri_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The page of one release. Built from the tag alone, so it always lies under `RELEASES_URL`.
pub fn release_page_url(tag: &str) -> String {
    format!("{RELEASES_URL}/tag/{}", encode_uri_component(tag))
}

/// What every request of the updater calls itself. It names the app and its version, nothing else.
pub fn user_agent(app_version: &str) -> String {
    format!("Pelagix/{}", plain_version(app_version).unwrap_or_else(|| "0.0.0".into()))
}

/// Headers for api.github.com. The language is fixed so that the system locale is not sent.
/// Pass `pin_version: false` for the retry after a 400 / 410 that rejected the pinned API version.
pub fn api_headers(app_version: &str, pin_version: bool) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("Accept", "application/vnd.github+json".to_string()),
        ("Accept-Language", "en".to_string()),
        ("User-Agent", user_agent(app_version)),
    ];
    if pin_version {
        headers.push(("X-GitHub-Api-Version", GITHUB_API_VERSION.to_string()));
    }
    headers
}

/// One release from loose fields, or None when the tag is not a version. Shared by the API
/// response and by updates.json, so both are held to the same limits.
pub fn read_release(tag: &Value, name: &Value, body: &Value, published_at: &Value, prerelease: &Value) -> Option<GitHubRelease> {
    let tag = tag.as_str()?;
    let version = parse_version(tag)?;
    // parse_version forgives surrounding spaces; a tag that goes into a URL must not have any.
    if tag != tag.trim() {
        return None;
    }
    Some(GitHubRelease {
        tag: tag.to_string(),
        version: format_version(&version),
        name: name.as_str().filter(|n| utf16_len(n) <= MAX_NAME_LENGTH).map(|n| n.trim().to_string()).unwrap_or_default(),
        published_at: published_at.as_str().filter(|t| ISO_TIME.is_match(t)).map(str::to_string),
        body: body.as_str().map(|b| slice_utf16(b, MAX_BODY_LENGTH).to_string()).unwrap_or_default(),
        prerelease: prerelease == &Value::Bool(true) || !version.pre.is_empty(),
    })
}

/// Newest version first, whatever order they came in. Two tags that name one version count once.
pub fn sort_releases(releases: &[GitHubRelease]) -> Vec<GitHubRelease> {
    let mut parsed: Vec<(&GitHubRelease, SemVer)> = Vec::new();
    for release in releases {
        let Some(version) = parse_version(&release.tag) else { continue };
        if parsed.iter().any(|(_, v)| compare_versions(v, &version) == Ordering::Equal) {
            continue;
        }
        parsed.push((release, version));
    }
    parsed.sort_by(|a, b| compare_versions(&b.1, &a.1));
    parsed.into_iter().map(|(release, _)| release.clone()).collect()
}

/// Reads the JSON of `GET /repos/{repo}/releases`. Returns only published releases whose tag is a
/// version, newest first; never fails on a malformed response.
pub fn normalize_releases(json: &Value) -> Vec<GitHubRelease> {
    let Some(list) = json.as_array() else { return Vec::new() };
    let mut out = Vec::new();
    for raw in list.iter().take(MAX_RELEASES) {
        let Some(object) = raw.as_object() else { continue };
        if object.get("draft") == Some(&Value::Bool(true)) {
            continue;
        }
        let field = |key: &str| object.get(key).unwrap_or(&Value::Null);
        if let Some(release) = read_release(field("tag_name"), field("name"), field("body"), field("published_at"), field("prerelease")) {
            out.push(release);
        }
    }
    sort_releases(&out)
}

#[derive(Debug, Clone, PartialEq)]
pub enum RateLimit {
    No,
    /// Epoch milliseconds.
    Until(i64),
}

/// `Number(header)`: blank is 0, garbage is NaN.
fn js_number(value: Option<&str>) -> f64 {
    match value {
        None => 0.0,
        Some(text) if text.trim().is_empty() => 0.0,
        Some(text) => text.trim().parse().unwrap_or(f64::NAN),
    }
}

/// Whether a response from api.github.com says "rate limited", and until when (epoch ms).
/// Primary limit: 403 or 429 with x-ratelimit-remaining: 0 and x-ratelimit-reset (epoch seconds).
/// Secondary limit: 403 or 429 with retry-after (seconds). Otherwise back off for a minute.
pub fn read_rate_limit(status: u16, header: impl Fn(&str) -> Option<String>, now: i64) -> RateLimit {
    if status != 403 && status != 429 {
        return RateLimit::No;
    }
    let retry_after = js_number(header("retry-after").as_deref());
    let remaining = header("x-ratelimit-remaining");
    let reset = js_number(header("x-ratelimit-reset").as_deref());
    let hour = 60 * 60 * 1000;
    if retry_after.is_finite() && retry_after > 0.0 {
        return RateLimit::Until(now + ((retry_after * 1000.0).min((24 * hour) as f64)) as i64);
    }
    if remaining.as_deref() == Some("0") {
        // Never trust the header further than the limit's own window, and never wait less than a minute.
        let at = if reset.is_finite() && reset > 0.0 { (reset * 1000.0) as i64 } else { now + hour };
        return RateLimit::Until(at.max(now + 60_000).min(now + 2 * hour));
    }
    if status == 429 {
        RateLimit::Until(now + 60_000)
    } else {
        RateLimit::No
    }
}

/// How one request for the release list ended. The response text itself never leaves this file.
#[derive(Debug, Clone, PartialEq)]
pub enum ReleaseFetch {
    Ok(Vec<GitHubRelease>),
    RateLimited { retry_at: i64 },
    Http(u16),
    Network,
    TooLarge,
    NotAList,
}

/// What came back for one request, as far as it is read.
pub struct RawResponse {
    pub status: u16,
    /// Lower-case names.
    pub headers: HashMap<String, String>,
    /// Read only for a 200; None when it passed `MAX_RESPONSE_BYTES`.
    pub body: Option<Vec<u8>>,
}

/// One GET with these headers; Err for a network failure or the time limit. Swapped out in tests.
pub type HttpGet = std::sync::Arc<dyn Fn(String, Vec<(&'static str, String)>) -> BoxFuture<'static, Result<RawResponse, ()>> + Send + Sync>;

/// The real network: Windows' TLS and proxy settings, no cookies, a time limit, and a body that
/// is only read for a 200 and only up to the cap, whatever length was declared.
pub fn http_get() -> HttpGet {
    use futures_util::FutureExt;
    let client = reqwest::Client::builder().timeout(REQUEST_TIMEOUT).build().expect("HTTP client");
    std::sync::Arc::new(move |url: String, headers: Vec<(&'static str, String)>| {
        let client = client.clone();
        async move {
            let mut request = client.get(&url);
            for (name, value) in headers {
                request = request.header(name, value);
            }
            let mut response = request.send().await.map_err(|_| ())?;
            let status = response.status().as_u16();
            let headers = response
                .headers()
                .iter()
                .filter_map(|(name, value)| Some((name.as_str().to_ascii_lowercase(), value.to_str().ok()?.to_string())))
                .collect();
            if status != 200 {
                // Not read on purpose: GitHub's rate-limit message contains the caller's IP address.
                return Ok(RawResponse { status, headers, body: Some(Vec::new()) });
            }
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
                body.extend_from_slice(&chunk);
                if body.len() > MAX_RESPONSE_BYTES {
                    return Ok(RawResponse { status, headers, body: None });
                }
            }
            Ok(RawResponse { status, headers, body: Some(body) })
        }
        .boxed()
    })
}

async fn request_list(get: &HttpGet, url: &str, app_version: &str, pin_version: bool, now: i64) -> ReleaseFetch {
    let Ok(response) = get(url.to_string(), api_headers(app_version, pin_version)).await else { return ReleaseFetch::Network };
    if response.status != 200 {
        if response.status == 403 || response.status == 429 {
            let retry_at = match read_rate_limit(response.status, |name| response.headers.get(name).cloned(), now) {
                RateLimit::Until(at) => at,
                RateLimit::No => now + FORBIDDEN_BACKOFF_MS,
            };
            return ReleaseFetch::RateLimited { retry_at };
        }
        return ReleaseFetch::Http(response.status);
    }
    let Some(body) = response.body else { return ReleaseFetch::TooLarge };
    let Ok(json) = serde_json::from_slice::<Value>(&body) else { return ReleaseFetch::NotAList };
    if !json.is_array() {
        return ReleaseFetch::NotAList;
    }
    ReleaseFetch::Ok(normalize_releases(&json))
}

/// Asks GitHub for the newest releases. One request, or two when the pinned API version has been
/// retired; never more, and never a failure that is not one of the answers.
pub async fn fetch_release_list(get: &HttpGet, url: &str, app_version: &str, now: i64) -> ReleaseFetch {
    let first = request_list(get, url, app_version, true, now).await;
    if matches!(first, ReleaseFetch::Http(400 | 410)) {
        return request_list(get, url, app_version, false, now).await;
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt;
    use serde_json::json;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    fn fixture() -> Value {
        let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/releases.list.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn raw(tag: &str) -> Value {
        json!({ "tag_name": tag, "name": format!("Pelagix {tag}"), "body": "notes", "published_at": "2026-10-09T12:00:00Z", "draft": false, "prerelease": false })
    }

    fn release(tag: &str) -> GitHubRelease {
        read_release(&json!(tag), &json!(""), &json!(""), &Value::Null, &json!(false)).unwrap()
    }

    #[test]
    fn builds_the_list_url() {
        assert_eq!(releases_api_url("HydrosPlays/Pelagix", 20).unwrap(), "https://api.github.com/repos/HydrosPlays/Pelagix/releases?per_page=20");
        assert_eq!(releases_api_url("a/b", 500).unwrap(), "https://api.github.com/repos/a/b/releases?per_page=100");
        assert_eq!(releases_api_url("a/b", 0).unwrap(), "https://api.github.com/repos/a/b/releases?per_page=1");
        assert!(releases_api_url("a/b/c", 20).is_err());
        assert!(releases_api_url("https://evil", 20).is_err());
    }

    #[test]
    fn sends_the_headers_github_asks_for_a_fixed_language_and_nothing_else() {
        let headers = api_headers("0.2.0", true);
        assert_eq!(
            headers,
            vec![
                ("Accept", "application/vnd.github+json".to_string()),
                ("Accept-Language", "en".to_string()),
                ("User-Agent", "Pelagix/0.2.0".to_string()),
                ("X-GitHub-Api-Version", GITHUB_API_VERSION.to_string())
            ]
        );
        assert!(!api_headers("0.2.0", false).iter().any(|(name, _)| *name == "X-GitHub-Api-Version"));
    }

    #[test]
    fn never_puts_a_malformed_version_into_the_user_agent() {
        assert_eq!(user_agent("v0.3.0-beta.1+build"), "Pelagix/0.3.0-beta.1");
        assert_eq!(user_agent("0.2.0\r\nX-Evil: 1"), "Pelagix/0.0.0");
    }

    #[test]
    fn builds_release_pages_under_the_repository_whatever_the_tag_holds() {
        assert_eq!(release_page_url("v0.2.0"), "https://github.com/HydrosPlays/Pelagix/releases/tag/v0.2.0");
        assert_eq!(release_page_url("../../evil?x=1#y"), "https://github.com/HydrosPlays/Pelagix/releases/tag/..%2F..%2Fevil%3Fx%3D1%23y");
        assert!(release_page_url("v1.0.0+build/../x").starts_with(&format!("{RELEASES_URL}/tag/")));
    }

    #[test]
    fn finds_the_one_published_release_of_the_live_response() {
        let releases = normalize_releases(&fixture());
        assert_eq!(releases.len(), 1);
        let one = &releases[0];
        assert_eq!((one.tag.as_str(), one.version.as_str(), one.prerelease), ("v0.1.0", "0.1.0", false));
        assert_eq!(one.name, "Pelagix 0.1.0 | First Release");
        assert!(one.published_at.as_deref().is_some_and(|t| t.starts_with("20")));
        assert!(!one.body.is_empty());
        // Only the fields the changelog shows.
        let keys: Vec<String> = serde_json::to_value(one).unwrap().as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, vec!["tag", "version", "name", "publishedAt", "body", "prerelease"]);
    }

    #[test]
    fn returns_nothing_for_the_wrong_shape() {
        for value in [Value::Null, json!({}), json!("x"), json!(3), json!({ "message": "Not Found" })] {
            assert_eq!(normalize_releases(&value), vec![]);
        }
    }

    #[test]
    fn drops_drafts_and_tags_that_are_not_versions() {
        let mut draft = raw("v0.5.0");
        draft["draft"] = json!(true);
        let list = json!([draft, raw("latest"), raw("v0.2"), raw(" v0.3.0"), json!({ "tag_name": 3 }), null, "v0.4.0", raw("v0.2.0")]);
        assert_eq!(normalize_releases(&list).iter().map(|r| r.tag.clone()).collect::<Vec<_>>(), vec!["v0.2.0"]);
    }

    #[test]
    fn flags_a_prerelease_by_the_flag_or_by_the_tag() {
        let mut flagged = raw("v0.3.0");
        flagged["prerelease"] = json!(true);
        let list = normalize_releases(&json!([flagged, raw("v0.4.0-beta.1"), raw("v0.2.0")]));
        assert_eq!(list.iter().map(|r| (r.version.clone(), r.prerelease)).collect::<Vec<_>>(), vec![
            ("0.4.0-beta.1".to_string(), true),
            ("0.3.0".to_string(), true),
            ("0.2.0".to_string(), false)
        ]);
    }

    #[test]
    fn never_takes_a_url_from_the_response() {
        let mut hostile = raw("v0.2.0");
        hostile["html_url"] = json!("https://evil.example/");
        let text = serde_json::to_string(&normalize_releases(&json!([hostile]))).unwrap();
        assert!(!text.contains("evil"));
    }

    #[test]
    fn tolerates_a_missing_or_oversized_body_name_and_date() {
        let list = json!([
            { "tag_name": "v0.2.0" },
            { "tag_name": "v0.3.0", "name": "n".repeat(201), "body": "b".repeat(MAX_BODY_LENGTH + 10), "published_at": "yesterday" },
            { "tag_name": "v0.4.0", "name": "  Spaced  ", "body": 5, "published_at": "2026-10-09T12:00:00.123Z" }
        ]);
        let releases = normalize_releases(&list);
        assert_eq!((releases[0].name.as_str(), releases[0].body.as_str(), releases[0].published_at.as_deref()), ("Spaced", "", Some("2026-10-09T12:00:00.123Z")));
        assert_eq!((releases[1].name.as_str(), releases[1].body.len(), releases[1].published_at.as_deref()), ("", MAX_BODY_LENGTH, None));
        assert_eq!((releases[2].name.as_str(), releases[2].body.as_str(), releases[2].published_at.as_deref()), ("", "", None));
    }

    #[test]
    fn reads_at_most_100_releases_and_sorts_by_version() {
        let many: Vec<Value> = (0..150).map(|i| raw(&format!("v0.{i}.0"))).collect();
        let releases = normalize_releases(&Value::Array(many));
        assert_eq!(releases.len(), 100);
        assert_eq!(releases[0].version, "0.99.0");
        let shuffled = json!([raw("v0.2.0"), raw("v0.10.0"), raw("v0.9.1"), raw("v1.0.0-rc.1"), raw("v0.1.0")]);
        assert_eq!(normalize_releases(&shuffled).iter().map(|r| r.version.clone()).collect::<Vec<_>>(), vec!["1.0.0-rc.1", "0.10.0", "0.9.1", "0.2.0", "0.1.0"]);
    }

    #[test]
    fn counts_two_tags_that_name_the_same_version_once() {
        let list = normalize_releases(&json!([raw("v0.2.0"), raw("0.2.0"), raw("v0.2.0+rebuild")]));
        assert_eq!(list.iter().map(|r| r.tag.clone()).collect::<Vec<_>>(), vec!["v0.2.0"]);
        assert_eq!(sort_releases(&[release("0.1.0"), release("v0.3.0"), release("V0.3.0")]).iter().map(|r| r.tag.clone()).collect::<Vec<_>>(), vec!["v0.3.0", "0.1.0"]);
    }

    #[test]
    fn derives_the_version_from_the_tag() {
        let one = read_release(&json!("V1.2.3-rc.1+b"), &json!(" Name "), &json!("x"), &json!("2026-01-01T00:00:00Z"), &json!(false)).unwrap();
        assert_eq!((one.version.as_str(), one.name.as_str(), one.prerelease), ("1.2.3-rc.1", "Name", true));
        assert_eq!(read_release(&json!("nope"), &Value::Null, &Value::Null, &Value::Null, &Value::Null), None);
    }

    fn headers(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |name: &str| map.get(name).cloned()
    }

    #[test]
    fn reads_rate_limits() {
        let now = 1_760_000_000_000;
        assert_eq!(read_rate_limit(200, headers(&[]), now), RateLimit::No);
        assert_eq!(read_rate_limit(404, headers(&[("x-ratelimit-remaining", "0")]), now), RateLimit::No);
        assert_eq!(read_rate_limit(403, headers(&[]), now), RateLimit::No);
        assert_eq!(read_rate_limit(403, headers(&[("x-ratelimit-remaining", "12")]), now), RateLimit::No);
        // The primary limit, as observed on 2026-10-09.
        let reset = now / 1000 + 1800;
        assert_eq!(read_rate_limit(403, headers(&[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", &reset.to_string())]), now), RateLimit::Until(reset * 1000));
        // The secondary limit.
        assert_eq!(read_rate_limit(429, headers(&[("retry-after", "120")]), now), RateLimit::Until(now + 120_000));
        assert_eq!(read_rate_limit(429, headers(&[]), now), RateLimit::Until(now + 60_000));
        // Absurd values are not believed.
        let hour = 3_600_000;
        assert_eq!(read_rate_limit(403, headers(&[("retry-after", "99999999")]), now), RateLimit::Until(now + 24 * hour));
        assert_eq!(read_rate_limit(403, headers(&[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "99999999999")]), now), RateLimit::Until(now + 2 * hour));
        assert_eq!(read_rate_limit(403, headers(&[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "1")]), now), RateLimit::Until(now + 60_000));
        assert_eq!(read_rate_limit(403, headers(&[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "soon")]), now), RateLimit::Until(now + hour));
    }

    type Calls = Arc<Mutex<Vec<(String, Vec<(&'static str, String)>)>>>;

    /// A network answering one response after another, recording what it was asked.
    fn server(responses: Vec<Result<(u16, Vec<(&'static str, &'static str)>, Option<Vec<u8>>), ()>>) -> (HttpGet, Calls) {
        let calls: Calls = Arc::new(Mutex::new(Vec::new()));
        let queue = Arc::new(Mutex::new(responses.into_iter()));
        let log = Arc::clone(&calls);
        let get: HttpGet = Arc::new(move |url, headers| {
            log.lock().unwrap().push((url, headers));
            let next = queue.lock().unwrap().next().expect("an answer");
            async move {
                next.map(|(status, headers, body)| RawResponse {
                    status,
                    headers: headers.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                    body,
                })
            }
            .boxed()
        });
        (get, calls)
    }

    const URL: &str = "https://api.github.com/repos/HydrosPlays/Pelagix/releases?per_page=20";
    const NOW: i64 = 1_760_000_000_000;

    #[tokio::test]
    async fn returns_the_normalised_list_of_a_200_and_says_who_asks() {
        let body = serde_json::to_vec(&fixture()).unwrap();
        let (get, calls) = server(vec![Ok((200, vec![], Some(body)))]);
        let ReleaseFetch::Ok(list) = fetch_release_list(&get, URL, "0.1.0", NOW).await else { panic!() };
        assert_eq!(list.len(), 1);
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, URL);
        assert!(calls[0].1.contains(&("User-Agent", "Pelagix/0.1.0".to_string())));
        assert!(!calls[0].1.iter().any(|(name, _)| name.eq_ignore_ascii_case("cookie")));
    }

    #[tokio::test]
    async fn retries_exactly_once_without_the_api_version_when_github_rejects_it() {
        for status in [400, 410] {
            let (get, calls) = server(vec![Ok((status, vec![], None)), Ok((status, vec![], None))]);
            assert_eq!(fetch_release_list(&get, URL, "0.1.0", NOW).await, ReleaseFetch::Http(status));
            let calls = calls.lock().unwrap();
            assert_eq!(calls.len(), 2);
            assert!(calls[0].1.iter().any(|(name, _)| *name == "X-GitHub-Api-Version"));
            assert!(!calls[1].1.iter().any(|(name, _)| *name == "X-GitHub-Api-Version"));
        }
    }

    #[tokio::test]
    async fn reports_a_rate_limit_and_does_not_retry() {
        let (get, calls) = server(vec![Ok((429, vec![("retry-after", "30")], None))]);
        assert_eq!(fetch_release_list(&get, URL, "0.1.0", NOW).await, ReleaseFetch::RateLimited { retry_at: NOW + 30_000 });
        assert_eq!(calls.lock().unwrap().len(), 1);
        let (get, _) = server(vec![Ok((403, vec![], None))]);
        assert_eq!(fetch_release_list(&get, URL, "0.1.0", NOW).await, ReleaseFetch::RateLimited { retry_at: NOW + FORBIDDEN_BACKOFF_MS });
    }

    #[tokio::test]
    async fn reports_other_answers_without_retrying() {
        let (get, calls) = server(vec![Ok((500, vec![], None))]);
        assert_eq!(fetch_release_list(&get, URL, "0.1.0", NOW).await, ReleaseFetch::Http(500));
        assert_eq!(calls.lock().unwrap().len(), 1);
        let (get, _) = server(vec![Err(())]);
        assert_eq!(fetch_release_list(&get, URL, "0.1.0", NOW).await, ReleaseFetch::Network);
        let (get, _) = server(vec![Ok((200, vec![], None))]);
        assert_eq!(fetch_release_list(&get, URL, "0.1.0", NOW).await, ReleaseFetch::TooLarge);
        for body in [&b"{\"message\":\"x\"}"[..], b"<html>", b""] {
            let (get, _) = server(vec![Ok((200, vec![], Some(body.to_vec())))]);
            assert_eq!(fetch_release_list(&get, URL, "0.1.0", NOW).await, ReleaseFetch::NotAList);
        }
    }

    #[tokio::test]
    async fn normalises_a_hostile_list_instead_of_passing_it_on() {
        let body = serde_json::to_vec(&json!([raw("v9.9.9"), { "tag_name": "<script>" }, { "draft": true, "tag_name": "v10.0.0" }])).unwrap();
        let (get, _) = server(vec![Ok((200, vec![], Some(body)))]);
        let ReleaseFetch::Ok(list) = fetch_release_list(&get, URL, "0.1.0", NOW).await else { panic!() };
        assert_eq!(list.iter().map(|r| r.tag.clone()).collect::<Vec<_>>(), vec!["v9.9.9"]);
    }
}
