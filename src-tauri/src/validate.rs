//! Checks on everything that arrives from the page, as src/main/ipc.ts did them. Each failure is
//! the same message the Electron build threw (without Electron's "Error invoking remote method"
//! wrapper, which the page strips anyway).

use crate::fs_util::utf16_len;
use crate::updates::version::plain_version_value;
use serde_json::Value;

const MAX_URL_LENGTH: usize = 2048;

pub const LANGUAGE_IDS: [&str; 10] = ["ja", "en", "fr", "it", "de", "es", "es-419", "ko", "zh-Hans", "zh-Hant"];

fn invalid<T>(method: &str, what: &str) -> Result<T, String> {
    Err(format!("{method}: {what}"))
}

/// `Number.isInteger(value)` for a JSON number.
pub fn as_whole(value: &Value) -> Option<f64> {
    let n = value.as_f64()?;
    (n.is_finite() && n.fract() == 0.0).then_some(n)
}

/// Checks the top-level shape of a save; entry-level validation is the renderer's job.
pub fn expect_save<'a>(method: &str, save: Option<&'a Value>) -> Result<&'a Value, String> {
    let Some(save @ Value::Object(object)) = save else { return invalid(method, "expected one save object") };
    let field = |name: &str| object.get(name).unwrap_or(&Value::Null);
    if !as_whole(field("version")).is_some_and(|v| v >= 1.0) {
        return invalid(method, "save.version must be a positive integer");
    }
    if !field("entries").as_array().is_some_and(|entries| entries.iter().all(Value::is_object)) {
        return invalid(method, "save.entries must be an array of objects");
    }
    if !field("settings").is_object() {
        return invalid(method, "save.settings must be an object");
    }
    if !field("achievements").is_object() {
        return invalid(method, "save.achievements must be an object");
    }
    if !field("createdAt").is_string() || !field("updatedAt").is_string() {
        return invalid(method, "save.createdAt and save.updatedAt must be strings");
    }
    Ok(save)
}

/// An `https:` URL, normalised the way `new URL(raw).href` writes it.
pub fn expect_https_url(raw: Option<&Value>) -> Result<String, String> {
    let Some(Value::String(raw)) = raw else { return invalid("openExternal", "expected one URL string") };
    if utf16_len(raw) > MAX_URL_LENGTH {
        return invalid("openExternal", "expected one URL string");
    }
    let Ok(url) = url::Url::parse(raw) else { return invalid("openExternal", "not a valid URL") };
    if url.scheme() != "https" {
        return invalid("openExternal", "only https URLs can be opened");
    }
    Ok(url.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
}

pub fn expect_theme(value: Option<&Value>) -> Result<Theme, String> {
    match value.and_then(Value::as_str) {
        Some("dark") => Ok(Theme::Dark),
        Some("light") => Ok(Theme::Light),
        _ => invalid("setTheme", "theme must be \"dark\" or \"light\""),
    }
}

pub fn expect_language(value: Option<&Value>) -> Result<&'static str, String> {
    let wanted = value.and_then(Value::as_str);
    match LANGUAGE_IDS.iter().find(|id| Some(**id) == wanted) {
        Some(id) => Ok(id),
        None => invalid("setLanguage", "expected one language id"),
    }
}

pub fn expect_boolean(method: &str, value: Option<&Value>) -> Result<bool, String> {
    match value {
        Some(Value::Bool(b)) => Ok(*b),
        _ => invalid(method, "expected one boolean"),
    }
}

/// A version such as "0.2.0". Returned without a leading "v", the way the update state writes it.
pub fn expect_version(method: &str, value: Option<&Value>) -> Result<String, String> {
    match value.and_then(plain_version_value) {
        Some(version) => Ok(version),
        None => invalid(method, "expected one version string"),
    }
}

/// A boot test (PELAGIX_SMOKE) must never stop at the "choose your language" pop-up: the save it
/// loads reads as if English had been chosen. In memory only; nothing is written for it.
pub fn with_smoke_language(raw: Option<Value>, now: &str) -> Value {
    let Some(raw) = raw else {
        return serde_json::json!({
            "version": 1,
            "entries": [],
            "settings": {
                "rules": {
                    "regional": true, "genderForms": true, "genderDiffs": true, "cosmetic": true, "changeable": true, "heldItem": true,
                    "fusion": false, "event": false, "partner": false, "alcremieSweets": false, "mega": false, "battle": false, "gmax": false
                },
                "theme": "dark", "reduceMotion": false, "trainerName": "", "language": "en"
            },
            "achievements": {},
            "createdAt": now,
            "updatedAt": now
        });
    };
    let Value::Object(mut object) = raw else { return raw };
    let mut settings = match object.get("settings") {
        Some(Value::Object(settings)) => settings.clone(),
        _ => serde_json::Map::new(),
    };
    let has_language = settings.get("language").and_then(Value::as_str).is_some_and(|id| LANGUAGE_IDS.contains(&id));
    if !has_language {
        settings.insert("language".into(), Value::String("en".into()));
        object.insert("settings".into(), Value::Object(settings));
    }
    Value::Object(object)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn good() -> Value {
        json!({ "version": 1, "entries": [{}], "settings": {}, "achievements": {}, "createdAt": "a", "updatedAt": "b" })
    }

    #[test]
    fn accepts_a_save_of_the_right_shape() {
        assert!(expect_save("writeSave", Some(&good())).is_ok());
        let mut float_version = good();
        float_version["version"] = json!(2.0);
        assert!(expect_save("writeSave", Some(&float_version)).is_ok());
    }

    #[test]
    fn names_what_is_wrong_with_a_save() {
        let check = |patch: &dyn Fn(&mut Value)| {
            let mut save = good();
            patch(&mut save);
            expect_save("writeSave", Some(&save)).unwrap_err()
        };
        assert_eq!(expect_save("writeSave", None).unwrap_err(), "writeSave: expected one save object");
        assert_eq!(expect_save("exportSave", Some(&json!([]))).unwrap_err(), "exportSave: expected one save object");
        assert_eq!(check(&|s| s["version"] = json!(0)), "writeSave: save.version must be a positive integer");
        assert_eq!(check(&|s| s["version"] = json!(1.5)), "writeSave: save.version must be a positive integer");
        assert_eq!(check(&|s| s["version"] = json!("1")), "writeSave: save.version must be a positive integer");
        assert_eq!(check(&|s| s["entries"] = json!([1])), "writeSave: save.entries must be an array of objects");
        assert_eq!(check(&|s| s["entries"] = json!({})), "writeSave: save.entries must be an array of objects");
        assert_eq!(check(&|s| s["settings"] = json!([])), "writeSave: save.settings must be an object");
        assert_eq!(check(&|s| s["achievements"] = Value::Null), "writeSave: save.achievements must be an object");
        assert_eq!(check(&|s| s["updatedAt"] = json!(5)), "writeSave: save.createdAt and save.updatedAt must be strings");
    }

    #[test]
    fn opens_https_only() {
        assert_eq!(expect_https_url(Some(&json!("https://example.com/a b"))).unwrap(), "https://example.com/a%20b");
        assert_eq!(expect_https_url(Some(&json!("HTTPS://Example.com"))).unwrap(), "https://example.com/");
        for bad in ["http://example.com", "file:///C:/x", "javascript:alert(1)", "sprite://localhost/home/1.png"] {
            assert_eq!(expect_https_url(Some(&json!(bad))).unwrap_err(), "openExternal: only https URLs can be opened", "{bad}");
        }
        assert_eq!(expect_https_url(Some(&json!("not a url"))).unwrap_err(), "openExternal: not a valid URL");
        assert_eq!(expect_https_url(Some(&json!(5))).unwrap_err(), "openExternal: expected one URL string");
        let long = format!("https://example.com/{}", "a".repeat(2048));
        assert_eq!(expect_https_url(Some(&json!(long))).unwrap_err(), "openExternal: expected one URL string");
    }

    #[test]
    fn checks_theme_language_boolean_and_version() {
        assert_eq!(expect_theme(Some(&json!("light"))).unwrap(), Theme::Light);
        assert!(expect_theme(Some(&json!("blue"))).is_err());
        assert_eq!(expect_language(Some(&json!("zh-Hant"))).unwrap(), "zh-Hant");
        assert_eq!(expect_language(Some(&json!("EN"))).unwrap_err(), "setLanguage: expected one language id");
        assert!(expect_boolean("setUpdateAutoCheck", Some(&json!(true))).unwrap());
        assert_eq!(expect_boolean("setUpdateAutoCheck", Some(&json!(1))).unwrap_err(), "setUpdateAutoCheck: expected one boolean");
        assert_eq!(expect_version("markUpdateAnnounced", Some(&json!("v0.2.0"))).unwrap(), "0.2.0");
        assert!(expect_version("markUpdateAnnounced", Some(&json!("latest"))).is_err());
    }

    #[test]
    fn gives_a_smoke_run_english_without_writing_anything() {
        let fresh = with_smoke_language(None, "2026-01-01T00:00:00.000Z");
        assert_eq!(fresh["settings"]["language"], "en");
        assert_eq!(fresh["settings"]["rules"]["gmax"], false);
        assert_eq!(fresh["createdAt"], "2026-01-01T00:00:00.000Z");
        let chosen = json!({ "version": 1, "settings": { "language": "de" } });
        assert_eq!(with_smoke_language(Some(chosen.clone()), "x"), chosen);
        let unset = with_smoke_language(Some(json!({ "version": 1, "settings": { "theme": "light" } })), "x");
        assert_eq!(unset["settings"], json!({ "theme": "light", "language": "en" }));
        assert_eq!(with_smoke_language(Some(json!([1])), "x"), json!([1]));
    }
}
