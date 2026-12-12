//! The save file on disk: atomic writes, daily rolling backups, and recovery from a corrupt file.
//! The same files and names as the Electron build, so a data folder works with either.
//!
//!   <dir>/save.json
//!   <dir>/save.corrupt-<yyyymmdd-hhmmss>.json    unreadable saves, moved aside on load
//!   <dir>/backups/save-<yyyymmdd>.json           the save as it was before that day's first write
//!
//! Loads and writes take one lock, so a load never sees a half-finished recovery or write. The
//! order of writes is the page's: the bridge sends them one after another (src/renderer/src/bridge).

use crate::fs_util::{atomic_write, read_if_exists, retry_transient, utf8_text};
use chrono::{Datelike, NaiveDateTime, Timelike};
use regex::Regex;
use serde_json::{Map, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

pub const BACKUPS_TO_KEEP: usize = 14;
pub const MAX_IMPORT_BYTES: u64 = 50 * 1024 * 1024;

static BACKUP_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^save-[0-9]{8}\.json$").unwrap());
static STALE_TMP_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^save\.json\.[0-9]+\.[0-9]+\.[0-9]+\.tmp$").unwrap());

/// Local calendar day, yyyymmdd.
pub fn day_stamp(d: &NaiveDateTime) -> String {
    format!("{:04}{:02}{:02}", d.year(), d.month(), d.day())
}

fn time_stamp(d: &NaiveDateTime) -> String {
    format!("{}-{:02}{:02}{:02}", day_stamp(d), d.hour(), d.minute(), d.second())
}

/// Default file name offered by the export dialog: pelagix-save-YYYY-MM-DD.json.
pub fn export_file_name(d: &NaiveDateTime) -> String {
    format!("pelagix-save-{:04}-{:02}-{:02}.json", d.year(), d.month(), d.day())
}

pub fn local_now() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// JSON.parse of a file's text: a UTF-8 BOM is legal in a hand-edited file but not in JSON.
pub fn parse_json(bytes: &[u8]) -> Option<Value> {
    serde_json::from_str(&utf8_text(bytes)).ok()
}

enum ReadResult {
    Ok { value: Map<String, Value>, bytes: Vec<u8> },
    Missing,
    Corrupt,
}

/// A save is usable when it parses to a JSON object; anything deeper is the renderer's call.
fn read_save_object(file: &Path) -> io::Result<ReadResult> {
    let Some(bytes) = read_if_exists(file)? else { return Ok(ReadResult::Missing) };
    match parse_json(&bytes) {
        Some(Value::Object(value)) => Ok(ReadResult::Ok { value, bytes }),
        _ => Ok(ReadResult::Corrupt),
    }
}

type Clock = Box<dyn Fn() -> NaiveDateTime + Send + Sync>;
type Log = Box<dyn Fn(&str) + Send + Sync>;

struct Inner {
    /// Day whose backup is known to be taken care of.
    backed_up_day: Option<String>,
    swept_temps: bool,
}

pub struct SaveStore {
    pub dir: PathBuf,
    pub file: PathBuf,
    pub backups_dir: PathBuf,
    inner: Mutex<Inner>,
    now: Clock,
    log: Log,
}

impl SaveStore {
    pub fn new(dir: &Path) -> Self {
        Self::with_options(dir, Box::new(local_now), Box::new(|message| log::warn!("[save] {message}")))
    }

    pub fn with_options(dir: &Path, now: Clock, log: Log) -> Self {
        SaveStore {
            dir: dir.to_path_buf(),
            file: dir.join("save.json"),
            backups_dir: dir.join("backups"),
            inner: Mutex::new(Inner { backed_up_day: None, swept_temps: false }),
            now,
            log,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Waits for a load or write that is still running. Called before the app quits.
    pub fn idle(&self) {
        drop(self.lock());
    }

    /// Backups, newest first.
    fn list_backups(&self) -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(&self.backups_dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| BACKUP_NAME.is_match(name))
            .collect();
        names.sort();
        names.reverse();
        Ok(names)
    }

    /// Removes temp files a crashed write left behind.
    fn sweep_temps(&self, inner: &mut Inner) {
        if inner.swept_temps {
            return;
        }
        inner.swept_temps = true;
        match fs::read_dir(&self.dir) {
            Ok(entries) => {
                for entry in entries.filter_map(|e| e.ok()) {
                    if entry.file_name().to_str().is_some_and(|name| STALE_TMP_NAME.is_match(name)) {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => (self.log)(&format!("could not clean up temp files: {err}")),
        }
    }

    fn move_aside(&self) {
        let aside = self.dir.join(format!("save.corrupt-{}.json", time_stamp(&(self.now)())));
        match retry_transient(|| fs::rename(&self.file, &aside)) {
            Ok(()) => return,
            Err(err) => (self.log)(&format!("could not rename the corrupt save, copying it instead: {err}")),
        }
        if let Err(err) = fs::copy(&self.file, &aside).and_then(|_| fs::remove_file(&self.file)) {
            // Left in place: it is only replaced once the user saves again.
            (self.log)(&format!("could not preserve the corrupt save: {err}"));
        }
    }

    /// Parsed save, or None when there is none. Recovers from a corrupt file via the backups.
    pub fn load(&self) -> io::Result<Option<Value>> {
        let mut inner = self.lock();
        self.sweep_temps(&mut inner);
        match read_save_object(&self.file)? {
            ReadResult::Ok { value, .. } => return Ok(Some(Value::Object(value))),
            ReadResult::Missing => return Ok(None),
            ReadResult::Corrupt => {}
        }
        (self.log)("save.json is not a valid save, moving it aside and restoring the newest backup");
        self.move_aside();
        for name in self.list_backups()? {
            let ReadResult::Ok { value, bytes } = read_save_object(&self.backups_dir.join(&name)).unwrap_or(ReadResult::Corrupt) else {
                continue;
            };
            // Put it back as save.json so the recovery survives a restart with no further writes.
            atomic_write(&self.file, &bytes, true)?;
            (self.log)(&format!("restored {name}"));
            return Ok(Some(Value::Object(value)));
        }
        Ok(None)
    }

    /// Copies the save about to be replaced to backups/save-<day>.json unless that day has one.
    fn backup_previous(&self, day: &str) -> io::Result<()> {
        let target = self.backups_dir.join(format!("save-{day}.json"));
        if read_if_exists(&target)?.is_some() {
            return Ok(());
        }
        // Nothing to keep on the very first write; never rotate a good backup out for garbage.
        let ReadResult::Ok { bytes, .. } = read_save_object(&self.file)? else { return Ok(()) };
        atomic_write(&target, &bytes, true)?;
        for stale in self.list_backups()?.into_iter().skip(BACKUPS_TO_KEEP) {
            let _ = fs::remove_file(self.backups_dir.join(stale));
        }
        Ok(())
    }

    pub fn write(&self, save: &Value) -> io::Result<()> {
        let json = serde_json::to_string(save).map_err(io::Error::other)?;
        let mut inner = self.lock();
        let day = day_stamp(&(self.now)());
        if inner.backed_up_day.as_deref() != Some(day.as_str()) {
            // A failed backup must not cost the user the write itself.
            if let Err(err) = self.backup_previous(&day) {
                (self.log)(&format!("backup failed: {err}"));
            }
        }
        atomic_write(&self.file, json.as_bytes(), true)?;
        inner.backed_up_day = Some(day);
        Ok(())
    }
}

/// Reads a file the user picked for import. The error is a user-presentable message.
pub fn read_import_file(path: &Path) -> Result<Value, String> {
    let meta = fs::metadata(path).map_err(|err| err.to_string())?;
    if !meta.is_file() {
        return Err("The selected item is not a file.".into());
    }
    if meta.len() > MAX_IMPORT_BYTES {
        return Err("The selected file is larger than 50 MB and cannot be a Pelagix save.".into());
    }
    let bytes = fs::read(path).map_err(|err| err.to_string())?;
    parse_json(&bytes).ok_or_else(|| "The selected file is not valid JSON.".to_string())
}

/// Writes a human-readable copy of the save to a path the user picked: `JSON.stringify(save, null, 2)` and a newline.
pub fn write_export_file(path: &Path, save: &Value) -> io::Result<()> {
    let mut text = serde_json::to_string_pretty(save).map_err(io::Error::other)?;
    text.push('\n');
    fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use serde_json::json;
    use std::sync::{Arc, Mutex as StdMutex};

    fn at(y: i32, m: u32, d: u32, h: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, 0, 0).unwrap()
    }

    /// A store with a clock the test moves.
    fn store(dir: &Path, clock: &Arc<StdMutex<NaiveDateTime>>) -> SaveStore {
        let clock = Arc::clone(clock);
        SaveStore::with_options(dir, Box::new(move || *clock.lock().unwrap()), Box::new(|_| {}))
    }

    fn save(n: i64) -> Value {
        json!({ "version": 1, "entries": [], "marker": n })
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    fn read_json(file: &Path) -> Value {
        serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
    }

    fn setup() -> (tempfile::TempDir, Arc<StdMutex<NaiveDateTime>>) {
        (tempfile::tempdir().unwrap(), Arc::new(StdMutex::new(at(2026, 10, 9, 12))))
    }

    #[test]
    fn returns_none_when_there_is_no_save_yet() {
        let (dir, clock) = setup();
        assert_eq!(store(dir.path(), &clock).load().unwrap(), None);
    }

    #[test]
    fn round_trips_a_save_and_leaves_no_temp_files_behind() {
        let (dir, clock) = setup();
        let s = store(dir.path(), &clock);
        s.write(&save(1)).unwrap();
        assert_eq!(s.load().unwrap(), Some(save(1)));
        assert_eq!(read_json(&s.file), save(1));
        assert_eq!(names(dir.path()), vec!["save.json"]);
    }

    #[test]
    fn keeps_the_key_order_the_page_sent() {
        let (dir, clock) = setup();
        let s = store(dir.path(), &clock);
        let ordered: Value = serde_json::from_str(r#"{"zeta":1,"version":1,"alpha":{"b":2,"a":1},"entries":[]}"#).unwrap();
        s.write(&ordered).unwrap();
        assert_eq!(fs::read_to_string(&s.file).unwrap(), r#"{"zeta":1,"version":1,"alpha":{"b":2,"a":1},"entries":[]}"#);
    }

    #[test]
    fn applies_writes_from_many_threads_one_at_a_time() {
        let (dir, clock) = setup();
        let s = Arc::new(store(dir.path(), &clock));
        let handles: Vec<_> = (0..25)
            .map(|i| {
                let s = Arc::clone(&s);
                std::thread::spawn(move || s.write(&save(i)).unwrap())
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        s.idle();
        let loaded = s.load().unwrap().unwrap();
        assert!(loaded["marker"].as_i64().unwrap() < 25);
        assert!(names(dir.path()).iter().all(|name| !name.ends_with(".tmp")));
    }

    #[test]
    fn removes_temp_files_left_by_a_crashed_write() {
        let (dir, clock) = setup();
        fs::write(dir.path().join("save.json.4242.1700000000000.0.tmp"), "{\"half\":").unwrap();
        fs::write(dir.path().join("save.json"), serde_json::to_string(&save(7)).unwrap()).unwrap();
        assert_eq!(store(dir.path(), &clock).load().unwrap(), Some(save(7)));
        assert_eq!(names(dir.path()), vec!["save.json"]);
    }

    #[test]
    fn backs_up_the_previous_save_on_the_first_write_of_each_day_only() {
        let (dir, clock) = setup();
        let s = store(dir.path(), &clock);
        s.write(&save(1)).unwrap(); // nothing to back up yet
        assert_eq!(names(dir.path()), vec!["save.json"]);

        *clock.lock().unwrap() = at(2026, 10, 10, 9);
        s.write(&save(2)).unwrap();
        s.write(&save(3)).unwrap();
        assert_eq!(names(&s.backups_dir), vec!["save-20261010.json"]);
        assert_eq!(read_json(&s.backups_dir.join("save-20261010.json")), save(1));

        // a restart on the same day must not replace that day's backup
        store(dir.path(), &clock).write(&save(4)).unwrap();
        assert_eq!(read_json(&s.backups_dir.join("save-20261010.json")), save(1));

        *clock.lock().unwrap() = at(2026, 10, 11, 9);
        s.write(&save(5)).unwrap();
        assert_eq!(names(&s.backups_dir), vec!["save-20261010.json", "save-20261011.json"]);
        assert_eq!(read_json(&s.backups_dir.join("save-20261011.json")), save(4));
    }

    #[test]
    fn keeps_only_the_newest_14_backups() {
        let (dir, clock) = setup();
        let s = store(dir.path(), &clock);
        s.write(&save(0)).unwrap();
        for day in 1..=20 {
            *clock.lock().unwrap() = at(2026, 1, day, 8);
            s.write(&save(day as i64)).unwrap();
        }
        let backups = names(&s.backups_dir);
        assert_eq!(backups.len(), BACKUPS_TO_KEEP);
        assert_eq!(backups.first().unwrap(), "save-20260107.json");
        assert_eq!(backups.last().unwrap(), "save-20260120.json");
    }

    #[test]
    fn moves_a_corrupt_save_aside_and_restores_the_newest_readable_backup() {
        let (dir, clock) = setup();
        let s = store(dir.path(), &clock);
        fs::create_dir_all(&s.backups_dir).unwrap();
        fs::write(s.backups_dir.join("save-20261001.json"), serde_json::to_string(&save(1)).unwrap()).unwrap();
        fs::write(s.backups_dir.join("save-20261005.json"), serde_json::to_string(&save(5)).unwrap()).unwrap();
        fs::write(s.backups_dir.join("save-20261008.json"), "{\"version\":1,\"entr").unwrap(); // truncated
        fs::write(s.backups_dir.join("notes.txt"), "ignored").unwrap();
        fs::write(&s.file, "\u{0}\u{0}\u{0}").unwrap();

        assert_eq!(s.load().unwrap(), Some(save(5)));
        assert!(names(dir.path()).contains(&"save.corrupt-20261009-120000.json".to_string()));
        assert_eq!(fs::read_to_string(dir.path().join("save.corrupt-20261009-120000.json")).unwrap(), "\u{0}\u{0}\u{0}");
        // restored in place, so a restart without further writes still sees it
        assert_eq!(store(dir.path(), &clock).load().unwrap(), Some(save(5)));
    }

    #[test]
    fn treats_json_that_is_not_an_object_as_corrupt_and_returns_none_without_backups() {
        let (dir, clock) = setup();
        let s = store(dir.path(), &clock);
        fs::write(&s.file, "[1,2,3]").unwrap();
        assert_eq!(s.load().unwrap(), None);
        assert_eq!(names(dir.path()), vec!["save.corrupt-20261009-120000.json"]);
    }

    #[test]
    fn does_not_rotate_a_good_backup_out_for_a_corrupt_previous_save() {
        let (dir, clock) = setup();
        let s = store(dir.path(), &clock);
        fs::write(&s.file, "garbage").unwrap();
        s.write(&save(1)).unwrap();
        assert_eq!(names(dir.path()), vec!["save.json"]);
    }

    #[test]
    fn accepts_a_save_file_with_a_utf8_byte_order_mark() {
        let (dir, clock) = setup();
        let s = store(dir.path(), &clock);
        fs::write(&s.file, format!("\u{FEFF}{}", serde_json::to_string(&save(3)).unwrap())).unwrap();
        assert_eq!(s.load().unwrap(), Some(save(3)));
    }

    #[test]
    fn names_exports_by_local_date() {
        assert_eq!(export_file_name(&at(2026, 1, 5, 0)), "pelagix-save-2026-01-05.json");
    }

    #[test]
    fn writes_pretty_json_that_imports_back_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("export.json");
        let value = json!({ "version": 1, "entries": [], "settings": {}, "list": [1, { "a": "é" }] });
        write_export_file(&file, &value).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        // What JSON.stringify(save, null, 2) + "\n" writes.
        assert_eq!(text, "{\n  \"version\": 1,\n  \"entries\": [],\n  \"settings\": {},\n  \"list\": [\n    1,\n    {\n      \"a\": \"é\"\n    }\n  ]\n}\n");
        assert_eq!(read_import_file(&file).unwrap(), value);
    }

    #[test]
    fn rejects_files_that_are_not_json() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bad.json");
        fs::write(&file, "not json").unwrap();
        assert!(read_import_file(&file).unwrap_err().contains("not valid JSON"));
        assert!(read_import_file(dir.path()).unwrap_err().contains("not a file"));
        assert!(read_import_file(&dir.path().join("missing.json")).is_err());
    }

    #[test]
    fn rejects_files_over_50_mb_without_reading_them() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("huge.json");
        fs::write(&file, "{}").unwrap();
        fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(MAX_IMPORT_BYTES + 1).unwrap();
        assert!(read_import_file(&file).unwrap_err().contains("larger than 50 MB"));
        fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(2).unwrap();
        assert_eq!(read_import_file(&file).unwrap(), json!({}));
    }
}
