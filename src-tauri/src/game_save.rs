//! Reading a save file of a Pokémon game: runs the bundled reader (tools/save-reader, a small
//! program built on PKHeX.Core, shipped as a Tauri sidecar) on
//! the file and turns its JSON into typed data. The reader only ever reads the file.
//!
//! Nothing the reader prints is passed on as it is: every field is checked, counts and string
//! lengths are capped, and a failure reaches the page as one of a closed set of reasons, never as
//! a message or a path.

use crate::fs_util::slice_utf16;
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::io::AsyncReadExt;

pub const READER_EXE: &str = "pelagix-save-reader.exe";
pub const READER_TIMEOUT: Duration = Duration::from_secs(30);
/// A full save is a few megabytes of JSON at most.
pub const READER_MAX_OUTPUT_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_POKEMON: usize = 10_000;

const MAX_NAME: usize = 64;
const MAX_LOCATION_NAME: usize = 120;
const MAX_FINGERPRINT: usize = 160;
const MAX_FILE_NAME: usize = 255;
const MAX_IV: i64 = 31;
const MAX_EV: i64 = 255;
/// PKHeX ability ids the app knows: shared/abilities.ts lists 1 to 310 without a gap (checked by a test).
pub const MAX_ABILITY_ID: i64 = 310;

static VERSION_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9]{1,16}$").unwrap());
static ENCOUNTER_TYPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9-]{1,32}$").unwrap());
static SAVE_TYPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9]{1,32}$").unwrap());
static ISO_DAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$").unwrap());
static PID_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9A-F]{8}$").unwrap());

const ENCOUNTER_KINDS: [&str; 14] =
    ["wild", "static", "gift", "egg", "trade", "raid", "tera", "outbreak", "shadow", "walker", "dream", "event", "bred", "transfer"];

/// Where the reader is: beside the app's own exe, where Tauri puts a sidecar.
pub fn reader_path(exe: &Path) -> PathBuf {
    exe.parent().map(|dir| dir.join(READER_EXE)).unwrap_or_else(|| PathBuf::from(READER_EXE))
}

// ---- the typed result, as shared/game-save-types.ts describes it ----

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct PkhexVersion {
    pub id: i64,
    pub name: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct GameSaveLocation {
    pub id: i64,
    pub name: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameSaveEncounter {
    pub kind: String,
    #[serde(rename = "type")]
    pub kind_type: String,
    pub species: i64,
    pub form: i64,
    pub version: PkhexVersion,
    pub location: Option<GameSaveLocation>,
    pub level_min: i64,
    pub level_max: i64,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameSavePokemon {
    pub place: String,
    #[serde(rename = "box")]
    pub box_number: Option<i64>,
    pub box_name: Option<String>,
    pub slot: i64,
    pub species: i64,
    pub form: i64,
    pub form_argument: Option<i64>,
    pub gender: String,
    pub shiny: bool,
    pub gmax: bool,
    pub alpha: bool,
    pub egg: bool,
    pub ball: i64,
    pub version: PkhexVersion,
    pub met_location: Option<GameSaveLocation>,
    pub egg_location: Option<GameSaveLocation>,
    pub met_level: i64,
    pub met_date: Option<String>,
    pub level: i64,
    pub nickname: Option<String>,
    pub ot: String,
    pub fateful: bool,
    pub legal: bool,
    pub encounter: Option<GameSaveEncounter>,
    pub ability: Option<i64>,
    pub ability_hidden: bool,
    pub pid: Option<String>,
    pub ivs: Option<[i64; 6]>,
    pub evs: Option<[i64; 6]>,
    pub fingerprint: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameSaveInfo {
    #[serde(rename = "type")]
    pub save_type: String,
    pub version: PkhexVersion,
    pub generation: i64,
    pub trainer: String,
    pub boxes: i64,
    pub box_slots: i64,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameSaveContents {
    pub file_name: String,
    pub save: GameSaveInfo,
    pub pokemon: Vec<GameSavePokemon>,
    pub dropped: usize,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(untagged)]
pub enum GameSaveResult {
    Read { ok: bool, contents: GameSaveContents },
    Failed { ok: bool, reason: &'static str },
}

/// The answer when the reader cannot be had at all (the portable exe could not unpack it).
pub fn reader_missing() -> GameSaveResult {
    fail("reader-missing")
}

fn fail(reason: &'static str) -> GameSaveResult {
    GameSaveResult::Failed { ok: false, reason }
}

// ---- strict reading of the reader's output ----

/// A whole number from `min` to `max`, as `Number.isInteger` sees one.
fn int(value: Option<&Value>, min: i64, max: i64) -> Option<i64> {
    let value = value?;
    let n = if let Some(n) = value.as_i64() {
        n
    } else {
        let f = value.as_f64()?;
        if !f.is_finite() || f.fract() != 0.0 || f < min as f64 || f > max as f64 {
            return None;
        }
        f as i64
    };
    (min..=max).contains(&n).then_some(n)
}

/// A string without control characters, cut to `max`; None when it is no string.
fn text(value: Option<&Value>, max: usize) -> Option<String> {
    let s = value?.as_str()?;
    let clean: String = s.chars().filter(|c| !matches!(*c as u32, 0x00..=0x1f | 0x7f)).collect();
    Some(slice_utf16(&clean, max).to_string())
}

fn version(value: Option<&Value>) -> Option<PkhexVersion> {
    let object = value?.as_object()?;
    let id = int(object.get("id"), 0, 255)?;
    let name = object.get("name")?.as_str()?;
    VERSION_NAME.is_match(name).then(|| PkhexVersion { id, name: name.to_string() })
}

/// None for JSON null and for anything that is not a complete location.
fn location(value: Option<&Value>) -> Option<GameSaveLocation> {
    let object = value?.as_object()?;
    let id = int(object.get("id"), 0, 65535)?;
    let name = text(object.get("name"), MAX_LOCATION_NAME)?;
    (!name.is_empty()).then_some(GameSaveLocation { id, name })
}

/// An encounter of a kind this version does not know is dropped, which the page reads as "not known".
fn encounter(value: Option<&Value>) -> Option<GameSaveEncounter> {
    let object = value?.as_object()?;
    let kind = object.get("kind")?.as_str()?;
    let kind_type = object.get("type")?.as_str()?;
    if !ENCOUNTER_KINDS.contains(&kind) || !ENCOUNTER_TYPE.is_match(kind_type) {
        return None;
    }
    Some(GameSaveEncounter {
        kind: kind.to_string(),
        kind_type: kind_type.to_string(),
        species: int(object.get("species"), 1, 9999)?,
        form: int(object.get("form"), 0, 255)?,
        version: version(object.get("version"))?,
        location: location(object.get("location")),
        level_min: int(object.get("levelMin"), 0, 100)?,
        level_max: int(object.get("levelMax"), 0, 100)?,
    })
}

/// Six whole numbers from 0 to `max`, or None: a spread is taken whole or not at all.
fn spread(value: Option<&Value>, max: i64) -> Option<[i64; 6]> {
    let list = value?.as_array()?;
    if list.len() != 6 {
        return None;
    }
    let mut out = [0; 6];
    for (slot, v) in out.iter_mut().zip(list) {
        *slot = int(Some(v), 0, max)?;
    }
    Some(out)
}

fn boolean(object: &Map<String, Value>, key: &str) -> Option<bool> {
    object.get(key)?.as_bool()
}

/// One Pokémon, or None when any of the facts an entry is built from is missing or out of range.
fn pokemon(value: &Value) -> Option<GameSavePokemon> {
    let object = value.as_object()?;
    let place = object.get("place")?.as_str()?;
    if place != "party" && place != "box" {
        return None;
    }
    let in_box = place == "box";
    let box_number = if in_box { Some(int(object.get("box"), 0, 9999)?) } else { None };
    let box_name = if in_box { Some(text(object.get("boxName"), MAX_NAME)?) } else { None };
    let gender = object.get("gender")?.as_str()?;
    if !matches!(gender, "m" | "f" | "n") {
        return None;
    }
    // The fingerprint is compared, never shown, so it is taken whole or not at all.
    let fingerprint = object.get("fingerprint")?.as_str()?;
    let fingerprint_units = fingerprint.encode_utf16().count();
    if fingerprint_units == 0 || fingerprint_units > MAX_FINGERPRINT {
        return None;
    }
    let slot = int(object.get("slot"), 0, 9999)?;
    let species = int(object.get("species"), 1, 9999)?;
    let form = int(object.get("form"), 0, 255)?;
    let ball = int(object.get("ball"), 0, 255)?;
    let origin = version(object.get("version"))?;
    let met_level = int(object.get("metLevel"), 0, 100)?;
    let level = int(object.get("level"), 0, 100)?;
    let ot = text(object.get("ot"), MAX_NAME)?;
    let (shiny, gmax, alpha) = (boolean(object, "shiny")?, boolean(object, "gmax")?, boolean(object, "alpha")?);
    let (egg, fateful, legal) = (boolean(object, "egg")?, boolean(object, "fateful")?, boolean(object, "legal")?);
    let nickname = text(object.get("nickname"), MAX_NAME).filter(|n| !n.is_empty());
    let ability = int(object.get("ability"), 1, 0xffff).filter(|id| *id <= MAX_ABILITY_ID);
    Some(GameSavePokemon {
        place: place.to_string(),
        box_number,
        box_name,
        slot,
        species,
        form,
        form_argument: int(object.get("formArgument"), 0, 0xffff_ffff),
        gender: gender.to_string(),
        shiny,
        gmax,
        alpha,
        egg,
        ball,
        version: origin,
        met_location: location(object.get("metLocation")),
        egg_location: location(object.get("eggLocation")),
        met_level,
        met_date: object.get("metDate").and_then(Value::as_str).filter(|d| ISO_DAY.is_match(d)).map(str::to_string),
        level,
        nickname,
        ot,
        fateful,
        legal,
        encounter: encounter(object.get("encounter")),
        // Optional facts: one that is missing or broken is left out, the Pokémon is still read.
        ability,
        ability_hidden: ability.is_some() && object.get("abilityHidden") == Some(&Value::Bool(true)),
        pid: object.get("pid").and_then(Value::as_str).filter(|p| PID_PATTERN.is_match(p)).map(str::to_string),
        ivs: spread(object.get("ivs"), MAX_IV),
        evs: spread(object.get("evs"), MAX_EV),
        fingerprint: fingerprint.to_string(),
    })
}

fn save_info(value: Option<&Value>) -> Option<GameSaveInfo> {
    let object = value?.as_object()?;
    let save_type = object.get("type")?.as_str()?;
    if !SAVE_TYPE.is_match(save_type) {
        return None;
    }
    Some(GameSaveInfo {
        save_type: save_type.to_string(),
        version: version(object.get("version"))?,
        generation: int(object.get("generation"), 1, 99)?,
        trainer: text(object.get("trainer"), MAX_NAME)?,
        boxes: int(object.get("boxes"), 0, 9999)?,
        box_slots: int(object.get("boxSlots"), 0, 9999)?,
    })
}

/// The reader's success document as typed data, or None when it is not one. A Pokémon that does
/// not pass is left out and counted in `dropped`; so is everything past `MAX_POKEMON`.
pub fn parse_reader_output(stdout: &str, file_name: &str) -> Option<GameSaveContents> {
    let doc: Value = serde_json::from_str(stdout).ok()?;
    let object = doc.as_object()?;
    if object.get("ok") != Some(&Value::Bool(true)) {
        return None;
    }
    let records = object.get("pokemon")?.as_array()?;
    let save = save_info(object.get("save"))?;
    let found: Vec<GameSavePokemon> = records.iter().take(MAX_POKEMON).filter_map(pokemon).collect();
    let dropped = records.len() - found.len();
    let file_name = text(Some(&Value::String(file_name.to_string())), MAX_FILE_NAME).unwrap_or_default();
    Some(GameSaveContents { file_name, save, pokemon: found, dropped })
}

/// The reason in the reader's failure document; anything else it may have printed is a failed reader.
fn reader_failure(stdout: &str) -> &'static str {
    let Ok(doc) = serde_json::from_str::<Value>(stdout) else { return "reader-failed" };
    let Some(object) = doc.as_object() else { return "reader-failed" };
    if object.get("ok") != Some(&Value::Bool(false)) {
        return "reader-failed";
    }
    match object.get("error").and_then(Value::as_str) {
        Some("not-a-save") => "not-a-save",
        Some("too-large") => "too-large",
        Some("unreadable") => "unreadable",
        _ => "reader-failed",
    }
}

// ---- running the reader ----

/// How a run ended. `stdout` is what was printed until then.
#[derive(Debug, Clone, PartialEq)]
pub enum ReaderExit {
    /// The reader's own exit code.
    Code(i32),
    /// The program is not there.
    Missing,
    /// It could not be started for another reason, or ended without a code.
    Failed,
    /// Stopped for printing more than `READER_MAX_OUTPUT_BYTES`.
    TooMuchOutput,
    /// Stopped for running longer than `READER_TIMEOUT`.
    TimedOut,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReaderRun {
    pub exit: ReaderExit,
    pub stdout: String,
}

/// No shell, no console window, no input, and the reader is stopped when it runs too long or prints too much.
pub async fn run_reader(exe: &Path, save_path: &Path) -> ReaderRun {
    let mut command = tokio::process::Command::new(exe);
    command.arg(save_path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return ReaderRun { exit: ReaderExit::Missing, stdout: String::new() },
        Err(_) => return ReaderRun { exit: ReaderExit::Failed, stdout: String::new() },
    };
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut bytes = Vec::new();
    let reading = async {
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            match stdout.read(&mut buffer).await {
                Ok(0) | Err(_) => return true,
                Ok(n) => {
                    bytes.extend_from_slice(&buffer[..n]);
                    if bytes.len() > READER_MAX_OUTPUT_BYTES {
                        return false;
                    }
                }
            }
        }
    };
    let outcome = tokio::time::timeout(READER_TIMEOUT, async {
        if !reading.await {
            return None;
        }
        Some(child.wait().await)
    })
    .await;
    let exit = match outcome {
        Err(_) => {
            let _ = child.kill().await;
            ReaderExit::TimedOut
        }
        Ok(None) => {
            let _ = child.kill().await;
            ReaderExit::TooMuchOutput
        }
        Ok(Some(Ok(status))) => status.code().map(ReaderExit::Code).unwrap_or(ReaderExit::Failed),
        Ok(Some(Err(_))) => ReaderExit::Failed,
    };
    ReaderRun { exit, stdout: String::from_utf8_lossy(&bytes).into_owned() }
}

/// Turns a finished run into the page's answer. Never fails.
pub fn result_of_run(run: &ReaderRun, save_path: &Path) -> GameSaveResult {
    match &run.exit {
        ReaderExit::Missing => fail("reader-missing"),
        ReaderExit::TimedOut => fail("timed-out"),
        ReaderExit::TooMuchOutput | ReaderExit::Failed => fail("reader-failed"),
        // A non-zero code is the reader's own, and its output says why.
        ReaderExit::Code(code) if *code != 0 => fail(reader_failure(&run.stdout)),
        ReaderExit::Code(_) => {
            let name = save_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match parse_reader_output(&run.stdout, &name) {
                Some(contents) => GameSaveResult::Read { ok: true, contents },
                None => fail("reader-failed"),
            }
        }
    }
}

/// Reads the game save at `save_path` with the reader at `exe`. Never fails.
pub async fn read_game_save(exe: &Path, save_path: &Path) -> GameSaveResult {
    result_of_run(&run_reader(exe, save_path).await, save_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn save() -> Value {
        json!({ "type": "SAV8SWSH", "version": { "id": 44, "name": "SW" }, "generation": 8, "trainer": "Hydro",
                "boxes": 32, "boxSlots": 30, "party": 1, "boxed": 1, "eggs": 0 })
    }

    /// A record exactly as the reader writes it.
    fn boxed() -> Value {
        json!({
            "place": "box", "box": 2, "boxName": "Box 3", "slot": 7, "species": 292, "form": 0, "formArgument": null, "gender": "n",
            "shiny": false, "gmax": false, "alpha": false, "egg": false, "ball": 4, "version": { "id": 45, "name": "SH" },
            "metLocation": { "id": 124, "name": "Dappled Grove (Wild Area)" }, "eggLocation": null, "metLevel": 29, "metDate": "2019-12-05",
            "level": 32, "nickname": null, "ot": "Yuzu", "fateful": false, "legal": true,
            "encounter": {
                "kind": "raid", "type": "raid", "species": 290, "form": 0, "version": { "id": 45, "name": "SH" },
                "location": { "id": 162, "name": "Pokémon Den" }, "levelMin": 15, "levelMax": 30
            },
            "ability": 14, "abilityHidden": false,
            "pid": "5B63395C", "ivs": [31, 0, 17, 31, 9, 30], "evs": [252, 0, 4, 0, 0, 252],
            "fingerprint": "45:217bf47d:5b63395c"
        })
    }

    fn in_party() -> Value {
        with(boxed(), json!({ "place": "party", "box": null, "boxName": null, "slot": 0, "species": 869, "formArgument": 3, "nickname": "Cream", "encounter": null }))
    }

    /// `{ ...base, ...patch }`; a null in `patch` of a key named `__delete` removes nothing, so `remove` does that.
    fn with(mut base: Value, patch: Value) -> Value {
        for (key, value) in patch.as_object().unwrap() {
            base[key] = value.clone();
        }
        base
    }

    fn remove(mut base: Value, key: &str) -> Value {
        base.as_object_mut().unwrap().remove(key);
        base
    }

    fn output(pokemon: Vec<Value>) -> String {
        json!({ "ok": true, "save": save(), "pokemon": pokemon }).to_string()
    }

    fn as_json<T: Serialize>(value: &T) -> Value {
        serde_json::to_value(value).unwrap()
    }

    fn read_one(record: Value) -> GameSaveContents {
        parse_reader_output(&output(vec![record]), "a.sav").unwrap()
    }

    #[test]
    fn finds_the_reader_beside_the_app() {
        let exe = Path::new("C:\\app\\Pelagix.exe");
        assert_eq!(reader_path(exe), PathBuf::from("C:\\app\\pelagix-save-reader.exe"));
    }

    #[test]
    fn reads_a_document_the_reader_wrote() {
        let contents = parse_reader_output(&output(vec![in_party(), boxed()]), "main").unwrap();
        assert_eq!(
            as_json(&contents),
            json!({
                "fileName": "main",
                "save": { "type": "SAV8SWSH", "version": { "id": 44, "name": "SW" }, "generation": 8, "trainer": "Hydro", "boxes": 32, "boxSlots": 30 },
                "pokemon": [in_party(), boxed()],
                "dropped": 0
            })
        );
    }

    #[test]
    fn keeps_only_the_fields_it_knows() {
        let mut odd = boxed();
        odd["path"] = json!("C:\\Users\\someone");
        odd["encounter"]["note"] = json!("x");
        let doc = json!({ "ok": true, "save": save(), "pokemon": [odd], "debug": 1 }).to_string();
        let contents = parse_reader_output(&doc, "a.sav").unwrap();
        assert_eq!(as_json(&contents.pokemon), json!([boxed()]));
        assert!(as_json(&contents).get("debug").is_none());
    }

    #[test]
    fn drops_records_that_miss_a_fact_or_have_it_out_of_range() {
        let cases = [
            ("no species", remove(boxed(), "species")),
            ("species 0", with(boxed(), json!({ "species": 0 }))),
            ("a fractional form", with(boxed(), json!({ "form": 1.5 }))),
            ("an unknown gender", with(boxed(), json!({ "gender": "x" }))),
            ("an unknown place", with(boxed(), json!({ "place": "daycare" }))),
            ("a box Pokémon without a box", with(boxed(), json!({ "box": null }))),
            ("a level above 100", with(boxed(), json!({ "level": 101 }))),
            ("shiny as a number", with(boxed(), json!({ "shiny": 1 }))),
            ("a version name with other characters", with(boxed(), json!({ "version": { "id": 45, "name": "<SH>" } }))),
            ("no fingerprint", with(boxed(), json!({ "fingerprint": "" }))),
            ("an oversized fingerprint", with(boxed(), json!({ "fingerprint": "f".repeat(200) }))),
            ("a string", json!("Pikachu")),
            ("null", Value::Null),
        ];
        for (what, record) in cases {
            let contents = parse_reader_output(&output(vec![record, boxed()]), "a.sav").unwrap();
            assert_eq!(as_json(&contents.pokemon), json!([boxed()]), "{what}");
            assert_eq!(contents.dropped, 1, "{what}");
        }
    }

    #[test]
    fn turns_unknown_or_broken_optional_values_into_null_instead_of_dropping_the_pokemon() {
        let mut broken = with(
            boxed(),
            json!({ "formArgument": -1, "metDate": "2019-13-40", "metLocation": { "id": 124 }, "eggLocation": { "id": 70000, "name": "Nowhere" }, "nickname": 7 }),
        );
        broken["encounter"]["kind"] = json!("teleported");
        let contents = read_one(broken);
        assert_eq!(as_json(&contents.pokemon[0]), with(boxed(), json!({ "metDate": null, "metLocation": null, "encounter": null })));
    }

    #[test]
    fn caps_string_lengths_and_removes_control_characters() {
        let record = with(boxed(), json!({ "nickname": "N".repeat(500), "ot": "A\u{0}B\nC", "boxName": "x".repeat(500) }));
        let contents = parse_reader_output(&output(vec![record]), &"n".repeat(999)).unwrap();
        let one = &contents.pokemon[0];
        assert_eq!(one.nickname.as_ref().unwrap().len(), 64);
        assert_eq!(one.box_name.as_ref().unwrap().len(), 64);
        assert_eq!(one.ot, "ABC");
        assert_eq!(contents.file_name.len(), 255);
    }

    #[test]
    fn caps_the_number_of_pokemon() {
        let contents = parse_reader_output(&output(vec![boxed(); MAX_POKEMON + 5]), "a.sav").unwrap();
        assert_eq!(contents.pokemon.len(), MAX_POKEMON);
        assert_eq!(contents.dropped, 5);
    }

    #[test]
    fn rejects_what_is_no_success_document() {
        let cases = [
            ("not JSON", "Unhandled exception.".to_string()),
            ("an empty output", String::new()),
            ("an array", "[]".to_string()),
            ("a failure document", r#"{"ok":false,"error":"not-a-save"}"#.to_string()),
            ("no Pokémon list", json!({ "ok": true, "save": save() }).to_string()),
            ("no save", json!({ "ok": true, "pokemon": [] }).to_string()),
            ("a broken save", json!({ "ok": true, "save": with(save(), json!({ "generation": "eight" })), "pokemon": [] }).to_string()),
        ];
        for (what, stdout) in cases {
            assert_eq!(parse_reader_output(&stdout, "a.sav"), None, "{what}");
        }
    }

    fn result(exit: ReaderExit, stdout: &str) -> Value {
        as_json(&result_of_run(&ReaderRun { exit, stdout: stdout.to_string() }, Path::new("C:\\saves\\main")))
    }

    #[test]
    fn names_the_file_without_its_folder() {
        let answer = result(ReaderExit::Code(0), &output(vec![boxed()]));
        assert_eq!(answer["ok"], true);
        assert_eq!(answer["contents"]["fileName"], "main");
        assert_eq!(answer["contents"]["pokemon"], json!([boxed()]));
    }

    #[test]
    fn reports_the_reason_the_reader_gives() {
        for code in ["not-a-save", "too-large", "unreadable"] {
            assert_eq!(result(ReaderExit::Code(2), &format!(r#"{{"ok":false,"error":"{code}"}}"#)), json!({ "ok": false, "reason": code }));
        }
    }

    #[test]
    fn reports_a_failed_reader() {
        let cases = [
            ("an error code it does not know", ReaderExit::Code(1), r#"{"ok":false,"error":"usage"}"#.to_string()),
            ("a crash", ReaderExit::Code(0xe0434352_u32 as i32), "Unhandled exception. System.Exception: C:\\secret".to_string()),
            ("a success document with a failing exit code", ReaderExit::Code(5), output(vec![boxed()])),
            ("too much output", ReaderExit::TooMuchOutput, String::new()),
            ("a reader that cannot be started", ReaderExit::Failed, String::new()),
            ("an unreadable success document", ReaderExit::Code(0), r#"{"ok":true}"#.to_string()),
        ];
        for (what, exit, stdout) in cases {
            assert_eq!(result(exit, &stdout), json!({ "ok": false, "reason": "reader-failed" }), "{what}");
        }
        assert_eq!(result(ReaderExit::Missing, ""), json!({ "ok": false, "reason": "reader-missing" }));
        assert_eq!(result(ReaderExit::TimedOut, ""), json!({ "ok": false, "reason": "timed-out" }));
    }

    #[tokio::test]
    async fn reports_a_missing_reader_when_the_program_is_really_not_there() {
        let dir = tempfile::tempdir().unwrap();
        let answer = read_game_save(&dir.path().join("no-such-reader.exe"), Path::new("Cargo.toml")).await;
        assert_eq!(as_json(&answer), json!({ "ok": false, "reason": "reader-missing" }));
    }

    /// The sidecar that `npm run reader:build` puts in src-tauri/binaries.
    #[tokio::test]
    async fn runs_the_bundled_reader_which_turns_down_a_file_that_is_no_save() {
        let reader = Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries").join("pelagix-save-reader-x86_64-pc-windows-msvc.exe");
        if !reader.exists() {
            eprintln!("skipped: {} is not there", reader.display());
            return;
        }
        let answer = read_game_save(&reader, &Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).await;
        assert_eq!(as_json(&answer), json!({ "ok": false, "reason": "not-a-save" }));
    }

    #[test]
    fn passes_pid_ivs_and_evs_on_as_they_are() {
        let one = as_json(&read_one(boxed()).pokemon[0]);
        assert_eq!((one["pid"].clone(), one["ivs"].clone(), one["evs"].clone()), (json!("5B63395C"), json!([31, 0, 17, 31, 9, 30]), json!([252, 0, 4, 0, 0, 252])));
        let none = as_json(&read_one(with(boxed(), json!({ "pid": null, "ivs": [15, 15, 15, 15, 15, 15], "evs": null }))).pokemon[0]);
        assert_eq!((none["pid"].clone(), none["ivs"].clone(), none["evs"].clone()), (Value::Null, json!([15, 15, 15, 15, 15, 15]), Value::Null));
    }

    #[test]
    fn turns_a_broken_pid_iv_or_ev_into_null_without_dropping_the_pokemon() {
        let cases = [
            ("a missing PID", remove(boxed(), "pid"), "pid"),
            ("a lower-case PID", with(boxed(), json!({ "pid": "5b63395c" })), "pid"),
            ("a short PID", with(boxed(), json!({ "pid": "5B6" })), "pid"),
            ("a PID that is a number", with(boxed(), json!({ "pid": 1533229404 })), "pid"),
            ("five IVs", with(boxed(), json!({ "ivs": [31, 31, 31, 31, 31] })), "ivs"),
            ("an IV above 31", with(boxed(), json!({ "ivs": [31, 31, 32, 31, 31, 31] })), "ivs"),
            ("a negative IV", with(boxed(), json!({ "ivs": [31, -1, 31, 31, 31, 31] })), "ivs"),
            ("IVs as text", with(boxed(), json!({ "ivs": "31/31/31/31/31/31" })), "ivs"),
            ("an EV above 255", with(boxed(), json!({ "evs": [0, 0, 0, 0, 0, 256] })), "evs"),
            ("a fractional EV", with(boxed(), json!({ "evs": [0, 0, 0.5, 0, 0, 0] })), "evs"),
            ("seven EVs", with(boxed(), json!({ "evs": [0, 0, 0, 0, 0, 0, 0] })), "evs"),
        ];
        for (what, record, key) in cases {
            let contents = read_one(record);
            assert_eq!(contents.dropped, 0, "{what}");
            let mut expected = boxed();
            expected[key] = Value::Null;
            assert_eq!(as_json(&contents.pokemon[0]), expected, "{what}");
        }
    }

    #[test]
    fn passes_the_ability_on_and_keeps_null_where_the_game_has_none() {
        let one = as_json(&read_one(with(boxed(), json!({ "ability": 3, "abilityHidden": true }))).pokemon[0]);
        assert_eq!((one["ability"].clone(), one["abilityHidden"].clone()), (json!(3), json!(true)));
        let none = as_json(&read_one(with(boxed(), json!({ "ability": null, "abilityHidden": false }))).pokemon[0]);
        assert_eq!((none["ability"].clone(), none["abilityHidden"].clone()), (Value::Null, json!(false)));
    }

    #[test]
    fn turns_a_broken_ability_into_null_without_dropping_the_pokemon() {
        let cases = [
            ("a missing ability", with(remove(boxed(), "ability"), json!({ "abilityHidden": true }))),
            ("an ability that is a name", with(boxed(), json!({ "ability": "Compound Eyes" }))),
            ("ability 0", with(boxed(), json!({ "ability": 0 }))),
            ("an ability PKHeX does not have", with(boxed(), json!({ "ability": 9999, "abilityHidden": true }))),
            ("a fractional ability", with(boxed(), json!({ "ability": 14.5 }))),
        ];
        for (what, record) in cases {
            let contents = read_one(record);
            assert_eq!(contents.dropped, 0, "{what}");
            assert_eq!(as_json(&contents.pokemon[0]), with(boxed(), json!({ "ability": null, "abilityHidden": false })), "{what}");
        }
    }

    #[test]
    fn takes_hidden_only_as_a_boolean_true() {
        for hidden in [Value::Null, json!(1), json!("true")] {
            assert_eq!(as_json(&read_one(with(boxed(), json!({ "abilityHidden": hidden }))).pokemon[0]), boxed());
        }
        assert_eq!(as_json(&read_one(remove(boxed(), "abilityHidden")).pokemon[0]), boxed());
    }

    #[test]
    fn knows_the_same_abilities_as_the_page() {
        // shared/abilities.ts is the page's table; the reader's ids are checked against 1..=310 here.
        let source = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/shared/abilities.ts")).unwrap();
        let ids: Vec<i64> = Regex::new(r"(?m)^\s*\[([0-9]+),").unwrap().captures_iter(&source).map(|c| c[1].parse().unwrap()).collect();
        assert_eq!(ids, (1..=MAX_ABILITY_ID).collect::<Vec<_>>());
    }
}
