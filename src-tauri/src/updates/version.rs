//! Version comparison for the updater: strict Semantic Versioning 2.0.0, one optional leading "v".
//! Anything that does not parse is "not a version" and is ignored by every caller.

use regex::Regex;
use serde_json::Value;
use std::cmp::Ordering;
use std::sync::LazyLock;

const MAX_TAG_LENGTH: usize = 64;
// Each numeric part is at most 9 digits, so it always fits.
static SEMVER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$",
    )
    .unwrap()
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreId {
    Num(u64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// Prerelease identifiers. Empty for a stable version.
    pub pre: Vec<PreId>,
}

/// "0.2.0", "v0.2.0", "v0.3.0-beta.1", "1.0.0+build.5" -> a version; everything else -> None.
pub fn parse_version(raw: &str) -> Option<SemVer> {
    let mut s = raw.trim();
    if s.is_empty() || s.encode_utf16().count() > MAX_TAG_LENGTH {
        return None;
    }
    if s.starts_with('v') || s.starts_with('V') {
        s = &s[1..];
    }
    let m = SEMVER.captures(s)?;
    let mut pre = Vec::new();
    if let Some(ids) = m.get(4) {
        for id in ids.as_str().split('.') {
            if id.bytes().all(|b| b.is_ascii_digit()) {
                // Numeric identifiers: no leading zeros, and small enough to compare as numbers.
                if (id.len() > 1 && id.starts_with('0')) || id.len() > 15 {
                    return None;
                }
                pre.push(PreId::Num(id.parse().ok()?));
            } else {
                pre.push(PreId::Text(id.to_string()));
            }
        }
    }
    Some(SemVer { major: m[1].parse().ok()?, minor: m[2].parse().ok()?, patch: m[3].parse().ok()?, pre })
}

/// `parse_version` of anything JSON: only a string can be a version.
pub fn parse_version_value(raw: &Value) -> Option<SemVer> {
    parse_version(raw.as_str()?)
}

/// The version without the "v" and without build metadata: "0.3.0-beta.1".
pub fn format_version(v: &SemVer) -> String {
    let core = format!("{}.{}.{}", v.major, v.minor, v.patch);
    if v.pre.is_empty() {
        return core;
    }
    let pre: Vec<String> = v
        .pre
        .iter()
        .map(|id| match id {
            PreId::Num(n) => n.to_string(),
            PreId::Text(t) => t.clone(),
        })
        .collect();
    format!("{core}-{}", pre.join("."))
}

pub fn is_prerelease(v: &SemVer) -> bool {
    !v.pre.is_empty()
}

/// Precedence; build metadata never counts.
pub fn compare_versions(a: &SemVer, b: &SemVer) -> Ordering {
    let core = (a.major, a.minor, a.patch).cmp(&(b.major, b.minor, b.patch));
    if core != Ordering::Equal {
        return core;
    }
    // A version without a prerelease part is newer than the same version with one.
    match (a.pre.is_empty(), b.pre.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    for (x, y) in a.pre.iter().zip(&b.pre) {
        let order = match (x, y) {
            (PreId::Num(x), PreId::Num(y)) => x.cmp(y),
            // Numeric identifiers sort before alphanumeric ones; those compare by ASCII code.
            (PreId::Num(_), PreId::Text(_)) => Ordering::Less,
            (PreId::Text(_), PreId::Num(_)) => Ordering::Greater,
            (PreId::Text(x), PreId::Text(y)) => x.as_bytes().cmp(y.as_bytes()),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.pre.len().cmp(&b.pre.len())
}

/// "v0.2.0" -> "0.2.0"; None for anything that is not a version.
pub fn plain_version(raw: &str) -> Option<String> {
    parse_version(raw).map(|v| format_version(&v))
}

pub fn plain_version_value(raw: &Value) -> Option<String> {
    plain_version(raw.as_str()?)
}

/// True only when both parse and `candidate` is the higher one. Never true for garbage.
pub fn is_newer_version(candidate: &str, than: &str) -> bool {
    match (parse_version(candidate), parse_version(than)) {
        (Some(a), Some(b)) => compare_versions(&a, &b) == Ordering::Greater,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_versions_with_or_without_a_v() {
        let cases: [(&str, u64, u64, u64, Vec<PreId>); 10] = [
            ("0.1.0", 0, 1, 0, vec![]),
            ("v0.2.0", 0, 2, 0, vec![]),
            ("V1.2.3", 1, 2, 3, vec![]),
            ("  v0.2.0  ", 0, 2, 0, vec![]),
            ("1.0.0-alpha", 1, 0, 0, vec![PreId::Text("alpha".into())]),
            ("1.0.0-alpha.1", 1, 0, 0, vec![PreId::Text("alpha".into()), PreId::Num(1)]),
            ("1.0.0-0.3.7", 1, 0, 0, vec![PreId::Num(0), PreId::Num(3), PreId::Num(7)]),
            ("1.0.0-x-y-z.--", 1, 0, 0, vec![PreId::Text("x-y-z".into()), PreId::Text("--".into())]),
            ("1.0.0+20130313144700", 1, 0, 0, vec![]),
            ("999999999.0.0", 999_999_999, 0, 0, vec![]),
        ];
        for (input, major, minor, patch, pre) in cases {
            assert_eq!(parse_version(input), Some(SemVer { major, minor, patch, pre }), "{input}");
        }
    }

    #[test]
    fn rejects_what_is_not_strict_semver() {
        let long = format!("1.0.0-{}", "a".repeat(80));
        let bad = [
            "", " ", "v", "1", "1.0", "1.0.0.0", "01.0.0", "1.02.0", "1.0.00", "1.0.0-", "1.0.0+", "1.0.0-01", "1.0.0-a..b", "vv1.0.0",
            "1.0.0 beta", "-1.0.0", "1.0.0-ünï", "１.0.0", "1000000000.0.0", "1.0.0-1234567890123456", "latest", "v0.2.0\n1", &long,
        ];
        for input in bad {
            assert_eq!(parse_version(input), None, "{input:?}");
        }
        assert_eq!(parse_version_value(&Value::from(1)), None);
        assert_eq!(parse_version_value(&Value::Null), None);
    }

    #[test]
    fn formats_what_it_parsed_without_the_v_or_the_build_metadata() {
        assert_eq!(format_version(&parse_version("v1.2.3-beta.2+build.9").unwrap()), "1.2.3-beta.2");
        assert_eq!(format_version(&parse_version("V0.2.0").unwrap()), "0.2.0");
    }

    #[test]
    fn stays_fast_on_a_hostile_tag() {
        let hostile = format!("1.0.0-{}", "a.".repeat(5000));
        let started = std::time::Instant::now();
        assert_eq!(parse_version(&hostile), None);
        assert!(started.elapsed().as_millis() < 100);
    }

    #[test]
    fn orders_the_sequence_from_the_semantic_versioning_specification() {
        let order = ["1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.11", "1.0.0-rc.1", "1.0.0", "1.0.1", "1.1.0", "2.0.0"];
        for (i, a) in order.iter().enumerate() {
            for (j, b) in order.iter().enumerate() {
                let expected = i.cmp(&j);
                assert_eq!(compare_versions(&parse_version(a).unwrap(), &parse_version(b).unwrap()), expected, "{a} vs {b}");
            }
        }
        let same = |a: &str, b: &str| compare_versions(&parse_version(a).unwrap(), &parse_version(b).unwrap());
        assert_eq!(same("1.0.0+a", "1.0.0+b"), Ordering::Equal);
        assert_eq!(same("v0.10.0", "0.9.0"), Ordering::Greater);
        assert_eq!(same("1.0.0-B", "1.0.0-a"), Ordering::Less);
    }

    #[test]
    fn knows_a_prerelease_from_a_stable_version() {
        assert!(is_prerelease(&parse_version("1.0.0-rc.1").unwrap()));
        assert!(!is_prerelease(&parse_version("1.0.0+build").unwrap()));
    }

    #[test]
    fn writes_a_version_the_one_way_the_app_stores_it() {
        assert_eq!(plain_version("v0.2.0").as_deref(), Some("0.2.0"));
        assert_eq!(plain_version(" 0.3.0-beta.1+x ").as_deref(), Some("0.3.0-beta.1"));
        assert_eq!(plain_version("nope"), None);
        let cases = [
            ("0.2.0", "0.1.0", true),
            ("v0.2.0", "0.2.0", false),
            ("0.2.0", "0.2.0-beta.1", true),
            ("0.2.0-beta.1", "0.2.0", false),
            ("0.10.0", "0.9.9", true),
            ("garbage", "0.1.0", false),
            ("0.2.0", "garbage", false),
        ];
        for (candidate, than, expected) in cases {
            assert_eq!(is_newer_version(candidate, than), expected, "{candidate} > {than}");
        }
    }
}
